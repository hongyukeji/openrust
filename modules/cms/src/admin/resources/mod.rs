mod entries;
pub(crate) use entries::Entries;
mod models;
mod sections;

openrust_admin::register_resource!(entries::Entries);
openrust_admin::register_resource!(models::Models);
openrust_admin::register_resource!(sections::Sections);
