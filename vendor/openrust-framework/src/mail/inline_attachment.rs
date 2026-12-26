use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::LazyLock,
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use lettre::message::header::ContentType;
use regex::Regex;

use super::{MailResult, Mailable, MessageDraft, composition, mailables::InlineAttachment};

static TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<!--.*?(?:-->|$)|<(/?)([a-z][a-z0-9:-]*)([\x09-\x0d /](?:[^>"']|"[^"]*"|'[^']*')*)?>"#)
        .expect("HTML mail tag expression")
});

static ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"([^\s"'<>/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=`<>]+)))?"#)
        .expect("HTML mail attribute expression")
});

pub(super) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'@' | b'+')
        })
}

pub(super) fn cid(url: &str) -> Option<&str> {
    url.get(..4)
        .filter(|scheme| scheme.eq_ignore_ascii_case("cid:"))?;
    let id = &url[4..];
    valid_id(id).then_some(id)
}

pub(super) fn types(attachments: &[InlineAttachment]) -> MailResult<Vec<ContentType>> {
    let mut seen = HashSet::new();
    attachments
        .iter()
        .map(|part| {
            if !valid_id(&part.content_id) || !seen.insert(part.content_id.as_str()) {
                return Err(composition(
                    "Invalid or duplicate inline attachment Content-ID.",
                ));
            }
            ContentType::parse(&part.attachment.mime)
                .map_err(|_| composition("Invalid inline attachment media type."))
        })
        .collect()
}

pub(super) async fn preview(html: String, mailable: &dyn Mailable) -> MailResult<String> {
    let inline_attachments = mailable.inline_attachments()?;
    let referenced: HashSet<_> = image_sources(&html).map(|(_, _, id)| id).collect();
    if referenced.is_empty() {
        return render_images(html, &inline_attachments);
    }
    let mut attachment_sources = mailable.attachment_sources()?;
    attachment_sources.retain(|source| {
        source
            .content_id()
            .is_some_and(|id| referenced.contains(id))
    });
    if attachment_sources.is_empty() {
        return render_images(html, &inline_attachments);
    }

    // 只为 HTML 实际引用的延迟来源执行读取，并复用投递的来源校验与大小限制。
    let mut draft = MessageDraft {
        envelope: Default::default(),
        headers: Default::default(),
        text: None,
        html: Some(html),
        attachments: Vec::new(),
        attachment_sources,
        inline_attachments,
    };
    draft.resolve_sources(true).await?;
    render_images(
        draft.html.expect("预览已渲染 HTML 正文"),
        &draft.inline_attachments,
    )
}

fn render_images(html: String, attachments: &[InlineAttachment]) -> MailResult<String> {
    if attachments.is_empty() {
        return Ok(html);
    }
    types(attachments)?;
    let images: HashMap<_, _> = attachments
        .iter()
        .filter_map(|part| {
            let mime: mime_guess::Mime = part.attachment.mime.parse().ok()?;
            (mime.type_().as_str() == "image").then(|| {
                (
                    part.content_id.as_str(),
                    format!(
                        "data:{};base64,{}",
                        mime.essence_str(),
                        STANDARD.encode(&part.attachment.bytes)
                    ),
                )
            })
        })
        .collect();

    let mut output = String::new();
    let mut copied = 0;
    for (range, unquoted, id) in image_sources(&html) {
        let Some(image) = images.get(id) else {
            continue;
        };
        output.push_str(&html[copied..range.start]);
        if unquoted {
            output.push('"');
            output.push_str(image);
            output.push('"');
        } else {
            output.push_str(image);
        }
        copied = range.end;
    }
    if copied == 0 {
        Ok(html)
    } else {
        output.push_str(&html[copied..]);
        Ok(output)
    }
}

fn image_sources(html: &str) -> impl Iterator<Item = (Range<usize>, bool, &str)> {
    let mut raw_text = None::<&str>;
    TAG.captures_iter(html).filter_map(move |tag| {
        let name = tag.get(2)?.as_str();
        let closing = &tag[1] == "/";
        if let Some(raw) = raw_text {
            if closing && name.eq_ignore_ascii_case(raw) {
                raw_text = None;
            }
            return None;
        }
        if closing {
            return None;
        }
        if [
            "script",
            "style",
            "textarea",
            "title",
            "xmp",
            "iframe",
            "noembed",
            "noframes",
            "plaintext",
        ]
        .iter()
        .any(|raw| name.eq_ignore_ascii_case(raw))
        {
            raw_text = Some(name);
            return None;
        }
        if !name.eq_ignore_ascii_case("img") {
            return None;
        }
        let attributes = tag.get(3)?;
        let src = ATTRIBUTE
            .captures_iter(attributes.as_str())
            .find(|attribute| attribute[1].eq_ignore_ascii_case("src"))?;
        let value = src.get(2).or_else(|| src.get(3)).or_else(|| src.get(4))?;
        let id = cid(value.as_str())?;
        let offset = attributes.start();
        Some((
            offset + value.start()..offset + value.end(),
            src.get(4).is_some(),
            id,
        ))
    })
}
