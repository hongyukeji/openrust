use std::{fmt::Write as _, sync::Arc};

use lettre::message::{Mailbox, MultiPart, SinglePart, header, header::Header as _};

use crate::{
    time::{Timestamp, clock_timestamp},
    view::{Factory, Format},
};

use super::{
    MailResult, Markdown, MessageDraft, composition, inline_attachment,
    mailables::{Address, Attachment, Content, Envelope, Headers, InlineAttachment},
};

/// 无收件人的预览只有渲染结果，不构造投递信封。
#[derive(Clone)]
pub struct Email {
    mime: Option<lettre::Message>,
    pub(super) data: Arc<ApiMessage>,
    receipt_headers: Vec<header::HeaderValue>,
}

impl crate::http::IntoResponse for Email {
    fn into_response(self) -> crate::http::Response {
        let (body, media_type) = match (self.html(), self.text()) {
            (Some(html), _) => (html, "text/html; charset=utf-8"),
            (_, Some(text)) => (text, "text/plain; charset=utf-8"),
            _ => ("", "text/html; charset=utf-8"),
        };
        crate::http::IntoResponse::into_response(body.to_owned())
            .with_header(::http::header::CONTENT_TYPE, media_type)
    }
}

// MIME 需要分组，公开附件列表和供应商请求仍按声明顺序读取。
pub(super) enum AttachmentSlot {
    File {
        index: usize,
        content_id: Option<String>,
    },
    Inline(usize),
    Source(usize),
}

pub(super) struct ApiMessage {
    order: Vec<AttachmentSlot>,
    pub envelope: Envelope,
    pub text: Option<String>,
    pub html: Option<String>,
    pub attachments: Vec<Attachment>,
    pub attachment_sources: Vec<super::mailables::AttachmentSource>,
    pub inline_attachments: Vec<InlineAttachment>,
    pub headers: Headers,
    header_pairs: Vec<(String, String)>,
    tracking_headers: String,
    composed_at: Timestamp,
    preview_mime: Option<Vec<u8>>,
    all_attachments: std::sync::OnceLock<Vec<super::Attachment>>,
}

impl Envelope {
    pub(super) fn validate_delivery(&self) -> MailResult<()> {
        if self.to.is_empty() && self.cc.is_empty() && self.bcc.is_empty() {
            return Err(composition("邮件至少需要一个收件人"));
        }
        let from = self
            .from
            .as_ref()
            .ok_or_else(|| composition("邮件缺少发件人"))?;
        for address in std::iter::once(from)
            .chain(&self.to)
            .chain(&self.cc)
            .chain(&self.bcc)
            .chain(&self.reply_to)
        {
            mailbox(address.clone().into_ascii())?;
        }
        header_text(self.subject.clone())?;
        self.validate_tags()
    }

    pub(super) fn ensure_delivery_id(&mut self) {
        if self.delivery_id.is_empty() {
            self.delivery_id = crate::support::Str::uuid7().to_string();
        }
    }

    pub(super) fn validate_tags(&self) -> MailResult<()> {
        for (name, value) in &self.named_tags {
            for field in [name, value] {
                if !(1..=256).contains(&field.len())
                    || !field
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                {
                    return Err(composition(
                        "邮件标签名和值必须为 1 到 256 个 ASCII 字母、数字、下划线或连字符",
                    ));
                }
            }
        }
        Ok(())
    }
}

impl Email {
    /// 仅在传输需要字节时下载远端附件，保留原邮件供故障切换使用。
    pub(super) async fn materialize(&self) -> MailResult<std::borrow::Cow<'_, Self>> {
        if self.attachment_sources().is_empty() {
            return Ok(std::borrow::Cow::Borrowed(self));
        }
        let mut draft = MessageDraft {
            envelope: self.data.envelope.clone(),
            headers: self.data.headers.clone(),
            text: self.data.text.clone(),
            html: self.data.html.clone(),
            attachments: Vec::new(),
            attachment_sources: self.attachments().to_vec(),
            inline_attachments: Vec::new(),
        };
        let order = draft.resolve_sources(true).await?;
        let mut message = Self::render_ordered(draft, order, self.data.composed_at)?;
        message.set_receipt_headers(self.receipt_headers.clone());
        Ok(std::borrow::Cow::Owned(message))
    }

    fn set_receipt_headers(&mut self, headers: Vec<header::HeaderValue>) {
        if let Some(mime) = &mut self.mime {
            for header in &headers {
                mime.headers_mut().insert_raw(header.clone());
            }
        }
        self.receipt_headers = headers;
    }

    /// 渲染完整 MIME，包括延迟读取的附件。
    pub async fn to_mime(&self) -> crate::Result<Vec<u8>> {
        let message = self.materialize().await?;
        Ok(match &message.data.preview_mime {
            Some(bytes) => bytes.clone(),
            None => message.formatted(),
        })
    }

    pub fn id(&self) -> &str {
        &self.envelope().delivery_id
    }
    pub fn from(&self) -> &Address {
        self.envelope()
            .from
            .as_ref()
            .expect("已组装的邮件必须有发件人")
    }
    pub fn to(&self) -> &[Address] {
        &self.envelope().to
    }
    pub fn cc(&self) -> &[Address] {
        &self.envelope().cc
    }
    pub fn bcc(&self) -> &[Address] {
        &self.envelope().bcc
    }
    pub fn reply_to(&self) -> &[Address] {
        &self.envelope().reply_to
    }
    pub fn subject(&self) -> &str {
        &self.envelope().subject
    }
    pub fn html(&self) -> Option<&str> {
        self.get_html_body()
    }
    pub fn text(&self) -> Option<&str> {
        self.get_text_body()
    }
    pub fn headers(&self) -> &[(String, String)] {
        &self.data.header_pairs
    }
    pub fn attachments(&self) -> &[super::Attachment] {
        self.data.all_attachments.get_or_init(|| {
            self.data
                .order
                .iter()
                .map(|slot| match slot {
                    AttachmentSlot::File { index, content_id } => {
                        let attachment =
                            super::Attachment::from(self.data.attachments[*index].clone());
                        match content_id {
                            Some(id) => attachment.inline(id.clone()),
                            None => attachment,
                        }
                    }
                    AttachmentSlot::Inline(i) => {
                        let part = &self.data.inline_attachments[*i];
                        super::Attachment::from(part.attachment.clone())
                            .inline(part.content_id.clone())
                    }
                    AttachmentSlot::Source(i) => self.data.attachment_sources[*i].clone(),
                })
                .collect()
        })
    }
    pub fn attachment_sources(&self) -> &[super::mailables::AttachmentSource] {
        &self.data.attachment_sources
    }

    fn contains(addresses: &[Address], email: &str) -> bool {
        let normalized = Address::new(email).into_ascii();
        addresses
            .iter()
            .any(|address| address.email().eq_ignore_ascii_case(normalized.email()))
    }

    pub fn has_to(&self, email: &str) -> bool {
        Self::contains(self.to(), email)
    }
    pub fn has_cc(&self, email: &str) -> bool {
        Self::contains(self.cc(), email)
    }
    pub fn has_bcc(&self, email: &str) -> bool {
        Self::contains(self.bcc(), email)
    }

    pub(super) fn require_body(&self) -> MailResult<()> {
        if self.data.text.is_none() && self.data.html.is_none() {
            return Err(composition("当前邮件传输不支持仅包含托管模板的邮件"));
        }
        Ok(())
    }

    pub fn tags(&self) -> &[(String, String)] {
        &self.data.envelope.named_tags
    }

    pub fn option<T: super::TransportOption>(&self) -> crate::Result<Option<T>> {
        self.data
            .envelope
            .transport_options
            .get(T::NAME)
            .map(|value| {
                serde_json::from_value(value.clone()).map_err(|error| {
                    crate::Error::from(error).context(format!("无法读取邮件传输选项 {}", T::NAME))
                })
            })
            .transpose()
    }
    pub(super) fn mime(&self) -> MailResult<&lettre::Message> {
        self.mime
            .as_ref()
            .ok_or_else(|| composition("邮件至少需要一个收件人"))
    }

    /// 无收件人的预览没有可投递的 MIME 字节。
    pub fn formatted(&self) -> Vec<u8> {
        let Some(message) = &self.mime else {
            return Vec::new();
        };
        let mime = message.formatted();
        if self.data.tracking_headers.is_empty() {
            return mime;
        }
        let mut formatted = Vec::with_capacity(self.data.tracking_headers.len() + mime.len());
        formatted.extend_from_slice(self.data.tracking_headers.as_bytes());
        formatted.extend_from_slice(&mime);
        formatted
    }

    pub fn envelope(&self) -> &Envelope {
        &self.data.envelope
    }

    /// The composed HTML body before MIME encoding.
    pub fn get_html_body(&self) -> Option<&str> {
        self.data.html.as_deref()
    }

    /// The composed plain text body before MIME encoding.
    pub fn get_text_body(&self) -> Option<&str> {
        self.data.text.as_deref()
    }

    pub fn recipients(&self) -> Vec<String> {
        let Some(message) = &self.mime else {
            return Vec::new();
        };
        message
            .envelope()
            .to()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    pub(super) async fn prepare(mut draft: MessageDraft) -> MailResult<Self> {
        let order = draft.resolve_sources(false).await?;
        Self::compose_ordered(draft, order)
    }

    pub(super) fn compose(draft: MessageDraft) -> MailResult<Self> {
        let order = Self::draft_order(&draft);
        Self::compose_ordered(draft, order)
    }

    fn compose_ordered(draft: MessageDraft, order: Vec<AttachmentSlot>) -> MailResult<Self> {
        if draft.text.is_none()
            && draft.html.is_none()
            && !draft
                .envelope
                .transport_options
                .contains_key(<super::resend::Template as super::TransportOption>::NAME)
        {
            return Err(composition("The mailable has no content."));
        }
        let email = Self::render_ordered(draft, order, clock_timestamp())?;
        email.mime()?;
        Ok(email)
    }

    pub(crate) fn render(draft: MessageDraft) -> MailResult<Self> {
        let order = Self::draft_order(&draft);
        Self::render_ordered(draft, order, clock_timestamp())
    }

    fn draft_order(draft: &MessageDraft) -> Vec<AttachmentSlot> {
        (0..draft.attachments.len())
            .map(|index| AttachmentSlot::File {
                index,
                content_id: None,
            })
            .chain((0..draft.inline_attachments.len()).map(AttachmentSlot::Inline))
            .chain((0..draft.attachment_sources.len()).map(AttachmentSlot::Source))
            .collect()
    }

    fn render_ordered(
        draft: MessageDraft,
        order: Vec<AttachmentSlot>,
        composed_at: Timestamp,
    ) -> MailResult<Self> {
        draft.remaining_bytes()?;
        let MessageDraft {
            mut envelope,
            headers,
            text,
            html,
            attachments,
            attachment_sources,
            inline_attachments,
        } = draft;
        for address in envelope
            .from
            .iter_mut()
            .chain(&mut envelope.to)
            .chain(&mut envelope.cc)
            .chain(&mut envelope.bcc)
            .chain(&mut envelope.reply_to)
        {
            address.normalize_domain();
        }
        envelope.ensure_delivery_id();
        envelope.validate_tags()?;
        let has_recipients =
            !(envelope.to.is_empty() && envelope.cc.is_empty() && envelope.bcc.is_empty());
        let api_envelope = envelope.clone();
        let api_headers = headers.clone();
        let tracking_headers = tracking_headers(&envelope)?;
        let mut builder = lettre::Message::builder();
        let mut common = vec![header::Subject::from(header_text(envelope.subject)?).display()];
        let from = envelope
            .from
            .ok_or_else(|| composition("The sender address is required."))?;
        let message_id = headers.message_id.unwrap_or_else(|| {
            let domain = from
                .email()
                .rsplit_once('@')
                .map_or("localhost", |(_, domain)| domain);
            format!("<{}@{domain}>", api_envelope.delivery_id)
        });
        common.push(header::From::from(lettre::message::Mailboxes::from(mailbox(from)?)).display());
        common.push(header::MessageId::from(header_text(message_id)?).display());
        // lettre 的 HTTP 日期转换拒绝 Unix 纪元之前的时间。
        common.push(header::HeaderValue::new(
            header::Date::name(),
            composed_at
                .strftime("%a, %d %b %Y %H:%M:%S +0000")
                .to_string(),
        ));
        for address in envelope.to {
            builder = builder.to(mailbox(address)?);
        }
        for address in envelope.cc {
            builder = builder.cc(mailbox(address)?);
        }
        for address in envelope.bcc {
            builder = builder.bcc(mailbox(address)?);
        }
        if !envelope.reply_to.is_empty() {
            let addresses = envelope
                .reply_to
                .into_iter()
                .map(mailbox)
                .collect::<MailResult<lettre::message::Mailboxes>>()?;
            common.push(header::ReplyTo::from(addresses).display());
        }
        if !headers.references.is_empty() {
            common.push(
                header::References::from(header_text(headers.references.join(" "))?).display(),
            );
        }
        for (name, value) in headers.text {
            if matches!(
                name.to_ascii_lowercase().as_str(),
                "from"
                    | "sender"
                    | "to"
                    | "cc"
                    | "bcc"
                    | "reply-to"
                    | "subject"
                    | "message-id"
                    | "references"
                    | "mime-version"
                    | "date"
            ) || name.to_ascii_lowercase().starts_with("content-")
            {
                return Err(composition("A reserved mail header cannot be overridden."));
            }
            if !name.bytes().all(|byte| byte.is_ascii_graphic()) {
                return Err(composition("Invalid mail header name."));
            }
            let name = header::HeaderName::new_from_ascii(name)
                .map_err(|_| composition("Invalid mail header name."))?;
            common.push(header::HeaderValue::new(name, header_text(value)?));
        }
        if let Some(path) = &api_envelope.return_path {
            let sender = path.parse().map_err(composition)?;
            common.push(header::HeaderValue::new(
                header::HeaderName::new_from_ascii("Return-Path".into()).map_err(composition)?,
                format!("<{}>", header_text(path.clone())?),
            ));
            let recipients = api_envelope
                .to
                .iter()
                .chain(&api_envelope.cc)
                .chain(&api_envelope.bcc)
                .map(|address| address.address.parse().map_err(composition))
                .collect::<MailResult<Vec<_>>>()?;
            if has_recipients {
                builder = builder.envelope(
                    lettre::address::Envelope::new(Some(sender), recipients)
                        .map_err(composition)?,
                );
            }
        }
        let body = if inline_attachments.is_empty() {
            match (text.clone(), html.clone()) {
                (Some(text), Some(html)) => {
                    Body::Multipart(MultiPart::alternative_plain_html(text, html))
                }
                (Some(text), None) => Body::Single(SinglePart::plain(text)),
                (None, Some(html)) => Body::Single(SinglePart::html(html)),
                (None, None) => Body::Single(SinglePart::plain(String::new())),
            }
        } else {
            let html = html
                .clone()
                .ok_or_else(|| composition("Inline attachments require an HTML body."))?;
            let mut related = MultiPart::related().singlepart(SinglePart::html(html));
            for (inline, mime) in inline_attachments
                .iter()
                .zip(inline_attachment::types(&inline_attachments)?)
            {
                related = related.singlepart(
                    lettre::message::Attachment::new_inline_with_name(
                        inline.content_id.clone(),
                        header_text(inline.attachment.name.clone())?,
                    )
                    .body(inline.attachment.bytes.clone(), mime),
                );
            }
            Body::Multipart(match &text {
                Some(text) => MultiPart::alternative()
                    .singlepart(SinglePart::plain(text.clone()))
                    .multipart(related),
                None => related,
            })
        };
        let body = if attachments.is_empty() {
            body
        } else {
            let mut mixed = match body {
                Body::Single(part) => MultiPart::mixed().singlepart(part),
                Body::Multipart(part) => MultiPart::mixed().multipart(part),
            };
            for attachment in &attachments {
                let mime = header::ContentType::parse(&attachment.mime)
                    .map_err(|_| composition("Invalid attachment media type."))?;
                mixed = mixed.singlepart(
                    lettre::message::Attachment::new(header_text(attachment.name.clone())?)
                        .body(attachment.bytes.clone(), mime),
                );
            }
            Body::Multipart(mixed)
        };
        let (message, preview_mime) = if has_recipients {
            for value in common {
                builder = builder.raw_header(value);
            }
            let message = match body {
                Body::Single(part) => builder.singlepart(part),
                Body::Multipart(part) => builder.multipart(part),
            }
            .map_err(composition)?;
            (Some(message), None)
        } else {
            // lettre 的 Message 必须持有真实投递信封；预览只编码邮件头和 MIME 正文。
            let mut fields = header::Headers::new();
            for value in common {
                fields.insert_raw(value);
            }
            fields.set(header::MIME_VERSION_1_0);
            let mut bytes = format!("{tracking_headers}{fields}").into_bytes();
            bytes.extend(match body {
                Body::Single(part) => part.formatted(),
                Body::Multipart(part) => part.formatted(),
            });
            (None, Some(bytes))
        };
        Ok(Self {
            mime: message,
            data: Arc::new(ApiMessage {
                order,
                preview_mime,
                all_attachments: Default::default(),
                envelope: api_envelope,
                header_pairs: api_headers
                    .text
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
                headers: api_headers,
                tracking_headers,
                composed_at,
                text,
                html,
                attachments,
                attachment_sources,
                inline_attachments,
            }),
            receipt_headers: Vec::new(),
        })
    }
}

impl MessageDraft {
    pub(super) fn render(
        envelope: Envelope,
        headers: Headers,
        content: Content,
        views: &Factory,
        markdown: &Markdown,
    ) -> MailResult<Self> {
        let (html, text) = render_bodies(content, views, markdown)?;
        Ok(Self {
            envelope,
            headers,
            text,
            html,
            attachments: Vec::new(),
            attachment_sources: Vec::new(),
            inline_attachments: Vec::new(),
        })
    }
}

pub(super) fn render_bodies(
    mut content: Content,
    views: &Factory,
    markdown: &Markdown,
) -> MailResult<(Option<String>, Option<String>)> {
    let explicit_text = render(
        content.text.take(),
        content.text_view.as_deref(),
        &content.with,
        views,
        Format::PlainText,
    )?;
    let html = render_html(&mut content, views, markdown)?;
    let text = match (explicit_text, content.markdown.as_deref()) {
        (None, Some(view)) => Some(markdown.render_text(view, &content.with, views)?),
        (text, _) => text,
    };
    Ok((html, text))
}

fn tracking_headers(envelope: &Envelope) -> MailResult<String> {
    let tags = envelope.tags.iter().map(|tag| ("X-Tag".into(), tag));
    let metadata = envelope
        .metadata
        .iter()
        .map(|(key, value)| (format!("X-Metadata-{key}"), value));
    let mut formatted = String::new();
    let mut headers = header::Headers::new();
    for (name, value) in tags.chain(metadata) {
        if !name.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(composition("Invalid mail tracking header name."));
        }
        let name = header::HeaderName::new_from_ascii(name)
            .map_err(|_| composition("Invalid mail tracking header name."))?;
        // Lettre stores only one value per name, but MIME allows repeated tags.
        headers.clear();
        headers.insert_raw(header::HeaderValue::new(name, header_text(value.clone())?));
        write!(formatted, "{headers}").expect("writing to a string cannot fail");
    }
    Ok(formatted)
}

enum Body {
    Single(SinglePart),
    Multipart(MultiPart),
}

pub(super) enum Preview {
    Html(String),
    Text(String),
}

impl Preview {
    pub(super) async fn render(
        mut content: Content,
        views: &Factory,
        markdown: &Markdown,
        mailable: &dyn super::Mailable,
    ) -> MailResult<Self> {
        if let Some(html) = render_html(&mut content, views, markdown)? {
            return inline_attachment::preview(html, mailable)
                .await
                .map(Self::Html);
        }
        render(
            content.text,
            content.text_view.as_deref(),
            &content.with,
            views,
            Format::PlainText,
        )?
        .map(Self::Text)
        .ok_or_else(|| composition("The mailable has no content."))
    }
}

fn render_html(
    content: &mut Content,
    views: &Factory,
    markdown: &Markdown,
) -> MailResult<Option<String>> {
    match content.markdown.as_deref() {
        Some(view) => markdown
            .render_html(view, &content.with, views, content.theme.as_deref())
            .map(Some),
        None => render(
            content.html.take(),
            content.view.as_deref(),
            &content.with,
            views,
            Format::Html,
        ),
    }
}

fn render(
    literal: Option<String>,
    view: Option<&str>,
    data: &crate::view::ViewData,
    views: &Factory,
    format: Format,
) -> MailResult<Option<String>> {
    match view {
        Some(view) => views
            .render_as(view, data, format)
            .map(Some)
            .map_err(composition),
        None => Ok(literal),
    }
}

fn header_text(value: String) -> MailResult<String> {
    if value.chars().any(char::is_control) {
        return Err(composition(
            "Mail header values cannot contain control characters.",
        ));
    }
    Ok(value)
}

pub(super) fn mailbox(address: Address) -> MailResult<Mailbox> {
    let address_value = address
        .address
        .parse()
        .map_err(|_| composition("Invalid mailbox address."))?;
    Ok(Mailbox::new(
        address.name.map(header_text).transpose()?,
        address_value,
    ))
}

/// 供应商接受邮件后返回的回执，不保留正文或收件人。
#[derive(Clone, Debug, Default)]
pub struct SentMessage {
    id: Option<String>,
    headers: Vec<&'static str>,
}

impl SentMessage {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: Some(id.into()),
            headers: Vec::new(),
        }
    }

    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    pub(super) fn with_header(mut self, name: &'static str) -> Self {
        self.headers.push(name);
        self
    }
}

impl PartialEq for SentMessage {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for SentMessage {}

/// 本地门面与投递事件同时保留已发送邮件及供应商回执。
#[derive(Clone)]
pub struct DeliveredMessage {
    pub message: Email,
    pub receipt: SentMessage,
}

impl DeliveredMessage {
    pub fn id(&self) -> Option<&str> {
        self.receipt.id()
    }

    pub(super) fn new(mut message: Email, receipt: SentMessage) -> Self {
        if let Some(id) = receipt.id() {
            let headers = receipt
                .headers
                .iter()
                .map(|name| {
                    header::HeaderValue::new(
                        header::HeaderName::new_from_ascii_str(name),
                        id.into(),
                    )
                })
                .collect();
            message.set_receipt_headers(headers);
        }
        Self { message, receipt }
    }
}
