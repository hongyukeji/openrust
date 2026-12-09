//! 应用 HTTP 中间件。

#[cfg(feature = "inertia")]
use openrust::{
    contracts::session::Session as _,
    http::{HttpError, Request},
    inertia::{Props, props},
    support::facades::Config,
};

#[cfg(feature = "inertia")]
pub(crate) struct HandleInertiaRequests;

#[cfg(feature = "inertia")]
impl openrust::inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> Result<Props, HttpError> {
        let status = request
            .session()
            .ok()
            .and_then(|session| session.get("status"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        Ok(props! {
            name => Config::string_or("app.name", "OpenRust"),
            status,
        })
    }

    fn error_page(&self) -> Option<&str> {
        Config::boolean_with_default("inertia.home", false)
            .unwrap_or(false)
            .then_some("Error")
    }
}
