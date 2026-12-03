//! Application assembly entry point.

pub(crate) mod app;
pub(crate) mod packages;
mod providers;

pub use app::create_application;
