use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::{http::Kernel as _, session::Session},
    foundation::{Application, BootstrapError, configuration::Routing, http::Kernel},
    http::{
        HttpError, HttpFuture, Method, Request, Response, StatusCode, middleware::TokenMismatch,
    },
    log::context::Context,
    routing::{Router, RoutingError},
    support::facades::Route,
    view::view,
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::timeout,
};

fn web() -> Result<(), RoutingError> {
    Route::get("/token", token)?;
    Route::get("/errors", || {
        Context::add("blade.notice", json!("<context>")).unwrap();
        Context::add_hidden("blade.hidden", json!("hidden probe")).unwrap();
        view("errors-probe", ())
            .with("value", "outer")
            .with("message", "outer-message")
    })?;
    Route::get("/flash", flash)?;
    Route::get("/forbidden", || {
        Err::<Response, _>(HttpError::AuthorizationDenied("Access denied.".into()))
    })?;
    Route::get("/notice", |request: Request| async move {
        Response::json(StatusCode::OK, json!(request.session()?.get("status")))
    })?;
    Route::get("/typed-token-mismatch", || -> openrust::Result<Response> {
        Err(TokenMismatch.into())
    })?;
    Route::r#match(&[Method::POST, Method::OPTIONS], "/update/{id}", update)?;
    Route::r#match(
        &[Method::PUT, Method::PATCH, Method::DELETE],
        "/update/{id}",
        spoofed_update,
    )?;
    Route::post("/hooks/inbound", update)?;
    Route::post("/café/menu", update)?;
    Ok(())
}

fn binding(_: &Application) -> Result<Router, RoutingError> {
    let mut router = Router::new();
    router.bind("id", |binding| {
        Box::pin(
            async move { Ok((binding.value() != "missing").then(|| binding.value().to_owned())) },
        )
    });
    Ok(router)
}

fn api() -> Result<(), RoutingError> {
    Route::post("/probe", api_probe)?;
    Ok(())
}

fn api_probe(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::empty(StatusCode::NO_CONTENT)) })
}

fn token(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(
        async move { Response::json(StatusCode::OK, json!({"token":request.session()?.token()})) },
    )
}

fn flash(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        request.session_mut()?.flash(
            "errors",
            json!({"default":{"name":["Required"]},"profile":{"name":["<different>", "second"]}}),
        )?;
        request
            .session_mut()?
            .flash("blade", json!({"notice":"<session>"}))?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}

fn update(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let value = request.input(Some("value")).await?;
        Response::json(StatusCode::OK, json!({"value":value}))
    })
}

fn spoofed_update(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let value = request.input(Some("value")).await?;
        Response::json(
            StatusCode::OK,
            json!({
                "method": request.method().as_str(),
                "transport": request.get_real_method().as_str(),
                "value": value,
            }),
        )
    })
}

fn app(root: PathBuf, origin_only: bool, same_site: bool) -> Application {
    fn config(environment: &str) -> std::collections::BTreeMap<String, Value> {
        [
            (
                "app".into(),
                json!({"key":"a".repeat(32),"env":environment,"locale":"en"}),
            ),
            (
                "session".into(),
                json!({"driver":"array","cookie":"csrf_session","lottery":[0,100]}),
            ),
        ]
        .into()
    }

    Application::configure(root)
        .with_config(if origin_only {
            |_, _| Ok(config("production"))
        } else {
            |_, _| Ok(config("staging-view"))
        })
        .with_middleware(move |middleware| {
            middleware.prevent_request_forgery(["hooks/*", "café/*"], origin_only, same_site);
        })
        .with_exceptions(|exceptions| {
            exceptions.render_async::<TokenMismatch>(|_, request| {
                Box::pin(async move {
                    if !request.headers().contains_key("x-inertia") {
                        return Ok(None);
                    }
                    let redirect = openrust::support::facades::Redirect::back(
                        request,
                        Some("/token"),
                        openrust::routing::RedirectOptions {
                            status: StatusCode::SEE_OTHER,
                            ..Default::default()
                        },
                    )?
                    .with(request, "status", json!("Please try again."))?;
                    Ok(Some(redirect.into()))
                })
            });
        })
        .with_routing(Routing::new(binding).web(web).api(api))
        .create()
        .unwrap()
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

async fn start(
    root: PathBuf,
    origin_only: bool,
    same_site: bool,
) -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let mut kernel = Kernel::new(app(root, origin_only, same_site));
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = transport.with_state(Arc::new(kernel)).into_make_service();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    (address, server)
}

async fn send(address: SocketAddr, method: &str, path: &str, headers: &str, body: &str) -> String {
    timeout(Duration::from_secs(5), async {
        let mut socket = TcpStream::connect(address).await.unwrap();
        let wire = format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}", body.len());
        socket.write_all(wire.as_bytes()).await.unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).await.unwrap();
        response
    }).await.unwrap()
}

fn status(response: &str, expected: u16) {
    assert!(
        response.starts_with(&format!("HTTP/1.1 {expected} ")),
        "{response}"
    );
}

fn cookie<'a>(response: &'a str, name: &str) -> &'a str {
    let prefix = format!("set-cookie: {name}=");
    response
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap()
}

#[tokio::test]
async fn inertia_renderer_redirects_only_token_mismatches_and_flashes_once() {
    let root = tempfile::tempdir().unwrap();
    let (address, server) = start(root.path().to_owned(), false, false).await;
    let headers = format!("X-Inertia: true\r\nReferer: http://{address}/notice\r\n");
    let expired = send(address, "PATCH", "/update/42", &headers, "").await;
    status(&expired, 303);
    assert!(
        expired.contains(&format!("location: http://{address}/notice\r\n")),
        "{expired}"
    );
    assert!(
        expired.contains("x-csrf-error: token-mismatch"),
        "{expired}"
    );
    let session = cookie(&expired, "csrf_session").split(';').next().unwrap();
    let session = format!("Cookie: csrf_session={session}\r\n");
    let notice = send(address, "GET", "/notice", &session, "").await;
    status(&notice, 200);
    assert!(notice.ends_with(r#""Please try again.""#), "{notice}");
    let next = send(address, "GET", "/notice", &session, "").await;
    assert!(next.ends_with("null"), "{next}");

    let forbidden = send(address, "GET", "/forbidden", &headers, "").await;
    status(&forbidden, 403);
    assert!(!forbidden.contains("x-csrf-error"), "{forbidden}");
    assert!(!forbidden.contains("location:"), "{forbidden}");
    let typed = send(address, "GET", "/typed-token-mismatch", "", "").await;
    status(&typed, 403);
    assert!(typed.contains("x-csrf-error: token-mismatch"), "{typed}");
    server.abort();
}

#[tokio::test]
async fn default_web_group_protects_writes_before_binding_and_preserves_request_input() {
    let (address, server) = start(std::env::temp_dir(), false, false).await;
    let initial = send(address, "GET", "/token", "", "").await;
    status(&initial, 200);
    let cookies = format!(
        "Cookie: csrf_session={}\r\n",
        cookie(&initial, "csrf_session").split(';').next().unwrap()
    );
    let xsrf = cookie(&initial, "XSRF-TOKEN");
    assert!(!xsrf.contains("httponly"));
    let token: Value = serde_json::from_str(initial.split_once("\r\n\r\n").unwrap().1).unwrap();
    let token = token["token"].as_str().unwrap();
    assert!(!xsrf.starts_with(token));
    let cipher = percent_encoding::percent_decode_str(xsrf.split(';').next().unwrap())
        .decode_utf8()
        .unwrap();

    for (request_headers, body, expected) in [
        (String::new(), "", 403),
        ("Sec-Fetch-Site: same-site\r\n".into(), "", 403),
        ("Sec-Fetch-Site: cross-site\r\n".into(), "", 403),
        ("Sec-Fetch-Site: same-origin\r\n".into(), "", 200),
        (
            "Sec-Fetch-Site: same-origin\r\nSec-Fetch-Site: cross-site\r\n".into(),
            "",
            403,
        ),
        (format!("X-CSRF-TOKEN: {token}\r\n"), "", 200),
        (format!("X-XSRF-TOKEN: {cipher}\r\n"), "", 200),
        ("X-XSRF-TOKEN: corrupt\r\n".into(), "", 403),
        (
            format!("X-CSRF-TOKEN: {token}\r\nContent-Type: application/x-www-form-urlencoded\r\n"),
            "_token=wrong",
            403,
        ),
    ] {
        let response = send(
            address,
            "POST",
            "/update/42",
            &(cookies.clone() + &request_headers),
            body,
        )
        .await;
        status(&response, expected);
        assert_eq!(
            response
                .lines()
                .any(|line| line == "x-csrf-error: token-mismatch"),
            expected == 403
        );
        if expected == 403 {
            assert!(response.ends_with(r#"{"message":"CSRF token mismatch."}"#));
        }
    }
    let form = format!("_token={token}&value=retained");
    let headers = cookies.clone() + "Content-Type: application/x-www-form-urlencoded\r\n";
    let response = send(address, "POST", "/update/42", &headers, &form).await;
    status(&response, 200);
    assert!(response.ends_with(r#"{"value":"retained"}"#));

    status(
        &send(address, "POST", "/update/missing", &cookies, "").await,
        403,
    );
    status(
        &send(
            address,
            "POST",
            "/update/missing",
            &format!("{cookies}X-CSRF-TOKEN: {token}\r\n"),
            "",
        )
        .await,
        404,
    );
    status(
        &send(address, "OPTIONS", "/update/42", &cookies, "").await,
        200,
    );
    status(&send(address, "POST", "/hooks/inbound", "", "").await, 200);
    status(&send(address, "POST", "/caf%C3%A9/menu", "", "").await, 200);
    let api = send(address, "POST", "/api/probe", "", "").await;
    status(&api, 204);
    assert!(!api.contains("set-cookie:"));
    server.abort();
}

#[tokio::test]
async fn origin_only_and_session_errors_are_application_and_request_scoped() {
    let root = std::env::temp_dir().join(format!("openrust-csrf-{:016x}", fastrand::u64(..)));
    std::fs::create_dir_all(root.join("resources/views")).unwrap();
    std::fs::write(
        root.join("resources/views/errors-probe.blade.html"),
        concat!(
            r#"<form method="post" action="/update/42">@csrf"#,
            "\n@production<span>production</span>@endproduction",
            "\n@env(['staging-*', 'local'])<span>staging</span>@endenv",
            "\n@session('blade.notice')<b>{{ $value }}</b>",
            "@context('blade.notice')<i>{{ $value }}</i>@endcontext",
            "<u>{{ $value }}</u>@endsession",
            "\n@context('blade.hidden'){{ $value }}@endcontext",
            "<s>{{ $value }}</s>@method('PUT')@error('name')",
            "<span>{{ $message }}</span>@enderror",
            "\n@error('name', 'profile')<em>{{ $message }}</em>@enderror",
            "\n@error('name', 'missing')wrong\n@enderror{{ $message }}</form>",
        ),
    )
    .unwrap();
    let (origin, origin_server) = start(root.clone(), true, true).await;
    let (other, other_server) = start(root.clone(), false, false).await;
    let flash = send(origin, "GET", "/flash", "", "").await;
    status(&flash, 204);
    assert!(!flash.contains("XSRF-TOKEN"));
    let cookie_headers = format!(
        "Cookie: csrf_session={}\r\n",
        cookie(&flash, "csrf_session").split(';').next().unwrap()
    );
    let (errors, isolated) = tokio::join!(
        send(origin, "GET", "/errors", &cookie_headers, ""),
        send(other, "GET", "/errors", &cookie_headers, ""),
    );
    status(&errors, 200);
    status(&isolated, 200);
    assert!(errors.contains("Required"), "{errors}");
    assert!(errors.ends_with(
        r#"<input type="hidden" name="_method" value="PUT"><span>Required</span><em>&lt;different&gt;</em>outer-message</form>"#
    ));
    assert!(!isolated.contains("Required"), "{isolated}");
    assert!(errors.contains("<span>production</span><b>&lt;session&gt;</b><i>&lt;context&gt;</i><u>&lt;session&gt;</u><s>outer</s>"));
    assert!(isolated.contains("<span>staging</span><s>outer</s>"));
    assert!(!errors.contains("hidden probe"));
    let token = |response: &str| {
        response
            .split_once(r#"name="_token" value=""#)
            .unwrap()
            .1
            .split_once('"')
            .unwrap()
            .0
            .to_owned()
    };
    assert_ne!(token(&errors), token(&isolated));
    let (_, method) = isolated.split_once(r#"name="_method" value=""#).unwrap();
    let method = method.split_once('"').unwrap().0;
    let session_token = token(&isolated);
    let isolated_cookie = cookie(&isolated, "csrf_session").split(';').next().unwrap();
    let form_headers = format!(
        "Cookie: csrf_session={isolated_cookie}\r\nContent-Type: application/x-www-form-urlencoded\r\n"
    );
    let submitted = send(
        other,
        "POST",
        "/update/42?_method=delete",
        &form_headers,
        &format!("_method={method}&_token={session_token}&value=blade"),
    )
    .await;
    status(&submitted, 200);
    assert!(submitted.ends_with(r#"{"method":"PUT","transport":"POST","value":"blade"}"#));
    for (wire, path, headers, body, expected, suffix) in [
        (
            "POST",
            "/update/42",
            form_headers.clone(),
            "_method=put".into(),
            403,
            r#"{"message":"CSRF token mismatch."}"#,
        ),
        (
            "POST",
            "/update/42",
            form_headers.clone(),
            "_method=options".into(),
            403,
            r#"{"message":"CSRF token mismatch."}"#,
        ),
        (
            "POST",
            "/update/42",
            form_headers.clone(),
            "_method=put%20".into(),
            403,
            "",
        ),
        (
            "POST",
            "/update/42",
            form_headers.clone(),
            "_method[]=put".into(),
            403,
            "",
        ),
        (
            "POST",
            "/update/42",
            form_headers.clone(),
            format!("_method=get&_token={session_token}&value=retained"),
            200,
            r#"{"value":"retained"}"#,
        ),
        (
            "POST",
            "/update/42?_method=delete",
            form_headers.clone(),
            format!("_token={session_token}&value=query"),
            200,
            r#"{"method":"DELETE","transport":"POST","value":"query"}"#,
        ),
        (
            "POST",
            "/update/42",
            format!("{form_headers}X-HTTP-Method-Override: patch\r\n"),
            format!("_method=put&_token={session_token}&value=header"),
            200,
            r#"{"method":"PATCH","transport":"POST","value":"header"}"#,
        ),
        (
            "PUT",
            "/update/42?_method=delete",
            form_headers.clone(),
            format!("_method=patch&_token={session_token}"),
            200,
            r#"{"method":"PUT","transport":"PUT","value":null}"#,
        ),
        (
            "POST",
            "/update/42",
            format!(
                "Cookie: csrf_session={isolated_cookie}\r\nContent-Type: multipart/form-data; boundary=probe\r\n"
            ),
            format!(
                concat!(
                    "--probe\r\nContent-Disposition: form-data; name=\"_method\"\r\n\r\npatch\r\n",
                    "--probe\r\nContent-Disposition: form-data; name=\"_token\"\r\n\r\n{}\r\n",
                    "--probe\r\nContent-Disposition: form-data; name=\"value\"\r\n\r\nmultipart\r\n--probe--\r\n",
                ),
                session_token
            ),
            200,
            r#"{"method":"PATCH","transport":"POST","value":"multipart"}"#,
        ),
    ] {
        let response = send(other, wire, path, &headers, &body).await;
        status(&response, expected);
        assert!(response.ends_with(suffix), "{response}");
    }
    let aged = send(origin, "GET", "/errors", &cookie_headers, "").await;
    assert!(!aged.contains("Required"));
    let denied = send(origin, "POST", "/update/42", "", "").await;
    status(&denied, 403);
    assert!(denied.ends_with(r#"{"message":"Origin mismatch."}"#));
    assert!(!denied.contains("x-csrf-error"));
    status(
        &send(
            origin,
            "POST",
            "/update/42",
            "Sec-Fetch-Site: same-site\r\n",
            "",
        )
        .await,
        200,
    );
    status(
        &send(
            other,
            "POST",
            "/update/42",
            "Sec-Fetch-Site: same-site\r\n",
            "",
        )
        .await,
        403,
    );
    origin_server.abort();
    other_server.abort();
    std::fs::remove_dir_all(root).unwrap();
}

#[tokio::test]
async fn default_web_rejects_excluded_session_cookies_before_serving() {
    let app = Application::configure(std::env::temp_dir())
        .with_config(|_, _| {
            Ok([(
                "session".into(),
                json!({"driver":"array","cookie":"csrf_session"}),
            )]
            .into())
        })
        .with_middleware(|middleware| {
            middleware.encrypt_cookies(["csrf_session"]);
        })
        .create()
        .unwrap();
    let error = Kernel::new(app).bootstrap().await.unwrap_err();
    assert!(matches!(error, BootstrapError::ConfigurationFailed { .. }));
}
