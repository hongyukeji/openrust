use openrust::{
    http::{HttpError, HttpFuture, Request, Response},
    routing::{RouteGroup, Router, RoutingError},
    support::facades::{Auth, Config, Gate, Url},
    url::vendor_asset,
};

pub fn routes(router: &mut Router) -> Result<(), RoutingError> {
    let group = RouteGroup::new().prefix("admin");
    router.group_with(group, |router| {
        router.get("/", page).name("admin.home");
        router.get("/{resource}", page).name("admin.resource");
        Ok(())
    })
}

fn attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn page(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        // 访客使用同一个页面登录，资源接口仍逐次验证身份和权限。
        if Auth::user(request).await?.is_some()
            && !Gate::allows(request, "admin.access", &[]).await?
        {
            return Err(openrust::abort(403).into());
        }
        let resource = request.route("resource").unwrap_or_default();
        if !resource
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return Err(HttpError::NotFound);
        }
        let me = Url::route("admin.api.me", &[], false)?;
        let api = attribute(me.trim_end_matches("/me"));
        let css = attribute(&vendor_asset("admin", "app.css"));
        let js = attribute(&vendor_asset("admin", "admin.js"));
        let config = Config::get("admin")?.unwrap_or_default();
        let title = attribute(
            config["title"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("OpenRust Admin"),
        );
        let primary = config["primary"]
            .as_str()
            .filter(|s| {
                s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
            })
            .unwrap_or_default();
        let module = config["components"]
            .as_str()
            .filter(|s| {
                s.starts_with('/')
                    && !s.starts_with("//")
                    && s.ends_with(".js")
                    && s.bytes().all(|b| {
                        b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'.' | b'_')
                    })
            })
            .unwrap_or_default();
        let html = format!(
            r#"<!DOCTYPE html><html lang="zh-Hans"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title>
<link rel="stylesheet" href="{css}"></head><body><div id="admin" data-api="{api}" data-resource="{resource}" data-primary="{primary}" data-components="{module}"></div>
<script type="module" src="{js}"></script></body></html>"#
        );
        Ok(Response::new(html)
            .with_header("content-type", "text/html; charset=utf-8")
            .with_header("cache-control", "private, no-store"))
    })
}
