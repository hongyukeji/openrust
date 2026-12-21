mod admin;
#[path = "../config/blog.rs"]
mod configuration;
mod console;
mod providers;
mod public_content;
mod repositories;
mod services;

/// 供依赖博客的模块绑定文章插槽或复用标签选择范围。
pub use admin::{ArticleResource, TagResource};
pub use providers::package_providers;
mod http;
mod routes;
