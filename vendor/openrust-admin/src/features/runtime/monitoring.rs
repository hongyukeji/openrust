use openrust::{http::Request, support::facades::Url};
use serde_json::{Value, json};

/// 仅提供已登记的同源入口。监控授权回调失败时隐藏该入口。
fn route(name: &str) -> Option<String> {
    Url::route(name, &[], false)
        .ok()
        .filter(|url| url.starts_with('/') && !url.starts_with("//") && !url.contains('\\'))
}

pub(crate) async fn links(request: &mut Request) -> Vec<Value> {
    let mut links = Vec::new();
    #[cfg(feature = "horizon")]
    if let Some(url) = route("horizon.index")
        && let Ok(dashboard) = openrust_horizon::Horizon::manager()
        && dashboard.allowed(request).await.unwrap_or(false)
    {
        links.push(json!({"name":"Horizon","url":url}));
    }
    #[cfg(feature = "pulse")]
    if let Some(url) = route("pulse")
        && openrust_pulse::http::middleware::Authorize::allowed(request)
            .await
            .unwrap_or(false)
    {
        links.push(json!({"name":"Pulse","url":url}));
    }
    #[cfg(feature = "telescope")]
    {
        use openrust::support::facades::Facade;
        if let Some(url) = route("telescope")
            && let Ok(telescope) = openrust_telescope::facades::Telescope::get_facade_root()
            && telescope.check(request).await.unwrap_or(false)
        {
            links.push(json!({"name":"Telescope","url":url}));
        }
    }
    #[cfg(feature = "chat")]
    if let Some(url) = route("chat")
        && openrust::auth::Auth::user(request)
            .await
            .is_ok_and(|user| user.is_some())
    {
        links.push(json!({"name":"Chat","url":url}));
    }
    links
}
