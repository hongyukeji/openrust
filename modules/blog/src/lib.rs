mod admin;
#[path = "../config/blog.rs"]
mod configuration;
mod providers;
mod repositories;
mod services;

/// 供显式依赖博客的业务模块复用标签选择范围和权限。
pub use admin::TagResource;
pub use providers::package_providers;
mod http;
mod routes;
