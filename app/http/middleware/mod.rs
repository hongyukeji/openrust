//! 应用 HTTP 中间件。

#[cfg(feature = "inertia")]
pub(crate) struct HandleInertiaRequests;

#[cfg(feature = "inertia")]
impl openrust::inertia::Middleware for HandleInertiaRequests {
    fn error_page(&self) -> Option<&str> {
        (openrust::support::facades::Config::boolean_with_default("inertia.home", false)
            .unwrap_or(false))
        .then_some("Error")
    }
}
