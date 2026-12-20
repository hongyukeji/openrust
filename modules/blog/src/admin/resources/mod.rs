mod articles;
mod categories;
mod comments;
mod reviews;
mod tags;

pub(crate) use reviews::Reviews;
pub use tags::Tags as TagResource;

openrust_admin::register_resource!(categories::Categories);
openrust_admin::register_resource!(tags::Tags);

openrust_admin::register_resource!(articles::Articles);
openrust_admin::register_resource!(reviews::Reviews);

pub use articles::Articles as ArticleResource;

openrust_admin::register_resource!(comments::Comments);
mod reports;
openrust_admin::register_resource!(reports::Reports);
