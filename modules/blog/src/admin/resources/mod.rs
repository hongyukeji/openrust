mod articles;
mod categories;
mod tags;
openrust_admin::register_resource!(categories::Categories);
openrust_admin::register_resource!(tags::Tags);

openrust_admin::register_resource!(articles::Articles);
