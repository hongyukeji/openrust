use std::{ffi::OsString, path::Path, sync::Arc};

use ::http::HeaderValue;
use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::http::{Kernel as _, Middleware},
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{Body, BorrowedNext, HeaderMap, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RouteGroup, Router, RoutingError, ViewRouteOptions},
    support::{
        ProviderResult, ServiceProvider,
        facades::{Route, View},
    },
    view::ViewData,
};

fn report(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    let name = [
        "known",
        "root",
        "ordinary",
        "scoped-fallback",
        "root-fallback",
        "terminal",
    ]
    .into_iter()
    .find(|name| request.route_is(&[*name]))
    .unwrap();
    let params = ["tenant", "fallbackPlaceholder", "value"]
        .into_iter()
        .filter_map(|key| {
            request
                .route(key)
                .map(|value| (key.to_owned(), serde_json::json!(value)))
        })
        .collect::<serde_json::Map<_, _>>();
    let value = serde_json::json!({"route":name,"parameters":params});
    let mut response = Response::json(StatusCode::OK, value.clone()).unwrap();
    response.parts_mut().headers.insert(
        "x-match",
        HeaderValue::from_str(&value.to_string()).unwrap(),
    );
    Box::pin(async move { Ok(response) })
}

struct Stamp;
impl Middleware for Stamp {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            Ok(next.run(request).await.header(
                "x-group".parse().unwrap(),
                HeaderValue::from_static("scoped"),
            ))
        })
    }
}

struct InspectTarget(&'static str);

impl Middleware for InspectTarget {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            assert_eq!(request.current_route().unwrap().handler(), self.0);
            let stack = request.route_metadata().unwrap().middleware.join(",");
            Ok(next.run(request).await.header(
                "x-route-middleware".parse().unwrap(),
                HeaderValue::from_str(&stack).unwrap(),
            ))
        })
    }
}

fn router_routes(_: &Application) -> Result<Router, RoutingError> {
    let mut router = Router::new();
    router.group_with(
        RouteGroup::new()
            .prefix("scope")
            .domain("{tenant}.example.test")
            .middleware(Arc::new(Stamp)),
        |router| {
            assert!(router.fallback(report).name("scoped-fallback").is_fallback);
            router.get("/known", report).name("known");
            router
                .view(
                    "/hello/{name?}",
                    "welcome",
                    ViewRouteOptions {
                        data: data(),
                        ..Default::default()
                    },
                )?
                .defaults("name", "Grace");
            Ok(())
        },
    )?;
    router
        .view("/router-view", "plain", Default::default())?
        .middleware(InspectTarget("view plain"));
    router
        .redirect("/go-to-view", "/router-view")
        .middleware(InspectTarget("redirect 302 Found → /router-view"));
    router.view(
        "/custom",
        "welcome",
        ViewRouteOptions {
            data: data(),
            status: StatusCode::CREATED,
            headers: HeaderMap::from_iter([(
                "x-probe".parse().unwrap(),
                HeaderValue::from_static("yes"),
            )]),
        },
    )?;
    router.get("/terminal", report).name("terminal").fallback();
    router
        .get("/{value}", report)
        .name("ordinary")
        .r#where("value", "terminal")?;
    Ok(router)
}

fn data() -> ViewData {
    ViewData::from_iter([
        ("name".into(), "Taylor".into()),
        ("role".into(), "reader".into()),
    ])
}

fn facade_routes() -> Result<(), RoutingError> {
    Route::fallback(report)?;
    Route::fallback_with(report, |route| {
        route.name("root-fallback");
        Ok(())
    })?;
    Route::get_with("/root", report, |route| {
        route.name("root");
        Ok(())
    })?;
    Route::view_with("/welcome", "plain", Default::default(), |route| {
        route.middleware(InspectTarget("view plain"));
        Ok(())
    })?;
    Route::view_with(
        "/welcome/{name}",
        "welcome",
        ViewRouteOptions {
            data: data(),
            ..Default::default()
        },
        |route| {
            route.name("welcome");
            Ok(())
        },
    )?;
    Route::view("/missing-template", "does-not-exist", Default::default())?;
    Route::view("/generated", "Admin.users.index", Default::default())?;
    Route::view("/failure", "failure", Default::default())?;
    Route::group(RouteGroup::new().prefix("facade"), |router| {
        assert!(matches!(
            Route::fallback(report),
            Err(RoutingError::RegistrationBorrowed)
        ));
        assert!(matches!(
            Route::view("/borrowed", "plain", Default::default()),
            Err(RoutingError::RegistrationBorrowed)
        ));
        router.fallback(report).name("root-fallback");
        Ok(())
    })?;
    Ok(())
}

fn not_found(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        Ok(Response::new((
            StatusCode::NOT_FOUND,
            Body::from("custom missing"),
        )))
    })
}
fn api_routes() -> Result<(), RoutingError> {
    Route::fallback(not_found)?;
    Ok(())
}

struct Views;
impl ServiceProvider for Views {
    fn boot<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async {
            View::creator("welcome", |view| {
                // 创建器必须见到路径覆盖后的数据，不能在创建之后才用with补值。
                assert!(view.data().contains_key("name"));
                view.data_mut().insert("created".into(), true.into());
                Ok(())
            })?;
            View::composer("welcome", |view| {
                assert!(view.data().contains_key("created"));
                view.data_mut().insert("composed".into(), true.into());
                Ok(())
            })?;
            View::composer("failure", |_| {
                Err(openrust::view::ViewError::RenderFailed(
                    std::io::Error::other("视图组合器失败").into(),
                ))
            })?;
            Ok(())
        })
    }
}

fn application(root: &Path) -> Application {
    Application::configure_at(root.to_owned())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                serde_json::json!({"env":"testing","locale":"en"}),
            )]
            .into())
        })
        .with_providers(vec![Box::new(Views)])
        .with_route_files(
            Routing::new(router_routes)
                .web(facade_routes)
                .api(api_routes),
        )
        .create()
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    incoming: axum::extract::Request,
) -> axum::response::Response {
    let (parts, body) = incoming.into_parts();
    let (parts, body) = kernel
        .handle(&mut Request::from_parts(parts, body))
        .await
        .into_parts();
    axum::response::Response::from_parts(parts, body)
}

#[tokio::test]
async fn public_shortcuts_preserve_matching_rendering_and_route_cache() {
    let golden: serde_json::Value =
        serde_json::from_str(include_str!("reference/routing-shortcuts.json")).unwrap();
    let root = tempfile::tempdir().unwrap();
    let views = root.path().join("resources/views");
    std::fs::create_dir_all(&views).unwrap();
    std::fs::write(views.join("plain.blade.html"), "Welcome").unwrap();
    std::fs::write(
        views.join("welcome.blade.html"),
        "{{ $name }}|{{ $role }}|{{ $created }}|{{ $composed }}",
    )
    .unwrap();
    std::fs::write(views.join("failure.blade.html"), "unreachable").unwrap();
    let generate = async |name: &str, force: bool| {
        let mut args = vec![OsString::from("make:view"), OsString::from(name)];
        if force {
            args.push(OsString::from("--force"));
        }
        application(root.path())
            .handle_command(&args)
            .await
            .unwrap()
    };
    assert_eq!(generate("Admin.users.index", false).await, 0);
    let page = views.join("Admin/users/index.blade.html");
    let stub = std::fs::read_to_string(&page).unwrap();
    std::fs::write(&page, "custom").unwrap();
    assert_ne!(generate("Admin/users/index", false).await, 0);
    assert_eq!(std::fs::read_to_string(&page).unwrap(), "custom");
    assert_eq!(generate("Admin/users/index", true).await, 0);
    assert_eq!(
        application(root.path())
            .handle_command(&[OsString::from("stub:publish")])
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        std::fs::read_to_string(root.path().join("stubs/view.stub")).unwrap(),
        stub
    );
    std::fs::write(root.path().join("stubs/view.stub"), "<p>Custom</p>").unwrap();
    let args = ["make:view", r"Admin\help", "--extension=html"].map(OsString::from);
    assert_eq!(
        application(root.path())
            .handle_command(&args)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        std::fs::read_to_string(views.join("Admin/help.html")).unwrap(),
        "<p>Custom</p>"
    );
    for invalid in ["../outside", "Admin..users", "/absolute"] {
        assert_ne!(generate(invalid, true).await, 0);
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.path(), views.join("linked")).unwrap();
        assert_ne!(generate("linked.outside", true).await, 0);
        assert!(!root.path().join("outside.blade.html").exists());
        std::fs::remove_file(views.join("linked")).unwrap();
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    for cached in [false, true] {
        if cached {
            assert_eq!(
                application(root.path())
                    .handle_command(&[OsString::from("route:cache")])
                    .await
                    .unwrap(),
                0
            );
        }
        let mut kernel = Kernel::new(application(root.path()));
        kernel.bootstrap().await.unwrap();
        assert_eq!(kernel.get_application().routes_are_cached(), cached);
        let routes = kernel.get_application().routes();
        let stack_for = |path: &str| {
            routes
                .iter()
                .find(|route| route.uri == path)
                .unwrap()
                .middleware
                .join(",")
        };
        let view_stacks = ["/welcome", "/router-view"].map(stack_for);
        let redirect_stack = stack_for("/go-to-view");
        let view = routes
            .iter()
            .find(|route| route.uri == "/router-view")
            .unwrap();
        assert_eq!(view.methods, ["GET", "HEAD"]);
        assert_eq!(view.handler, "view plain");
        assert!(
            view.middleware
                .iter()
                .any(|name| name.ends_with("::InspectTarget"))
        );
        let redirect = routes
            .iter()
            .find(|route| route.uri == "/go-to-view")
            .unwrap();
        assert_eq!(redirect.methods, ["ANY"]);
        assert_eq!(redirect.handler, "redirect 302 Found → /router-view");
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let service = transport.with_state(Arc::new(kernel)).into_make_service();
        let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
        for case in golden[if cached { "cached_matches" } else { "matches" }]
            .as_array()
            .unwrap()
        {
            let method = case["method"].as_str().unwrap();
            let path = case["path"].as_str().unwrap();
            let response = client
                .request(method.parse().unwrap(), format!("{base}{path}"))
                .header("host", case["host"].as_str().unwrap())
                .send()
                .await
                .unwrap();
            if path == "/missing" && matches!(method, "POST" | "OPTIONS") {
                assert_eq!(response.status(), 404, "{case}");
                assert!(!response.headers().contains_key("x-match"), "{case}");
                continue;
            }
            let mut expected = case["result"].clone();
            assert_eq!(response.status(), 200, "{case}");
            if expected["parameters"] == serde_json::json!([]) {
                expected["parameters"] = serde_json::json!({});
            }
            let actual: serde_json::Value =
                serde_json::from_str(response.headers()["x-match"].to_str().unwrap()).unwrap();
            assert_eq!(actual, expected, "cached={cached}: {case}");
            if actual["route"] == "scoped-fallback" {
                assert_eq!(response.headers()["x-group"], "scoped");
            }
            if method == "HEAD" {
                assert!(response.bytes().await.unwrap().is_empty());
            }
        }
        for (path, stack) in ["/welcome", "/router-view"].into_iter().zip(view_stacks) {
            let response = client.get(format!("{base}{path}")).send().await.unwrap();
            assert_eq!(
                response.status(),
                golden["view"]["defaults"]["status"].as_u64().unwrap() as u16
            );
            assert_eq!(response.headers()["x-route-middleware"], stack);
            assert_eq!(response.text().await.unwrap(), "Welcome");
        }
        let response = client
            .get(format!("{base}/go-to-view"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 302);
        assert_eq!(response.headers()["location"], "/router-view");
        assert_eq!(response.headers()["x-route-middleware"], redirect_stack);
        let futures = ["Ada", "Lin"].map(|name| {
            let client = &client;
            let base = &base;
            async move {
                let response = client
                    .get(format!("{base}/welcome/{name}"))
                    .send()
                    .await
                    .unwrap();
                assert_eq!(response.status(), 200);
                assert_eq!(response.text().await.unwrap(), format!("{name}|reader|1|1"));
            }
        });
        let [left, right] = futures;
        tokio::join!(left, right);
        let response = client.get(format!("{base}/custom")).send().await.unwrap();
        assert_eq!(
            response.status(),
            golden["view_custom"]["status"].as_u64().unwrap() as u16
        );
        assert_eq!(response.headers()["x-probe"], "yes");
        assert_eq!(response.text().await.unwrap(), "Taylor|reader|1|1");
        let response = client
            .get(format!("{base}/scope/hello"))
            .header("host", "one.example.test")
            .send()
            .await
            .unwrap();
        assert_eq!(response.headers()["x-group"], "scoped");
        assert_eq!(response.text().await.unwrap(), "Grace|reader|1|1");
        let response = client
            .head(format!("{base}/welcome/Ada"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert!(response.bytes().await.unwrap().is_empty());
        for path in ["/missing-template", "/failure"] {
            let response = client.get(format!("{base}{path}")).send().await.unwrap();
            assert_eq!(response.status(), 500, "{path}");
        }
        assert_eq!(
            application(root.path())
                .handle_command(&[OsString::from("view:cache")])
                .await
                .unwrap(),
            0
        );
        let generated = client
            .get(format!("{base}/generated"))
            .send()
            .await
            .unwrap();
        assert_eq!(generated.status(), 200);
        assert_eq!(generated.text().await.unwrap(), stub);
        let response = client
            .get(format!("{base}/welcome/Ada"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.text().await.unwrap(), "Ada|reader|1|1");

        let response = client
            .get(format!("{base}/api/unknown/nested"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 404);
        assert_eq!(response.text().await.unwrap(), "custom missing");
        server.abort();
        assert!(server.await.unwrap_err().is_cancelled());
    }
    assert_eq!(
        application(root.path())
            .handle_command(&[OsString::from("route:clear")])
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn route_fallback_flag_can_be_reversed_without_reordering_registrations() {
    let mut router = Router::new();
    assert!(
        !router
            .get("/terminal", report)
            .name("terminal")
            .fallback()
            .set_fallback(false)
            .is_fallback
    );
    router.get("/{value}", report).name("ordinary");
    let (parts, body) = ::http::Request::builder()
        .uri("/terminal")
        .body(Body::empty())
        .unwrap()
        .into_parts();
    let response = router
        .dispatch(&mut Request::from_parts(parts, body))
        .await
        .unwrap();
    let actual: serde_json::Value =
        serde_json::from_str(response.parts().headers["x-match"].to_str().unwrap()).unwrap();
    assert_eq!(actual["route"], "terminal");
    assert!(matches!(
        Route::fallback(report),
        Err(RoutingError::NoRegistrationScope)
    ));
    assert!(matches!(
        Route::view("/", "plain", Default::default()),
        Err(RoutingError::NoRegistrationScope)
    ));
}

#[tokio::test]
async fn registrar_contract_exposes_http_methods_and_normalizes_match() {
    use openrust::contracts::routing::Registrar;
    use openrust::http::Method;
    fn method(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        let value = HeaderValue::from_str(request.method().as_str()).unwrap();
        Box::pin(async {
            Ok(Response::empty(StatusCode::NO_CONTENT).header("x-method".parse().unwrap(), value))
        })
    }
    let mut router = Router::new();
    let registrar: &mut dyn Registrar = &mut router;
    registrar.get("/get", Arc::new(method)).unwrap();
    registrar.post("/post", Arc::new(method)).unwrap();
    registrar.put("/put", Arc::new(method)).unwrap();
    registrar.patch("/patch", Arc::new(method)).unwrap();
    registrar.delete("/delete", Arc::new(method)).unwrap();
    registrar.options("/options", Arc::new(method)).unwrap();
    registrar
        .r#match(
            &[Method::from_bytes(b"post").unwrap(), Method::GET],
            "/match",
            Arc::new(method),
        )
        .unwrap();
    assert!(matches!(
        registrar.r#match(&[], "/empty", Arc::new(method)),
        Err(RoutingError::MissingMethods)
    ));
    for (path, accepted) in [
        ("get", vec![Method::GET, Method::HEAD]),
        ("post", vec![Method::POST]),
        ("put", vec![Method::PUT]),
        ("patch", vec![Method::PATCH]),
        ("delete", vec![Method::DELETE]),
        ("options", vec![Method::OPTIONS]),
        ("match", vec![Method::POST, Method::GET, Method::HEAD]),
    ] {
        for method in accepted {
            let (parts, body) = ::http::Request::builder()
                .method(method.clone())
                .uri(format!("/{path}"))
                .body(Body::empty())
                .unwrap()
                .into_parts();
            let response = router
                .dispatch(&mut Request::from_parts(parts, body))
                .await
                .unwrap();
            assert_eq!(response.status(), 204);
            assert_eq!(response.headers()["x-method"], method.as_str());
        }
        let (parts, body) = ::http::Request::builder()
            .method(Method::CONNECT)
            .uri(format!("/{path}"))
            .body(Body::empty())
            .unwrap()
            .into_parts();
        assert!(matches!(
            router.dispatch(&mut Request::from_parts(parts, body)).await,
            Err(HttpError::MethodNotAllowed { .. })
        ));
    }
}
