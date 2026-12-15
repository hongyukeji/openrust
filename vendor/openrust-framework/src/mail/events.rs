use crate::contracts::events::Event;

use super::{DeliveredMessage, Email};

/// Emitted before a composed message is handed to a mail transport.
pub struct MessageSending {
    pub mailer: String,
    pub message: Email,
}

impl Event for MessageSending {
    fn name(&self) -> &str {
        "MessageSending"
    }
}

/// Emitted when the selected transport accepts the message.
pub struct MessageSent {
    pub mailer: String,
    pub sent: DeliveredMessage,
    pub mailable: String,
    pub queued: bool,
}

impl Event for MessageSent {
    fn name(&self) -> &str {
        "MessageSent"
    }
}
