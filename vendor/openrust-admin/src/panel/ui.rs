use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RouteGroup, Router, RoutingError},
    support::facades::{App, Auth, Config, Facade, Url, View},
    url::vendor_asset,
    view::IntoViewData,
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

fn page(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        // 浏览器仍需公开登录页切换账号。保留 403，资源接口独立鉴权。
        let denied =
            Auth::user(request).await?.is_some() && !crate::panel::allowed(request).await?;
        if denied && request.expects_json() {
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
        let api = me.trim_end_matches("/me");
        let css = vendor_asset("admin", "app.css");
        let js = vendor_asset("admin", "admin.js");
        let config = Config::get("admin")?.unwrap_or_default();
        #[cfg(feature = "settings")]
        let config = {
            let mut config = config;
            crate::brand::apply_brand(&mut config).await?;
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
            .unwrap_or_default();
        let preference = selection.is_some_and(|s| s.preference.is_some());
        let can_clear = preference && selection.is_some_and(|s| s.can_store);
        let parameter = selection
            .filter(|selection| selection.from_query)
            .and_then(|selection| selection.query_parameter.as_deref())
            .unwrap_or_default();
        let direction = if language == "ar" { "rtl" } else { "ltr" };
        let title = config["title"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("OpenRust Admin");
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
        let site = config["website_name"].as_str().unwrap_or_default();
        let image = |key: &str| {
            let path = config[key].as_str().unwrap_or_default();
            if let Some(id) = path
                .strip_prefix("media:")
                .and_then(|v| v.parse::<u64>().ok())
            {
                format!("{api}/branding/{id}")
            } else if path.starts_with('/') && !path.starts_with("//") {
                path.to_owned()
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
        let data = serde_json::json!({
            "language":language,
            "direction":direction,
            "title":title,
            "site":site,
            "icon":icon,
            "css":css,
            "api":api,
            "logo":logo,
            "background":background,
            "layout":layout,
            "watermark":watermark.to_string(),
            "resource":resource,
            "primary":primary,
            "module":module,
            "parameter":parameter,
            "current":current,
            "query_key":query_key,
            "preference":preference.to_string(),
            "can_clear":can_clear.to_string(),
            "js":js
        })
        .into_view_data()?;
        let factory = View::get_facade_root()?;
        let html = factory.render("admin::app", &data)?;
        Ok(Response::new(html)
            .with_status(if denied {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::OK
            })
            .with_header("content-type", "text/html; charset=utf-8")
            .with_header("cache-control", "private, no-store"))
    })
}
