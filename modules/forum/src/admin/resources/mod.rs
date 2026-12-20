mod sanctions;
openrust_admin::register_resource!(sanctions::Sanctions);
mod reports;
openrust_admin::register_resource!(reports::Reports);
mod replies;
pub(crate) use replies::Replies;
openrust_admin::register_resource!(replies::Replies);
mod boards;
mod moderation;
mod topics;
openrust_admin::register_resource!(boards::Boards);
openrust_admin::register_resource!(moderation::Moderation);

openrust_admin::register_resource!(topics::Topics);

pub use topics::Topics as TopicResource;
