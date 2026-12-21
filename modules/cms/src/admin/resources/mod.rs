mod entries;
pub(crate) use entries::Entries;
mod models;
mod reviews;
pub(crate) use reviews::Reviews;
mod navigation;
mod sections;
openrust_admin::register_resource!(navigation::Navigation<true>);
openrust_admin::register_resource!(navigation::Navigation<false>);
openrust_admin::register_resource!(reviews::Reviews);

openrust_admin::register_resource!(entries::Entries);
openrust_admin::register_resource!(models::Models);
openrust_admin::register_resource!(sections::Sections);
mod themes;
openrust_admin::register_resource!(themes::Themes);
mod placements;
pub(crate) use placements::Placements;
openrust_admin::register_resource!(Placements);
