//! Mail composition, mailer selection, and delivery.

mod drivers;
pub mod events;
mod facade;
mod inline_attachment;
mod mail_fake;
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
pub use transport::Transport;
pub use facade::Mail;
pub use mail_fake::{MailFake, RecordedMail};
pub use mail_manager::MailManager;
pub use mail_service_provider::MailServiceProvider;
pub use mailable::Mailable;
pub use mailables::Address;
pub use mailer::Mailer;
pub use markdown::Markdown;
pub use message::{Message, SentMessage};
pub use message_customization::{MessageCustomization, MessageDraft};
pub use pending_mail::PendingMail;
pub use send_queued_mailable::SendQueuedMailable;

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

fn composition(source: impl Into<Box<dyn Error + Send + Sync>>) -> MailError {
    MailError::Composition {
        source: source.into(),
    }
}

fn transport(source: impl Into<Box<dyn Error + Send + Sync>>) -> MailError {
    MailError::Transport {
        source: source.into(),
    }
}

pub(crate) use pending_mail::Recipients;
pub(crate) use send_queued_mailable::PreparedMail;

mod address_defaults;
