//! OpenRust's Reverb server and Pusher-compatible protocol.

extern crate self as openrust_reverb;

/// 发布到应用的配置与包本身共用编译开关。
pub const SCALING_ENABLED: bool = cfg!(feature = "redis");

mod broadcaster;
#[path = "../config/reverb.rs"]
mod configuration;
mod servers;

pub use broadcaster::{ReverbBroadcaster, ReverbServiceProvider};

pub mod protocols;

/// The service providers registered by OpenRust package discovery.
pub fn package_providers() -> Vec<Box<dyn openrust::support::ServiceProvider>> {
    vec![Box::new(ReverbServiceProvider)]
}
