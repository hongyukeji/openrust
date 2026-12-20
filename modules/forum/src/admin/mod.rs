mod resources;

pub(crate) use resources::Replies;
pub use resources::TopicResource;
pub(crate) const FILES: openrust_admin::RelationSelect = openrust_admin::RelationSelect::media(
    "attachment_ids",
    "附件",
    openrust_admin::MediaKind::File,
    8,
);
