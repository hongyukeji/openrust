#[path = "../../../app/models/user.rs"]
mod user;
pub use user::User;

use openrust_admin::{
    WebhookDeliveries, WebhookEndpoints, WebhookReceipts, WebhookScope, register_page,
};

struct Incoming;
impl WebhookScope for Incoming {
    const SCOPE: &'static str = "webhook-recovery-scope";
    const INBOUND_PROFILES: &'static [&'static str] = &["processing-recovery"];
}

struct Outgoing;
impl WebhookScope for Outgoing {
    const SCOPE: &'static str = "webhook-outbound-test";
    const OUTBOUND_ENDPOINTS: &'static [&'static str] = &["replay"];
}

register_page!(WebhookReceipts<Incoming>);
register_page!(WebhookDeliveries<Outgoing>);
register_page!(WebhookEndpoints<Outgoing>);
