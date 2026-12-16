//! Application assembly entry point.

pub(crate) mod app;
pub(crate) mod packages;
mod providers;

pub use app::{configure, create};

// 将应用编译期入口绑定到默认构建器；显式 configure_at 的独立宿主不继承它们。
openrust::application_defaults!(crate);
