use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use openrust::{
    console::{Application as Console, ConsoleError},
    contracts::{http::Kernel as _, routing::UrlRoutable, session::Session as _},
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    prelude::*,
    routing::{
        BindingContext, HandlerId, RouteParameter, RoutingError, UrlError, UrlValue,
        table::{Destination, RouteTable},
        url::RouteParams,
    },
    support::{Date, DateFactory, facades::Url},
    testing::TestApp,
    url::{self, RouteParam},
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
};

async fn escaped_path() -> &'static str {
    "escaped"
}

async fn archive() -> &'static str {
    "archive"
}
async fn home() -> &'static str {
    "home"
}
async fn report() -> &'static str {
    "report"
}
async fn article() -> &'static str {
    "article"
}
async fn ambiguous() -> &'static str {
    "ambiguous"
}
async fn secured() -> &'static str {
    "secured"
}

async fn optional_expiry() -> &'static str {
    "limited"
}

async fn files() -> &'static str {
    "files"
}

async fn missing() -> &'static str {
    "missing"
}

mod public_pages {
    pub(super) async fn show() -> &'static str {
        "public page"
    }
}

mod admin_pages {
    pub(super) async fn show() -> &'static str {
        "admin page"
    }
}

const JINJA_LINKS: &str = r#"{% include "layouts.link" %}"#;
const JINJA_NUMERIC_LINK: &str = r#"{{ values.negative }}|{{ values.fraction * 2 }}|{{ "number" if values.high is number else "other" }}|{{ route("admin_pages::show", values.high) }}"#;

fn template_routes(router: &mut Router, reversed: bool) -> Result<(), RoutingError> {
    type PageRoute = fn(&mut Router) -> Result<(), RoutingError>;
    let mut pages: [PageRoute; 2] = [
        |route| {
            route.get("/articles/{post:slug}", public_pages::show)?;
            route.post("/articles/{post:slug}", public_pages::show)?;
            Ok(())
        },
        |route| {
            route.get("/admin/articles/{post}", admin_pages::show)?;
            Ok(())
        },
    ];
    if reversed {
        pages.reverse();
    }
    for register in pages {
        register(router)?;
    }
    router.get("/template-home", home)?;
    router.get("/template-links", || async {
        openrust::view::view("links", json!({"post": {"id": 12, "slug": "Red Fox"}}))
    })?;
    router.get("/template-numeric-link", || async {
        openrust::view::view(
            "numeric-link",
            json!({"values": {"negative": -42, "fraction": 1.25, "high": u64::MAX}}),
        )
    })?;
    router.get("/blade-links", || async {
        openrust::view::view("blade-links", json!({"name": "Taylor"}))
    })?;
    router.get("/template-error/{case}", |request: Request| async move {
        let name = match request.route("case") {
            Some("ambiguous") => "ambiguous",
            Some("missing-field") => "missing-field",
            Some("partial") => "partial",
            _ => "missing-handler",
        };
        openrust::view::view(name, ())
    })?;
    Ok(())
}

#[tokio::test]
async fn html_templates_generate_handler_urls_when_enabled() {
    let directory = tempfile::tempdir().unwrap();
    let views = directory.path().join("resources/views");
    std::fs::create_dir_all(views.join("layouts")).unwrap();
    for (name, template) in [
        ("links.html", JINJA_LINKS),
        ("numeric-link.html", JINJA_NUMERIC_LINK),
        (
            "layouts/link.html",
            r#"{{ route("public_pages::show", post, tab="a b", sort=2) }}|{{ route("handler_urls::admin_pages::show", post=post) }}|{{ route("home") }}"#,
        ),
        ("layouts/link.blade.html", "Blade layout"),
        ("blade-links.blade.html", "Hello {{ $name }}"),
        ("blade-links.html", "HTML fallback"),
        ("ambiguous.html", r#"{{ route("show", 12) }}"#),
        (
            "missing-field.html",
            r#"{{ route("public_pages::show", {"id": 12}) }}"#,
        ),
        (
            "missing-handler.html",
            r#"{{ route("private_pages::show", 12) }}"#,
        ),
        ("partial.html", r#"{{ route("how", 12) }}"#),
    ] {
        std::fs::write(views.join(name), template).unwrap();
    }
    for reversed in [false, true] {
        let app = Application::configure(directory.path().to_owned())
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    json!({"env": "testing", "locale": "en", "debug": true}),
                )]
                .into())
            })
            .with_routing(
                Routing::default()
                    .routes(move |router: &mut Router| template_routes(router, reversed)),
            )
            .create()
            .unwrap();
        let mut kernel = Kernel::new(app);
        kernel.bootstrap().await.unwrap();
        let kernel = Arc::new(kernel);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let service = axum::Router::new().fallback(move |request: axum::extract::Request| {
            kernel.clone().handle_transport(request)
        });
        let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

        let host = "template.example.test:8300";
        assert_eq!(send(address, host, "/blade-links").await, "Hello Taylor");
        let links = send(address, host, "/template-links").await;
        let numeric = send(address, host, "/template-numeric-link").await;
        if cfg!(feature = "minijinja") {
            assert_eq!(
                numeric,
                "-42|2.5|number|http://template.example.test:8300/admin/articles/18446744073709551615"
            );
            assert_eq!(
                links,
                "http://template.example.test:8300/articles/Red%20Fox?tab=a+b&amp;sort=2|http://template.example.test:8300/admin/articles/12|http://template.example.test:8300/template-home"
            );
            let path = links.split_once('|').unwrap().0;
            let path = path
                .strip_prefix("http://template.example.test:8300")
                .unwrap();
            assert_eq!(
                send(address, host, &path.replace("&amp;", "&")).await,
                "public page"
            );
            for (case, diagnostic) in [
                (
                    "ambiguous",
                    "`handler_urls::admin_pages::show` 或 `handler_urls::public_pages::show`",
                ),
                (
                    "missing-field",
                    "无法生成处理器 `handler_urls::public_pages::show`",
                ),
                (
                    "missing-handler",
                    "`handler_urls::admin_pages::show`, `handler_urls::public_pages::show`",
                ),
                ("partial", "未找到处理器 `how`。请查看 `route:list`。"),
            ] {
                let response = exchange_raw(
                    address,
                    host,
                    &format!("/template-error/{case}"),
                    "Accept: application/json\r\n",
                    500,
                )
                .await;
                assert!(response.contains(diagnostic), "{case}: {response}");
            }
        } else {
            assert_eq!(links, JINJA_LINKS);
            assert_eq!(numeric, JINJA_NUMERIC_LINK);
        }
        server.abort();
        assert!(server.await.unwrap_err().is_cancelled());
    }
}

struct Article;
impl UrlRoutable for Article {
    fn get_route_key(&self) -> Result<Option<UrlValue<'static>>, UrlError> {
        Ok(Some(42_u64.into()))
    }

    fn route_url_attribute(&self, field: &str) -> Result<Option<UrlValue<'static>>, UrlError> {
        Ok((field == "slug").then(|| "the article".into()))
    }

    fn resolve_route_binding(
        _binding: BindingContext<'_>,
    ) -> HttpFuture<'_, Result<Option<Self>, HttpError>> {
        Box::pin(async { Ok(Some(Self)) })
    }
}

struct TenantLabel;

impl RouteParam for TenantLabel {
    fn to_route_param(&self) -> String {
        "AcME".into()
    }

    fn __to_route_field(&self, _: Option<&str>) -> Result<String, String> {
        Err("域名标签不应使用路径字段投影".into())
    }
}

struct UnexpectedConversion;

impl RouteParam for UnexpectedConversion {
    fn to_route_param(&self) -> String {
        panic!("前面的占位符无效时不应继续转换参数")
    }
}

struct Projection(bool);

impl RouteParam for Projection {
    fn to_route_param(&self) -> String {
        "42".into()
    }

    fn __to_route_field(&self, field: Option<&str>) -> Result<String, String> {
        match field {
            Some("slug") if self.0 => Ok("resolved slug".into()),
            None => Ok(self.to_route_param()),
            _ => Err("字段不可用".into()),
        }
    }
}

struct Tab;
impl RouteParam for Tab {
    fn to_route_param(&self) -> String {
        "reports".into()
    }
}

async fn jump() -> Redirect {
    openrust::http::redirect!(archive, year = 2026)
        .status(StatusCode::SEE_OTHER)
        .with_query([("tab", "new entries")])
        .with_fragment("#résultats#team A")
        .with_header("x-redirect-mode", "initial")
        .with_headers([("x-redirect-mode", "typed"), ("x-redirect-check", "active")])
        .with("notice", "Saved")
}

async fn jump_direct() -> Redirect {
    redirect!(archive, [("year", 2026), ("month", 10)]).permanent()
}

async fn invalid_jump() -> Redirect {
    redirect!(missing)
}

async fn invalid_header_jump() -> Redirect {
    redirect!(archive, 2026).with_header("invalid name", "unused")
}

fn notice(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let value = request.session()?.get("notice").cloned();
        Response::json(StatusCode::OK, json!({ "notice": value }))
    })
}

fn web_routes(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/jump", jump)?;
    router.get("/invalid-header-jump", invalid_header_jump)?;
    router.get("/notice", notice)?;
    Ok(())
}

fn register(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/", home)?;
    router.get("/files/{*path}", files)?;
    router.get("/{{tag}}/item-{id}", escaped_path)?;
    router
        .get("/archive/{year?}/{month?}", archive)?
        .name("archive");
    router.post("/archive/{year?}/{month?}", archive)?;
    router.domain("{tenant}.example.test").group(|router| {
        router.get("/reports/{id}", report)?;
        Ok(())
    })?;
    router.get("/articles/{post:slug}", article)?;
    router
        .get("/secure/{id}", secured)?
        .middleware_name("signed");
    router
        .get("/limited/{expires?}", optional_expiry)?
        .middleware_name("signed");
    router.get("/jump-direct", jump_direct)?;
    router.get("/invalid-jump", invalid_jump)?;
    router.get("/a", ambiguous)?;
    router.get("/b", ambiguous)?;
    router.get("/links", links)?;
    Ok(())
}

async fn links() -> Result<Value, HttpError> {
    use openrust::time::ToSpan;
    let model = Article;
    let wrapped = Some(url::model(&model));
    assert_eq!(
        RouteParam::__to_route_field(&&wrapped, Some("slug")).unwrap(),
        "the article"
    );
    assert_eq!(wrapped.__to_route_field(None).unwrap(), "42");
    assert_eq!(None::<Tab>.__to_route_field(Some("slug")).unwrap(), "");
    let parameters = &[("post", url::model(&model))][..];
    let projected = Projection(true);
    assert!(matches!(
        route!(report, id = UnexpectedConversion),
        Err(UrlError::MissingParameter)
    ));
    assert!(matches!(
        url::signed_route(article, [("extra", UnexpectedConversion)]),
        Err(UrlError::MissingParameter)
    ));
    assert!(matches!(
        route!(archive, month = 10, extra = UnexpectedConversion),
        Err(UrlError::InvalidParameter)
    ));
    assert!(matches!(
        url::signed_route(
            article,
            [("post", Projection(false)), ("signature", Projection(true))]
        ),
        Err(UrlError::ReservedSignatureParameter)
    ));
    assert!(matches!(
        url::temporary_signed_route(missing, Duration::from_secs(10), [("expires", 1)]),
        Err(UrlError::ReservedSignatureParameter)
    ));
    assert!(matches!(
        route!(article, Projection(false)),
        Err(UrlError::ModelRouteField(_))
    ));
    assert!(url::signed_route(article, &projected)?.contains("/articles/resolved%20slug?"));
    Ok(json!({
        "plain": route!(archive)?,
        "escaped": route!(escaped_path, tag = "news", id = 7)?,
        "directory": route!(files, "docs//user guide/")?,
        "signed_directory": url::signed_route(files, "docs//user guide/")?,
        "tuple": openrust::url::route!(archive, (2026_u16, 10_u8))?,
        "optional": route!(archive, 2026, &None::<u8>)?,
        "domain": route!(report, tenant = TenantLabel, id = 7, "utm-source" = &&Tab)?,
        "model": route!(article, parameters)?,
        "projection": route!(article, post = Some(&projected), source = &projected)?,
        "query_pairs": url::route(secured, [
            ("id", Some("7")), ("tag", Some("a b+c")), ("tag", None),
        ])?,
        "signed": url::signed_route(secured, [("id", "7"), ("z", "2"), ("a", "1"), ("q", "a b+c")])?,
        "temporary": url::temporary_signed_route(secured, Duration::from_secs(60), 9)?,
        "limited": url::temporary_signed_route(optional_expiry, 1.minutes(), ())?,
        "explicit_expiry": url::temporary_signed_route_to(
            HandlerId::of(secured),
            SystemTime::from("2030-01-01T00:01:00Z".parse::<jiff::Timestamp>().unwrap()),
            9,
        )?,
        "reserved": matches!(url::signed_route(secured, [("id", 1), ("expires", 2)]), Err(UrlError::ReservedSignatureParameter)),
        "legacy": Url::route("archive", &[RouteParameter::named("month", 10)], true)?,
        "unknown": matches!(route!(missing), Err(UrlError::MissingHandler)),
        "ambiguous": matches!(route!(ambiguous), Err(UrlError::AmbiguousHandler)),
        "gap": matches!(route!(archive, None::<u16>, 10), Err(UrlError::InvalidParameter)),
        "extra": matches!(route!(archive, 2026, 10, 9), Err(UrlError::InvalidParameter)),
        "bad_domain": matches!(route!(report, "x.y", 7), Err(UrlError::InvalidParameter)),
        "no_tenant": matches!(route!(report, id = 7), Err(UrlError::MissingParameter)),
        "paths": [
            url::to("/"),
            url::to("/about/"),
            url::to("/docs/?q=a%2Fb"),
            url::to("https://assets.example.test/main"),
            url::to("//assets.example.test/main"),
            url::to("mailto:help@example.test"),
            url::to("#top")
        ]
    }))
}

fn register_console(artisan: &mut Console) -> Result<(), ConsoleError> {
    artisan.command("url:handler-probe", |output| {
        let parameters = vec![("year", 2026), ("month", 10)];
        output.comment(&route!(archive, &parameters,).unwrap());
        output.comment(&url::to("/about/?locale=en"));
    })?;
    Ok(())
}

fn build(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .with_config(|_, _| {
            Ok([
                ("app".into(), json!({"env": "testing", "locale": "en", "url": "http://localhost:9200", "key": "a".repeat(32)})),
                ("session".into(), json!({"driver":"array", "cookie":"typed_redirect_session", "lottery":[0,100]})),
            ].into())
        })
        .with_artisan_commands(register_console)
        .with_routing(Routing::default().routes(register).web(web_routes))
}

async fn send(address: std::net::SocketAddr, host: &str, path: &str) -> String {
    exchange(address, host, path, 200).await
}

async fn exchange(address: std::net::SocketAddr, host: &str, path: &str, status: u16) -> String {
    exchange_raw(address, host, path, "", status)
        .await
        .split_once("\r\n\r\n")
        .unwrap()
        .1
        .to_owned()
}

async fn exchange_raw(
    address: std::net::SocketAddr,
    host: &str,
    path: &str,
    headers: &str,
    status: u16,
) -> String {
    let mut socket = TcpStream::connect(address).await.unwrap();
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n{headers}Connection: close\r\n\r\n");
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).await.unwrap();
    assert!(
        response.starts_with(&format!("HTTP/1.1 {status} ")),
        "{path}: {response}"
    );
    response
}

#[tokio::test]
async fn typed_links_round_trip_in_http_and_use_app_origin_in_artisan() {
    let directory = tempfile::tempdir().unwrap();
    let app = build(Application::configure(directory.path().to_owned()))
        .create()
        .unwrap();
    let mut app = app;
    app.boot().await.unwrap();
    let routes: &RouteTable = app.routes();
    let origin = "https://other.example.test:443";
    let report_link: Destination = routes
        .destination(
            HandlerId::of(report),
            [("tenant", "AcME"), ("id", "7"), ("tab", "New Entries")].into_params(),
            origin,
        )
        .unwrap();
    assert_eq!(report_link.origin, "https://acme.example.test:443");
    assert_eq!(report_link.path, "/reports/7?tab=New+Entries");
    let home_link = routes
        .destination(HandlerId::of(home), [("q", "a b")].into_params(), origin)
        .unwrap();
    assert_eq!(home_link.path, "/?q=a+b");
    assert_eq!(home_link.url(), "https://other.example.test:443?q=a+b");
    assert_eq!(
        routes
            .destination(HandlerId::of(archive), 2026.into_params(), origin)
            .unwrap()
            .url(),
        "https://other.example.test:443/archive/2026"
    );
    for (handler, params, error) in [
        (
            HandlerId::of(missing),
            ().into_params(),
            UrlError::MissingHandler,
        ),
        (
            HandlerId::of(ambiguous),
            ().into_params(),
            UrlError::AmbiguousHandler,
        ),
        (
            HandlerId::of(report),
            ().into_params(),
            UrlError::MissingParameter,
        ),
        (
            HandlerId::of(report),
            ("", 7).into_params(),
            UrlError::InvalidParameter,
        ),
        (
            HandlerId::of(report),
            ("x.y", 7).into_params(),
            UrlError::InvalidParameter,
        ),
        (
            HandlerId::of(archive),
            (None::<u16>, 10).into_params(),
            UrlError::InvalidParameter,
        ),
        (
            HandlerId::of(archive),
            (2026, 10, 9).into_params(),
            UrlError::InvalidParameter,
        ),
    ] {
        assert_eq!(
            std::mem::discriminant(&routes.destination(handler, params, origin).unwrap_err()),
            std::mem::discriminant(&error)
        );
    }
    let clock = app.make::<DateFactory>().await.unwrap();
    let time = "2030-01-01T00:00:00Z".parse::<jiff::Timestamp>().unwrap();
    clock.set_test_now(Some(Date::from_utc(time, jiff::tz::TimeZone::UTC)));
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    let actual = send(address, "example.test:8300", "/links").await;
    let actual: Value = serde_json::from_str(&actual).unwrap();
    assert_eq!(
        actual["paths"],
        json!([
            "http://example.test:8300",
            "http://example.test:8300/about",
            "http://example.test:8300/docs?q=a%2Fb",
            "https://assets.example.test/main",
            "//assets.example.test/main",
            "mailto:help@example.test",
            "#top"
        ])
    );
    for (key, expected) in [
        ("plain", "http://example.test:8300/archive"),
        ("tuple", "http://example.test:8300/archive/2026/10"),
        ("optional", "http://example.test:8300/archive/2026"),
        (
            "domain",
            "http://acme.example.test:8300/reports/7?utm-source=reports",
        ),
        ("model", "http://example.test:8300/articles/the%20article"),
        (
            "projection",
            "http://example.test:8300/articles/resolved%20slug?source=42",
        ),
        (
            "directory",
            "http://example.test:8300/files/docs//user%20guide/",
        ),
        (
            "query_pairs",
            "http://example.test:8300/secure/7?tag=a+b%2Bc&tag=",
        ),
        ("legacy", "http://example.test:8300/archive/10"),
    ] {
        assert_eq!(actual[key], expected, "{key}");
    }
    for key in [
        "unknown",
        "ambiguous",
        "gap",
        "extra",
        "bad_domain",
        "no_tenant",
    ] {
        assert_eq!(actual[key], true, "{key}");
    }
    assert_eq!(
        send(
            address,
            report_link.origin.strip_prefix("https://").unwrap(),
            &report_link.path,
        )
        .await,
        "report"
    );
    assert_eq!(
        send(address, "example.test:8300", "/articles/the%20article").await,
        "article"
    );
    assert_eq!(actual["reserved"], true);
    assert!(
        actual["signed_directory"]
            .as_str()
            .unwrap()
            .starts_with("http://example.test:8300/files/docs//user%20guide/?signature=")
    );
    assert_eq!(actual["explicit_expiry"], actual["temporary"]);
    let escaped = actual["escaped"]
        .as_str()
        .unwrap()
        .strip_prefix("http://example.test:8300")
        .unwrap();
    assert_eq!(escaped, "/%7Btag%7D/item-7?tag=news");
    assert_eq!(send(address, "example.test:8300", escaped).await, "escaped");
    exchange(address, "example.test:8300", "/news/item-7", 404).await;
    let signed = actual["signed"]
        .as_str()
        .unwrap()
        .strip_prefix("http://example.test:8300")
        .unwrap();
    let temporary = actual["temporary"]
        .as_str()
        .unwrap()
        .strip_prefix("http://example.test:8300")
        .unwrap();
    assert!(signed.starts_with("/secure/7?z=2&a=1&q=a+b%2Bc&signature="));
    let limited = actual["limited"]
        .as_str()
        .unwrap()
        .strip_prefix("http://example.test:8300")
        .unwrap();
    assert!(limited.starts_with(&format!(
        "/limited?expires={}&signature=",
        time.as_second() + 60
    )));
    assert_eq!(send(address, "example.test:8300", limited).await, "limited");
    exchange(
        address,
        "example.test:8300",
        &format!("{limited}&expires=0"),
        403,
    )
    .await;
    assert!(temporary.starts_with(&format!(
        "/secure/9?expires={}&signature=",
        time.as_second() + 60
    )));
    assert_eq!(send(address, "example.test:8300", signed).await, "secured");
    assert_eq!(
        send(address, "example.test:8300", temporary).await,
        "secured"
    );
    exchange(
        address,
        "example.test:8300",
        &signed.replace("z=2", "z=8"),
        403,
    )
    .await;
    exchange(address, "elsewhere.test:8300", signed, 403).await;
    clock.set_test_now(Some(Date::from_utc(
        time + jiff::SignedDuration::from_secs(61),
        jiff::tz::TimeZone::UTC,
    )));
    exchange(address, "example.test:8300", temporary, 403).await;
    exchange(address, "example.test:8300", limited, 403).await;
    assert_eq!(send(address, "example.test:8300", signed).await, "secured");
    let first = exchange_raw(address, "example.test:8300", "/jump", "", 303).await;
    assert!(first.contains(
        "\r\nlocation: http://example.test:8300/archive/2026?tab=new+entries#r%C3%A9sultats#team%20A\r\n"
    ));
    assert!(first.contains("\r\nx-redirect-mode: typed\r\n"));
    assert!(first.contains("\r\nx-redirect-check: active\r\n"));
    assert!(first.contains(
        "href=\"http://example.test:8300/archive/2026?tab=new+entries#r%C3%A9sultats#team%20A\""
    ));
    exchange(address, "example.test:8300", "/invalid-header-jump", 500).await;
    let cookie = first
        .lines()
        .find_map(|line| {
            let cookie = line.strip_prefix("set-cookie: ")?;
            cookie
                .starts_with("typed_redirect_session=")
                .then(|| cookie.split(';').next().unwrap())
        })
        .unwrap();
    let headers = format!("Cookie: {cookie}\r\n");
    let second = exchange_raw(address, "example.test:8300", "/notice", &headers, 200).await;
    assert!(second.ends_with(r#"{"notice":"Saved"}"#));
    let third = exchange_raw(address, "example.test:8300", "/notice", &headers, 200).await;
    assert!(third.ends_with(r#"{"notice":null}"#));
    let direct = exchange_raw(address, "example.test:8300", "/jump-direct", "", 301).await;
    assert!(direct.contains("\r\nlocation: http://example.test:8300/archive/2026/10\r\n"));
    exchange(address, "example.test:8300", "/invalid-jump", 500).await;
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());

    let mut app = TestApp::create(build).unwrap();
    let output = app.artisan(["url:handler-probe"]).await;
    output.assert_successful();
    assert!(
        output
            .stdout
            .contains("http://localhost:9200/archive/2026/10")
    );
    assert!(
        output
            .stdout
            .contains("http://localhost:9200/about?locale=en")
    );
}

#[test]
fn native_segments_encode_delimiters_and_dot_segments() {
    assert_eq!(url::encode_segment("a/b 猫?"), "a%2Fb%20%E7%8C%AB%3F");
    assert_eq!(url::encode_segment("~._-"), "~._-");
    assert_eq!(url::encode_segment("."), "%2E");
    assert_eq!(url::encode_segment(".."), "%2E%2E");
}

#[test]
#[should_panic(expected = "url::to() 只能在应用作用域中调用")]
fn native_url_helpers_require_an_application_scope() {
    let _ = url::to("/");
}
