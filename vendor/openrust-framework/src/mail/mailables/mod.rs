//! Structured definitions used when composing a mailable.

use serde::{Deserialize, Serialize};

mod attachment;
pub use attachment::AttachmentSource;

/// A mailbox and its optional display name.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Address {
    pub address: String,
    pub name: Option<String>,
}

impl Address {
    pub fn new(email: impl Into<String>) -> Self {
        Self {
            address: email.into(),
            name: None,
        }
    }

    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn email(&self) -> &str {
        &self.address
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub(crate) fn normalize_domain(&mut self) {
        if let Some((local, domain)) = self.address.rsplit_once('@')
            && let Ok(ascii) = idna::domain_to_ascii(domain)
            && ascii != domain
        {
            self.address = format!("{local}@{ascii}");
        }
    }

    #[doc(hidden)]
    pub fn into_ascii(mut self) -> Self {
        self.normalize_domain();
        self
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Some(name) = self.name().filter(|name| !name.is_empty()) else {
            return f.write_str(self.email());
        };
        if name
            .chars()
            .all(|c| c.is_alphanumeric() || " !#$%&'*+-/=?^_`{|}~".contains(c))
        {
            write!(f, "{name} <{}>", self.address)
        } else {
            let quoted = name.replace('\\', "\\\\").replace('"', "\\\"");
            write!(f, "\"{quoted}\" <{}>", self.address)
        }
    }
}

impl From<&str> for Address {
    fn from(address: &str) -> Self {
        Self::new(address)
    }
}

impl From<String> for Address {
    fn from(address: String) -> Self {
        Self::new(address)
    }
}

impl From<&String> for Address {
    fn from(address: &String) -> Self {
        Self::new(address)
    }
}

impl From<&Address> for Address {
    fn from(address: &Address) -> Self {
        address.clone()
    }
}

impl<E: Into<String>, N: Into<String>> From<(E, N)> for Address {
    fn from((email, name): (E, N)) -> Self {
        Self::new(email).with_name(name)
    }
}

/// 将单个收件人或有序集合转换为投递地址。
pub trait Recipients {
    fn into_addresses(self) -> Vec<Address>;
}

impl<T: Into<Address>> Recipients for T {
    fn into_addresses(self) -> Vec<Address> {
        vec![self.into()]
    }
}

impl<T: Into<Address>> Recipients for Vec<T> {
    fn into_addresses(self) -> Vec<Address> {
        self.into_iter().map(Into::into).collect()
    }
}

impl<T: Into<Address>, const N: usize> Recipients for [T; N] {
    fn into_addresses(self) -> Vec<Address> {
        self.into_iter().map(Into::into).collect()
    }
}

impl<'a, T> Recipients for &'a [T]
where
    &'a T: Into<Address>,
{
    fn into_addresses(self) -> Vec<Address> {
        self.iter().map(Into::into).collect()
    }
}

impl<'a, T> Recipients for &'a Vec<T>
where
    &'a T: Into<Address>,
{
    fn into_addresses(self) -> Vec<Address> {
        self.as_slice().into_addresses()
    }
}

/// The subject, sender, and recipient metadata of a mailable.
#[derive(Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct Envelope {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub delivery_id: String,
    pub from: Option<Address>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_path: Option<String>,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub bcc: Vec<Address>,
    pub reply_to: Vec<Address>,
    pub subject: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub named_tags: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub transport_options: std::collections::BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub metadata: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub using: Vec<crate::mail::MessageCustomization>,
}

/// The text, HTML, or named views for a mailable.
#[derive(Clone, Default, Deserialize, Serialize)]
pub struct Content {
    pub text: Option<String>,
    pub html: Option<String>,
    pub text_view: Option<String>,
    pub view: Option<String>,
    #[serde(default)]
    pub markdown: Option<String>,
    /// A theme override for this Markdown message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    pub with: crate::view::ViewData,
}

/// An attachment with an explicit file name, MIME type, and contents.
#[derive(Clone, Deserialize, Serialize)]
pub struct Attachment {
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// An attachment addressed by a Content-ID in the HTML body.
#[derive(Clone, Deserialize, Serialize)]
pub struct InlineAttachment {
    pub content_id: String,
    pub attachment: Attachment,
}

impl InlineAttachment {
    pub fn new(content_id: impl Into<String>, attachment: Attachment) -> Self {
        Self {
            content_id: content_id.into(),
            attachment,
        }
    }

    pub fn cid(&self) -> String {
        format!("cid:{}", self.content_id)
    }
}

/// The message identifier, references, and custom headers of a mailable.
#[derive(Clone, Default, Deserialize, Serialize)]
pub struct Headers {
    pub message_id: Option<String>,
    pub references: Vec<String>,
    pub text: std::collections::BTreeMap<String, String>,
}
