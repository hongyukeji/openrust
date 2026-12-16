use super::{
    Address, Attachment, MailResult, Mailable, Recipients,
    mailables::{Content, Envelope, Headers},
};

/// 不在调试信息中输出正文。
#[derive(Clone)]
pub struct Body(BodyKind);

#[derive(Clone)]
enum BodyKind {
    Literal(String),
    View(Box<crate::view::View>),
    Generated(Box<crate::view::View>),
}

impl From<crate::view::View> for Body {
    fn from(value: crate::view::View) -> Self {
        Self(BodyKind::View(Box::new(value)))
    }
}

impl Body {
    fn render(&self, format: crate::view::Format) -> MailResult<String> {
        match &self.0 {
            BodyKind::Literal(text) => Ok(text.clone()),
            BodyKind::View(view) => view.render_for_mail(format).map_err(super::composition),
            BodyKind::Generated(view) => {
                let html = view
                    .render_for_mail(crate::view::Format::TextVersion)
                    .map_err(super::composition)?;
                Ok(super::text::from_html(&html))
            }
        }
    }
}

impl From<String> for Body {
    fn from(value: String) -> Self {
        Self(BodyKind::Literal(value))
    }
}

impl From<&str> for Body {
    fn from(value: &str) -> Self {
        value.to_owned().into()
    }
}

impl From<&String> for Body {
    fn from(value: &String) -> Self {
        value.clone().into()
    }
}

impl From<crate::http::Html> for Body {
    fn from(value: crate::http::Html) -> Self {
        value.into_string().into()
    }
}

impl std::fmt::Debug for Body {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            BodyKind::Literal(text) => f.debug_tuple("Body").field(&text.len()).finish(),
            _ => f.write_str("Body(View)"),
        }
    }
}

/// 直接构造可发送、排队或后台投递的邮件。
#[derive(Clone, Default)]
#[must_use]
pub struct Message {
    envelope: Envelope,
    option_error: Option<String>,
    html: Option<Body>,
    text: Option<Body>,
    headers: Headers,
    attachments: Vec<Attachment>,
    files: Vec<super::mailables::Attachment>,
    inline: Vec<super::mailables::InlineAttachment>,
    content: Option<Box<Content>>,
}

impl Message {
    pub(crate) fn from_mailable(mail: &(impl Mailable + ?Sized)) -> crate::Result<Self> {
        Ok(Self {
            envelope: mail.envelope()?,
            headers: mail.headers()?,
            content: Some(Box::new(mail.content()?)),
            files: mail.attachments()?,
            attachments: mail.attachment_sources()?,
            inline: mail.inline_attachments()?,
            ..Self::default()
        })
    }

    // 分段邮件预览只读取正文和 HTML 引用的内嵌资源。仅实现 build 的邮件由其构造器提供正文。
    pub(super) fn for_rendering(mail: &dyn Mailable) -> MailResult<Self> {
        let content = mail.content()?;
        let html = content.html.is_some() || content.view.is_some() || content.markdown.is_some();
        if !html && content.text.is_none() && content.text_view.is_none() {
            return mail.build().map_err(super::composition);
        }
        Ok(Self {
            content: Some(Box::new(content)),
            inline: if html {
                mail.inline_attachments()?
            } else {
                Vec::new()
            },
            ..Self::default()
        })
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub(super) fn append_attachments(self, draft: &mut super::MessageDraft) {
        // 定制器已追加延迟解析的附件时，后续附件也按相同顺序解析。
        if !draft.attachment_sources.is_empty() {
            draft
                .attachment_sources
                .extend(self.files.into_iter().map(Attachment::from));
            draft.attachment_sources.extend(self.attachments);
            draft.attachment_sources.extend(
                self.inline
                    .into_iter()
                    .map(|item| Attachment::from(item.attachment).inline(item.content_id)),
            );
            return;
        }
        draft.attachments.extend(self.files);
        draft.attachment_sources.extend(self.attachments);
        draft.inline_attachments.extend(self.inline);
    }

    pub fn from(mut self, address: impl Into<Address>) -> Self {
        self.envelope.from = Some(address.into());
        self
    }

    pub fn reply_to(mut self, recipients: impl Recipients) -> Self {
        self.envelope.reply_to.extend(recipients.into_addresses());
        self
    }

    pub fn to(mut self, recipients: impl Recipients) -> Self {
        self.envelope.to.extend(recipients.into_addresses());
        self
    }

    pub fn cc(mut self, recipients: impl Recipients) -> Self {
        self.envelope.cc.extend(recipients.into_addresses());
        self
    }

    pub fn bcc(mut self, recipients: impl Recipients) -> Self {
        self.envelope.bcc.extend(recipients.into_addresses());
        self
    }

    pub fn subject(mut self, subject: impl Into<String>) -> Self {
        self.envelope.subject = subject.into();
        self
    }

    pub fn html(mut self, html: impl Into<Body>) -> Self {
        self.html = Some(html.into());
        self
    }

    pub fn text(mut self, text: impl Into<Body>) -> Self {
        self.text = Some(text.into());
        self
    }

    pub fn view(mut self, view: crate::view::View) -> Self {
        if matches!(&self.text, None | Some(Body(BodyKind::Generated(_)))) {
            self.text = Some(Body(BodyKind::Generated(Box::new(view.clone()))));
        }
        self.html = Some(view.into());
        self
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.text.insert(name.into(), value.into());
        self
    }

    pub fn tag(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.envelope.named_tags.push((name.into(), value.into()));
        self
    }

    pub fn with<T: super::TransportOption>(mut self, option: T) -> Self {
        match serde_json::to_value(option) {
            Ok(value) => {
                self.envelope
                    .transport_options
                    .insert(T::NAME.into(), value);
            }
            Err(error) => {
                self.option_error = Some(format!("邮件传输选项 {} 序列化失败：{error}", T::NAME))
            }
        }
        self
    }

    pub fn attach(mut self, attachment: impl Into<Attachment>) -> Self {
        self.attachments.push(attachment.into());
        self
    }

    pub fn embed(self, id: impl Into<String>, image: impl Into<Attachment>) -> Self {
        self.attach(image.into().inline(id.into()))
    }
}

impl Mailable for Message {
    fn build(&self) -> crate::Result<Self> {
        Ok(self.clone())
    }

    fn envelope(&self) -> MailResult<Envelope> {
        if let Some(error) = &self.option_error {
            return Err(super::composition(error.clone()));
        }
        self.envelope.validate_tags()?;
        Ok(self.envelope.clone())
    }
    fn content(&self) -> MailResult<Content> {
        use crate::view::Format;
        let mut content = self.content.as_deref().cloned().unwrap_or_default();
        if let Some(body) = &self.html {
            content.markdown = None;
            content.view = None;
            content.html = Some(body.render(Format::Html)?);
        }
        if let Some(body) = &self.text {
            content.text_view = None;
            content.text = Some(body.render(Format::PlainText)?);
        }
        Ok(content)
    }
    fn headers(&self) -> MailResult<Headers> {
        Ok(self.headers.clone())
    }
    fn attachments(&self) -> MailResult<Vec<super::mailables::Attachment>> {
        Ok(self.files.clone())
    }
    fn inline_attachments(&self) -> MailResult<Vec<super::mailables::InlineAttachment>> {
        Ok(self.inline.clone())
    }
    fn attachment_sources(&self) -> MailResult<Vec<Attachment>> {
        Ok(self.attachments.clone())
    }
}

impl crate::http::IntoResponse for Message {
    fn into_response(self) -> crate::http::Response {
        crate::http::IntoResponse::into_response(super::render(self))
    }
}
