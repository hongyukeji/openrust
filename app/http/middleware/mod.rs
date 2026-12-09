//! 应用 HTTP 中间件。

#[cfg(feature = "inertia")]
pub(crate) struct HandleInertiaRequests;

#[cfg(feature = "inertia")]
impl openrust::inertia::Middleware for HandleInertiaRequests {}
