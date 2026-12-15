//! Mail composition, mailer selection, and delivery.

mod background;
mod builder;
mod drivers;
pub mod events;
mod facade;
mod inline_attachment;
mod mail_fake;
pub mod resend;
mod text;
mod typed_fake;
pub use typed_fake::{QueuedEmail, SentEmail, TypedMailFake, fake};
mod mail_manager;
mod mail_service_provider;
mod mailable;
pub mod mailables;
mod mailer;
mod markdown;
mod markdown_components;
mod message;
mod message_customization;
mod pending_mail;
mod send_queued_mailable;
pub mod transport;

use std::{error::Error, future::Future, pin::Pin};

pub use drivers::{Drivers, MailerDefinition};
pub use facade::Mail;
pub use mail_fake::{MailFake, RecordedMail};
pub use mail_manager::MailManager;
pub use mail_service_provider::MailServiceProvider;
pub use mailable::Mailable;
pub use openrust_routing_macros::Mailable;
pub use transport::Transport;

#[doc(hidden)]
pub fn __view_field(value: &impl serde::Serialize) -> MailResult<crate::view::ViewValue> {
    serde_json::to_value(value)
        .map(Into::into)
        .map_err(composition)
}
pub use builder::{Body, Message};
pub use mailables::{Address, Recipients};
pub use mailer::Mailer;
pub use markdown::Markdown;
pub use message::{DeliveredMessage, Email, SentMessage};

/// 传输专用的可序列化选项，名称在排队和投递之间保持稳定。
pub trait TransportOption: serde::Serialize + serde::de::DeserializeOwned {
    const NAME: &'static str;
}
pub use mailables::AttachmentSource as Attachment;
pub use message_customization::{MessageCustomization, MessageDraft};
pub use pending_mail::{BoundPendingMail, PendingMail, PendingQueue, PendingSend};
pub use send_queued_mailable::SendQueuedMailable;

/// 在发送时解析当前应用的邮件器。
pub fn to(recipients: impl Recipients) -> PendingMail {
    PendingMail::deferred().to(recipients)
}

pub fn mailer(name: impl Into<String>) -> PendingMail {
    PendingMail::deferred().mailer(name)
}

/// 在当前应用中同步预览邮件，不解析传输驱动，也不要求收件人。
#[track_caller]
pub fn render<M: Mailable>(mailable: M) -> crate::Result<Email> {
    use crate::support::facades::Facade as _;
    Mail::get_facade_root()?.render_email(&mailable)
}

#[track_caller]
pub fn send<M: Mailable>(mailable: M) -> PendingSend<M> {
    PendingMail::deferred().send(mailable)
}

#[track_caller]
pub fn queue<M: Mailable>(mailable: M) -> PendingQueue<M> {
    PendingMail::deferred().queue(mailable)
}

#[track_caller]
pub fn send_background<M: Mailable + 'static>(mailable: M) -> crate::Result<()> {
    PendingMail::deferred().send_background(mailable)
}

/// An asynchronous mail operation.
pub type MailFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The result of a mail operation.
pub type MailResult<T> = Result<T, MailError>;

fn render_span() -> tracing::Span {
    tracing::debug_span!(
        target: "mail",
        "mail",
        otel.name = "mail.render",
        otel.status_code = tracing::field::Empty,
        error.type = tracing::field::Empty,
        sentry.name = "mail.render",
        sentry.op = "mail.render",
    )
}

/// A configuration, composition, queue, or transport failure.
#[derive(Debug)]
#[non_exhaustive]
pub enum MailError {
    UnknownMailer {
        name: String,
    },
    Composition {
        source: Box<dyn Error + Send + Sync>,
    },
    Transport {
        source: Box<dyn Error + Send + Sync>,
    },
    Queue(crate::queue::QueueError),
}

impl std::fmt::Display for MailError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownMailer { name } => write!(f, "Mailer [{name}] is not defined."),
            Self::Composition { source } => write!(f, "Mail composition failed: {source}"),
            Self::Transport { source } => write!(f, "Mail transport failed: {source}"),
            Self::Queue(source) => write!(f, "Mail queue failed: {source}"),
        }
    }
}

impl Error for MailError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::UnknownMailer { .. } => None,
            Self::Composition { source } | Self::Transport { source } => Some(source.as_ref()),
            Self::Queue(source) => Some(source),
        }
    }
}

pub(crate) fn composition(source: impl Into<Box<dyn Error + Send + Sync>>) -> MailError {
    MailError::Composition {
        source: source.into(),
    }
}

fn transport(source: impl Into<Box<dyn Error + Send + Sync>>) -> MailError {
    MailError::Transport {
        source: source.into(),
    }
}

pub(crate) use pending_mail::Recipients as DeliveryRecipients;
pub(crate) use send_queued_mailable::PreparedMail;

mod address_defaults;
