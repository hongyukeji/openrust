mod admin;
#[path = "../config/forum.rs"]
mod configuration;
mod http;
mod policies;
mod providers;
mod public_content;
mod repositories;
mod routes;
mod services;

pub use admin::TopicResource;
pub use providers::package_providers;
