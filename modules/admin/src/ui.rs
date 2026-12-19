use openrust::{
    http::{HttpError, HttpFuture, Request, Response},
    routing::{RouteGroup, Router, RoutingError},
    support::facades::{App, Auth, Config, Url},
    url::vendor_asset,
};

pub fn routes(router: &mut Router) -> Result<(), RoutingError> {
    let group = RouteGroup::new()
        .prefix("admin")
        .middleware_name("auth.session");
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
        if Auth::user(request).await?.is_some() && !openrust_admin::panel::allowed(request).await? {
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
        #[cfg(feature = "settings")]
        let config = {
            let mut config = config;
            super::brand::apply_brand(&mut config).await?;
            config
        };
        let current = App::current_locale()?;
        let language =
            openrust::localization::bundled_locale(&current).unwrap_or_else(|| "en".into());
        let selection = request
            .extensions()
            .get::<openrust::http::middleware::LocaleSelection>();
        let query_key = selection
            .and_then(|s| s.query_parameter.as_deref())
            .map(attribute)
            .unwrap_or_default();
        let preference = selection.is_some_and(|s| s.preference.is_some());
        let can_clear = preference && selection.is_some_and(|s| s.can_store);
        let parameter = selection
            .filter(|selection| selection.from_query)
            .and_then(|selection| selection.query_parameter.as_deref())
            .map(attribute)
            .unwrap_or_default();
        let current = attribute(&current);
        let direction = if language == "ar" { "rtl" } else { "ltr" };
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
        let site = attribute(config["website_name"].as_str().unwrap_or_default());
        let image = |key: &str| {
            let path = config[key].as_str().unwrap_or_default();
            if let Some(id) = path
                .strip_prefix("media:")
                .and_then(|v| v.parse::<u64>().ok())
            {
                format!("{api}/branding/{id}")
            } else if path.starts_with('/') && !path.starts_with("//") {
                attribute(path)
            } else {
                String::new()
            }
        };
        let logo = image("brand_logo");
        let background = image("brand_background");
        let layout = match config["brand_layout"].as_str() {
            Some("mixed") => "mixed",
            Some("top") => "top",
            _ => "side",
        };
        let watermark = config["brand_watermark"].as_bool().unwrap_or(false);
        let icon = image("website_icon");
        let icon = if icon.is_empty() {
            String::new()
        } else {
            format!(r#"<link rel="icon" href="{icon}">"#)
        };
        let html = format!(
            r#"<!DOCTYPE html><html lang="{language}" dir="{direction}"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title>
<meta name="application-name" content="{site}">{icon}
<link rel="stylesheet" href="{css}"></head><body><div id="admin" data-api="{api}" data-logo="{logo}" data-background="{background}" data-layout="{layout}" data-watermark="{watermark}" data-resource="{resource}" data-primary="{primary}" data-components="{module}" data-locale-key="{parameter}" data-locale="{current}" data-language-query="{query_key}" data-preference="{preference}" data-clear-locale="{can_clear}"></div>
<script type="module" src="{js}"></script></body></html>"#
        );
        Ok(Response::new(html)
            .with_header("content-type", "text/html; charset=utf-8")
            .with_header("cache-control", "private, no-store"))
    })
}
