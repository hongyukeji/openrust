use std::{
    collections::BTreeMap,
    ffi::OsString,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    config::{ConfigError, Environment},
    contracts::{container::Container as _, foundation::Application as _, http::Kernel as _},
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{
        ControllerDispatcher, ResourceAction, ResourceController, ResourceRegistration,
        RouteListEntry, Router, RoutingError,
    },
    support::{
        ProviderResult, ServiceProvider,
        facades::{Request as RequestFacade, Route},
    },
};
use openrust::{
    http::Json,
    routing::{Action, Params, Resource, resource},
    testing::TestApp,
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::timeout,
};

struct Photos;
struct Posts;

mod handlers {
    pub mod library_books {
        pub async fn index() -> &'static str {
            "library"
        }

        pub mod reviews {
            pub async fn index() -> &'static str {
                "reviews"
            }

            pub async fn show() -> &'static str {
                "review"
            }

            pub async fn update() -> &'static str {
                "updated"
            }
        }
    }

    pub mod member {
        pub async fn index() -> &'static str {
            "members"
        }

        pub async fn show() -> &'static str {
            "profile"
        }
    }
}

struct ResourceTrace;

impl openrust::contracts::http::Middleware for ResourceTrace {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: openrust::http::BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move { Ok(next.run(request).await.with_header("x-resource", "traced")) })
    }
}

async fn resource_item(Params((id,)): Params<(i64,)>) -> Json<i64> {
    Json(id)
}

async fn superseded_item() -> &'static str {
    "superseded"
}

async fn resource_link() -> Json<String> {
    Json(openrust::url::route(resource_item, 42).unwrap())
}

fn handler_resources(route: &mut Router) -> Result<(), RoutingError> {
    resource!(self::handlers::library_books);
    resource!(self::handlers::library_books::reviews::{update, index, show})
        .shallow()
        .middleware(ResourceTrace)
        .without_middleware_for::<ResourceTrace>(Action::Show);
    resource!(self::handlers::member)
        .except(Action::Index)
        .single();
    route
        .resource(
            "entries",
            Resource::new().show(superseded_item).show(resource_item),
        )
        .name("records")
        .parameters([("records", "id")])
        .middleware_for(Action::Show, ResourceTrace)
        .register()?;
    route.get("/resource-link", resource_link)?;
    Ok(())
}

#[tokio::test]
async fn handler_resources_keep_action_order_identity_and_group_options() {
    let mut router = Router::new();
    handler_resources(&mut router).unwrap();
    let entries = router.get_routes();
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.uri.as_str())
            .collect::<Vec<_>>(),
        [
            "library-books",
            "reviews/{review}",
            "library-books/{library_book}/reviews",
            "reviews/{review}",
            "member",
            "records/{id}",
            "resource-link"
        ]
    );
    assert_eq!(entries[1].method, "PUT|PATCH");
    assert!(entries[5].action.ends_with("::resource_item"));

    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().routes(handler_resources))
    })
    .unwrap();
    app.artisan(["route:list", "--json"])
        .await
        .assert_successful();
    app.get("/library-books")
        .await
        .unwrap()
        .assert_see("library");
    app.get("/library-books/7/reviews")
        .await
        .unwrap()
        .assert_header("x-resource", "traced");
    app.get("/reviews/9")
        .await
        .unwrap()
        .assert_see("review")
        .assert_header_missing("x-resource");
    app.get("/library-books/7/reviews/9")
        .await
        .unwrap()
        .assert_not_found();
    app.get("/member").await.unwrap().assert_see("profile");
    app.get("/member/profile").await.unwrap().assert_not_found();
    app.get("/records/42").await.unwrap().assert_exact_json(42);
    app.get("/records/42")
        .await
        .unwrap()
        .assert_header("x-resource", "traced");
    let link = app.get("/resource-link").await.unwrap().json();
    let path = ::url::Url::parse(link.as_str().unwrap()).unwrap();
    assert_eq!(path.path(), "/records/42");
}

#[tokio::test]
async fn deferred_resource_configuration_errors_stop_application_boot() {
    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().routes(|route: &mut Router| {
            resource!(self::handlers::member).single();
            Ok(())
        }))
    })
    .unwrap();
    let error = app.boot().await.unwrap_err();
    assert!(
        format!("{error:?}").contains("SingletonResourceIndex"),
        "{error:?}"
    );

    let mut router = Router::new();
    assert!(matches!(
        router
            .resource("members", Resource::new().show(superseded_item))
            .parameters([("unrelated", "user")])
            .register(),
        Err(RoutingError::UnknownResourceSegment { .. })
    ));
    assert!(router.get_routes().is_empty());
}

impl Photos {
    fn handle<'a>(&'a self, _: &'a mut Request) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async { Response::json(StatusCode::OK, "photos") })
    }
}

impl Posts {
    fn handle<'a>(&'a self, _: &'a mut Request) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async { Response::json(StatusCode::OK, "posts") })
    }
}

fn all<C: Send + Sync + 'static>(
    action: for<'a> fn(&'a C, &'a mut Request) -> HttpFuture<'a, Result<Response, HttpError>>,
) -> ResourceController<C> {
    use ResourceAction::{Create, Destroy, Edit, Index, Show, Store, Update};
    [Index, Create, Store, Show, Edit, Update, Destroy]
        .into_iter()
        .fold(ResourceController::new(), |controller, key| {
            controller.action(key, action)
        })
}

fn entries(prefix: &str) -> [ResourceRegistration; 2] {
    [
        ResourceRegistration::new(format!("{prefix}photos"), all(Photos::handle)),
        ResourceRegistration::new(format!("{prefix}posts"), all(Posts::handle)),
    ]
}

fn singleton_entries(prefix: &str) -> [ResourceRegistration; 2] {
    [
        ResourceRegistration::new(format!("{prefix}photo"), all(Photos::handle)),
        ResourceRegistration::new(format!("{prefix}post"), all(Posts::handle).creatable()),
    ]
}

#[test]
fn singleton_batches_preserve_lifecycle_order_and_stop_at_first_error() {
    let mut router = Router::new();
    router.singletons(singleton_entries("")).unwrap();
    router.api_singletons(singleton_entries("api/")).unwrap();
    let routes: Vec<_> = router
        .get_routes()
        .into_iter()
        .map(|route| (route.uri, route.name.unwrap()))
        .collect();
    let expected = [
        ("photo", "photo.show"),
        ("photo/edit", "photo.edit"),
        ("photo", "photo.update"),
        ("post", "post.show"),
        ("post/edit", "post.edit"),
        ("post", "post.update"),
        ("post/create", "post.create"),
        ("post", "post.store"),
        ("post", "post.destroy"),
        ("api/photo", "photo.show"),
        ("api/photo", "photo.update"),
        ("api/post", "post.show"),
        ("api/post", "post.update"),
        ("api/post", "post.store"),
        ("api/post", "post.destroy"),
    ];
    assert_eq!(
        routes
            .iter()
            .map(|(uri, name)| (uri.as_str(), name.as_str()))
            .collect::<Vec<_>>(),
        expected
    );
    assert!(matches!(
        Route::singletons(singleton_entries("")),
        Err(RoutingError::NoRegistrationScope)
    ));
    assert!(matches!(
        Route::api_singletons(singleton_entries("")),
        Err(RoutingError::NoRegistrationScope)
    ));

    let mut router = Router::new();
    let result = router.singletons([
        ResourceRegistration::new("first", all(Photos::handle).only(&[ResourceAction::Show])),
        ResourceRegistration::new("broken", ResourceController::<Posts>::new()),
        ResourceRegistration::new("last", all(Photos::handle)),
    ]);
    assert!(matches!(
        result,
        Err(RoutingError::MissingResourceAction { .. })
    ));
    assert_eq!(router.get_routes().len(), 1);
    assert_eq!(router.get_routes()[0].name.as_deref(), Some("first.show"));
}

fn oracle() -> Value {
    serde_json::from_str(include_str!(
        "../../../.agents/project/audits/controllers-tutorial/resource-batches-oracle.json"
    ))
    .unwrap()
}

fn compare_route_rows(routes: Vec<RouteListEntry>) {
    let observed: Vec<_> = routes
        .into_iter()
        .map(|route| {
            let action = route.action.rsplit("::").next().unwrap();
            json!({
                "methods": route.method,
                "uri": route.uri.trim_start_matches('/'),
                "name": route.name,
                "action": action,
            })
        })
        .collect();
    let expected: Vec<_> = oracle()
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            json!({
                "methods": row["methods"],
                "uri": row["uri"],
                "name": row["name"],
                "action": row["action"],
            })
        })
        .collect();
    assert_eq!(observed, expected);
}

#[test]
fn router_batch_registration_matches_fixed_order_and_stops_at_first_error() {
    use ResourceAction::Index;
    let mut router = Router::new();
    router.resources(entries("")).unwrap();
    router.api_resources(entries("api/")).unwrap();
    router
        .soft_deletable_resources(entries("archive/"))
        .unwrap();
    compare_route_rows(router.get_routes());
    assert!(matches!(
        Route::resources(entries("")),
        Err(RoutingError::NoRegistrationScope)
    ));

    let mut router = Router::new();
    let result = router.resources([
        ResourceRegistration::new("first", all(Photos::handle).only(&[Index])),
        ResourceRegistration::new("broken", ResourceController::<Posts>::new()),
        ResourceRegistration::new("last", all(Photos::handle).only(&[Index])),
    ]);
    assert!(matches!(
        result,
        Err(RoutingError::MissingResourceAction { .. })
    ));
    assert_eq!(router.get_routes().len(), 1);
    assert_eq!(router.get_routes()[0].name.as_deref(), Some("first.index"));
}

struct FixtureProvider;

struct ActionDependency(&'static str);
struct ConstructorDependency(&'static str);
struct InjectionController(Arc<ConstructorDependency>);
struct TeamController;
struct MissingDependency;
struct SkippedDependency;
static RESOLVED_AFTER_FAILURE: AtomicBool = AtomicBool::new(false);
static ACTION_RAN_AFTER_FAILURE: AtomicBool = AtomicBool::new(false);

impl TeamController {
    fn show<'a>(&'a self, request: &'a mut Request) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let team = request.input(Some("team.name")).await?;
            Response::json(StatusCode::OK, team)
        })
    }
}

impl InjectionController {
    fn injected<'a>(
        &'a self,
        request: &'a mut Request,
        dependency: Arc<ActionDependency>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            assert_eq!(request.route("id"), Some("42"));
            Response::json(StatusCode::OK, format!("{}-{}", self.0.0, dependency.0))
        })
    }

    fn update<'a>(
        &'a self,
        request: &'a mut Request,
        (action, constructor): (Arc<ActionDependency>, Arc<ConstructorDependency>),
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let team = request.input(Some("team.name")).await?.unwrap();
            let team = team.as_str().unwrap();
            let parameter = request.route("id").or_else(|| request.route("injection"));
            Response::json(
                StatusCode::OK,
                format!(
                    "{}-{}-{}-{}-{team}",
                    self.0.0,
                    action.0,
                    constructor.0,
                    parameter.unwrap()
                ),
            )
        })
    }

    fn missing<'a>(
        &'a self,
        _: &'a mut Request,
        _: (Arc<MissingDependency>, Arc<SkippedDependency>),
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        ACTION_RAN_AFTER_FAILURE.store(true, Ordering::Relaxed);
        Box::pin(async { Response::json(StatusCode::OK, "unexpected") })
    }
}

impl ServiceProvider for FixtureProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.container()
                .bind::<Photos, _>(|_| Ok(Arc::new(Photos)))?;
            app.container()
                .bind::<TeamController, _>(|_| Ok(Arc::new(TeamController)))?;
            app.container().bind::<Posts, _>(|_| Ok(Arc::new(Posts)))?;
            app.container().bind::<ConstructorDependency, _>(|_| {
                Ok(Arc::new(ConstructorDependency("ctor")))
            })?;
            app.container()
                .bind::<InjectionController, _>(|container| {
                    Ok(Arc::new(InjectionController(container.make()?)))
                })?;
            app.container()
                .bind_async::<ActionDependency, _>(|_| {
                    Box::pin(async {
                        tokio::task::yield_now().await;
                        assert!(RequestFacade::path().is_ok());
                        Ok(Arc::new(ActionDependency("injected")))
                    })
                })
                .await?;
            app.container().bind::<SkippedDependency, _>(|_| {
                RESOLVED_AFTER_FAILURE.store(true, Ordering::Relaxed);
                Ok(Arc::new(SkippedDependency))
            })?;
            Ok(())
        })
    }
}

fn web() -> Result<(), RoutingError> {
    Route::post(
        "/team",
        openrust::routing::ControllerDispatcher::new(TeamController::show),
    )?;
    Route::get(
        "/injection/{id}",
        openrust::routing::ControllerDispatcher::with_dependency(InjectionController::injected),
    )?;
    Route::put(
        "/injection/{id}",
        ControllerDispatcher::with_dependencies(InjectionController::update),
    )?;
    Route::get(
        "/injection-missing",
        ControllerDispatcher::with_dependencies(InjectionController::missing),
    )?;
    Route::resource(
        "resource-injections",
        ResourceController::new()
            .action_with_dependencies(ResourceAction::Update, InjectionController::update)
            .only(&[ResourceAction::Update])
            .parameter("resource-injections", "injection"),
    )?;
    Route::resources(entries(""))?;
    Route::api_resources(entries("api/"))?;
    Route::soft_deletable_resources(entries("archive/"))?;
    Route::singletons(singleton_entries("settings/"))?;
    Route::api_singletons(singleton_entries("settings-api/"))?;
    Route::singleton("profile", all(Photos::handle))?;
    Route::singleton("albums.thumbnail", all(Photos::handle).creatable())?;
    Route::singleton("avatar", all(Photos::handle).destroyable())?;
    Route::api_singleton("api/profile", all(Posts::handle))?;
    Route::api_singleton("api/albums.thumbnail", all(Posts::handle).creatable())?;
    Route::set_resource_verbs(&[("create", "new"), ("edit", "change")])?;
    assert_eq!(Route::resource_verbs()?["create"], "new");
    Route::resources(entries("localized/"))?;
    Route::singletons(singleton_entries("localized-settings/"))
}

#[test]
fn resource_uri_verbs_merge_and_only_affect_future_registration() {
    let mut router = Router::new();
    assert_eq!(router.resource_verbs()["create"], "create");
    assert_eq!(router.resource_verbs()["edit"], "edit");
    router.resources(entries("original/")).unwrap();
    router.set_resource_verbs(&[("create", "new")]);
    router.set_resource_verbs(&[("edit", "change")]);
    router.set_resource_verbs(&[]);
    router.resources(entries("localized/")).unwrap();
    router.singletons(singleton_entries("settings/")).unwrap();
    assert_eq!(Router::new().resource_verbs()["create"], "create");
    assert!(matches!(
        Route::resource_verbs(),
        Err(RoutingError::NoRegistrationScope)
    ));
    assert!(matches!(
        Route::set_resource_verbs(&[]),
        Err(RoutingError::NoRegistrationScope)
    ));

    let routes = router.get_routes();
    for (uri, name) in [
        ("original/photos/create", "photos.create"),
        ("original/photos/{photo}/edit", "photos.edit"),
        ("localized/photos/new", "photos.create"),
        ("localized/photos/{photo}/change", "photos.edit"),
        ("settings/post/new", "post.create"),
        ("settings/post/change", "post.edit"),
    ] {
        assert!(
            routes.iter().any(|route| {
                route.uri == uri
                    && route.name.as_deref() == Some(name)
                    && route.method == "GET|HEAD"
            }),
            "{uri}"
        );
    }
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

fn web_config(_: &Path, _: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    Ok([
        (
            "app".into(),
            json!({"key":"a".repeat(32),"locale":"en","fallback_locale":"en"}),
        ),
        ("session".into(), json!({"driver":"array"})),
    ]
    .into())
}

#[tokio::test]
async fn facade_batch_registration_dispatches_distinct_controllers_over_tcp() {
    let temp = tempfile::tempdir().unwrap();
    let application = || {
        Application::configure(temp.path().to_owned())
            .with_config(web_config)
            .with_providers(vec![Box::new(FixtureProvider)])
            .with_routing(Routing::default().web(web))
            .create()
            .unwrap()
    };
    assert_eq!(
        application()
            .handle_command(&[OsString::from("route:list"), OsString::from("--json")])
            .await
            .unwrap(),
        0
    );
    let mut kernel = Kernel::new(application());
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    let mut rows = oracle().as_array().unwrap().clone();
    rows.extend([
        json!({"methods": "POST", "uri": "team", "response_body": "routing",
               "request_body": "{\"team\":{\"name\":\"routing\"}}"}),
        json!({"methods": "GET", "uri": "settings/photo", "action": "Photos@show"}),
        json!({"methods": "GET", "uri": "settings/post/create", "action": "Posts@create"}),
        json!({"methods": "GET", "uri": "settings/post/edit", "action": "Posts@edit"}),
        json!({"methods": "GET", "uri": "settings-api/photo", "action": "Photos@show"}),
        json!({"methods": "DELETE", "uri": "settings-api/post", "action": "Posts@destroy"}),
        json!({"methods": "GET", "uri": "profile", "action": "Photos@show"}),
        json!({"methods": "GET", "uri": "profile/edit", "action": "Photos@edit"}),
        json!({"methods": "PUT", "uri": "profile", "action": "Photos@update"}),
        json!({"methods": "GET", "uri": "albums/12/thumbnail", "action": "Photos@show"}),
        json!({"methods": "GET", "uri": "albums/12/thumbnail/edit", "action": "Photos@edit"}),
        json!({"methods": "PATCH", "uri": "albums/12/thumbnail", "action": "Photos@update"}),
        json!({"methods": "GET", "uri": "albums/12/thumbnail/create", "action": "Photos@create"}),
        json!({"methods": "POST", "uri": "albums/12/thumbnail", "action": "Photos@store"}),
        json!({"methods": "DELETE", "uri": "albums/12/thumbnail", "action": "Photos@destroy"}),
        json!({"methods": "DELETE", "uri": "avatar", "action": "Photos@destroy"}),
        json!({"methods": "GET", "uri": "api/profile", "action": "Posts@show"}),
        json!({"methods": "PATCH", "uri": "api/profile", "action": "Posts@update"}),
        json!({"methods": "POST", "uri": "api/albums/12/thumbnail", "action": "Posts@store"}),
        json!({"methods": "DELETE", "uri": "api/albums/12/thumbnail", "action": "Posts@destroy"}),
        json!({"methods": "GET", "uri": "profile/12", "status": 404}),
        json!({"methods": "GET", "uri": "avatar/create", "status": 404}),
        json!({"methods": "POST", "uri": "avatar", "status": 405}),
        json!({"methods": "GET", "uri": "api/profile/edit", "status": 404}),
        json!({"methods": "GET", "uri": "api/albums/12/thumbnail/create", "status": 404}),
        json!({"methods": "GET", "uri": "api/albums/12/thumbnail/edit", "status": 404}),
        json!({"methods": "GET", "uri": "injection/42", "action": "Ctor-Injected@show"}),
        json!({"methods": "PUT", "uri": "injection/77", "response_body": "ctor-injected-ctor-77-teams",
               "request_body": "{\"team\":{\"name\":\"teams\"}}"}),
        json!({"methods": "PATCH", "uri": "resource-injections/78", "response_body": "ctor-injected-ctor-78-teams",
               "request_body": "{\"team\":{\"name\":\"teams\"}}"}),
        json!({"methods": "GET", "uri": "injection-missing", "status": 500}),
        json!({"methods": "GET", "uri": "localized/photos/new", "action": "Photos@create"}),
        json!({"methods": "GET", "uri": "localized/photos/1/change", "action": "Photos@edit"}),
        json!({"methods": "GET", "uri": "localized-settings/post/new", "action": "Posts@create"}),
        json!({"methods": "GET", "uri": "localized-settings/post/change", "action": "Posts@edit"}),
    ]);
    for row in &rows {
        let method = row["methods"].as_str().unwrap().split('|').next().unwrap();
        let path = row["uri"]
            .as_str()
            .unwrap()
            .replace("{photo}", "1")
            .replace("{post}", "1");
        let status = row["status"].as_u64().unwrap_or(200);
        let request_body = row["request_body"].as_str().unwrap_or("");
        timeout(Duration::from_secs(6), async {
            let mut socket = TcpStream::connect(address).await.unwrap();
            socket.write_all(format!("{method} /{path} HTTP/1.1\r\nHost: {address}\r\nSec-Fetch-Site: same-origin\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{request_body}", request_body.len()).as_bytes()).await.unwrap();
            let mut response = String::new();
            socket.read_to_string(&mut response).await.unwrap();
            let (head, actual) = response.split_once("\r\n\r\n").unwrap();
            assert!(head.starts_with(&format!("HTTP/1.1 {status} ")), "{method} {path}: {response}");
            if status == 200 {
                let body = row["response_body"].as_str().map_or_else(
                    || row["action"].as_str().unwrap().split('@').next().unwrap().to_ascii_lowercase(),
                    str::to_owned,
                );
                assert_eq!(serde_json::from_str::<Value>(actual).unwrap(), body, "{method} {path}");
            }
        }).await.unwrap();
    }
    server.abort();
    let _ = server.await;
    assert!(!RESOLVED_AFTER_FAILURE.load(Ordering::Relaxed));
    assert!(!ACTION_RAN_AFTER_FAILURE.load(Ordering::Relaxed));
}

impl Photos {
    fn show_details<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let parameters: serde_json::Map<_, _> =
                ["photo", "comment", "project", "note", "tenant", "operator"]
                    .into_iter()
                    .filter_map(|name| {
                        request
                            .route(name)
                            .map(|value| (name.to_owned(), Value::from(value)))
                    })
                    .collect();
            Response::json(
                StatusCode::OK,
                json!({"action": "show", "parameters": parameters}),
            )
        })
    }
}

fn resource_options(router: &mut Router) -> Result<(), RoutingError> {
    use ResourceAction::{Create, Destroy, Index, Show, Store, Update};

    let resource = || all(Photos::show_details);
    router.resource("only/photos", resource().only(&[Index, Show]))?;
    router.resource(
        "except/photos",
        resource().except(&[Create, Store, Update, Destroy]),
    )?;
    router.resource("projects.notes", resource().only(&[Index, Show]))?;
    router.resource("photos.comments", resource().shallow())?;
    router.resource(
        "titles/photos",
        resource()
            .only(&[Index, Create, Show])
            .names(&[(Create, "old.build"), (Index, "old.home")])
            .names(&[(Create, "photos.build")])
            .name(Show, "photos.exhibit"),
    )?;
    router.resource(
        "admin/users",
        resource()
            .only(&[Show])
            .parameters(&[("users", "ignored")])
            .parameters(&[]),
    )?;
    router.resource(
        "custom/accounts.users",
        resource()
            .only(&[Show])
            .parameters(&[("users", "admin_user"), ("accounts", "tenant")])
            .parameter("users", "operator"),
    )?;
    let supplemental = || async {
        Response::json(
            StatusCode::OK,
            json!({"action": "Closure", "parameters": []}),
        )
    };
    router.get("/early/photos/popular", supplemental)?;
    router.resource("early/photos", resource().only(&[Show]))?;
    router.resource("late/photos", resource().only(&[Show]))?;
    router.get("/late/photos/popular", supplemental)?;
    Ok(())
}

fn options_oracle() -> Value {
    serde_json::from_str(include_str!(
        "../../../.agents/project/audits/controllers-tutorial/resource-route-options-oracle.json"
    ))
    .unwrap()
}

#[test]
fn resource_route_options_follow_fixed_metadata() {
    let expected = options_oracle();
    let mut router = Router::new();
    resource_options(&mut router).unwrap();
    let rows: Vec<_> = router
        .get_routes()
        .into_iter()
        .map(|route| {
            let action = route
                .action
                .rsplit_once('@')
                .map_or("Closure", |(_, action)| action);
            json!({"methods": route.method, "uri": route.uri, "name": route.name, "action": action})
        })
        .collect();
    assert_eq!(Value::Array(rows), expected["routes"]);
}

fn options_facade() -> Result<(), RoutingError> {
    Route::group(openrust::routing::RouteGroup::new(), resource_options)
}

#[tokio::test]
async fn resource_route_options_keep_static_priority_and_nested_parameters_over_tcp() {
    let temp = tempfile::tempdir().unwrap();
    let application = || {
        Application::configure(temp.path().to_owned())
            .with_config(web_config)
            .with_providers(vec![Box::new(FixtureProvider)])
            .with_routing(Routing::default().web(options_facade))
            .create()
            .unwrap()
    };
    assert_eq!(
        application()
            .handle_command(&[OsString::from("route:list"), OsString::from("--json")])
            .await
            .unwrap(),
        0
    );
    let mut kernel = Kernel::new(application());
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    for row in options_oracle()["requests"].as_array().unwrap() {
        let path = row["uri"].as_str().unwrap();
        // 固定 Rust 基线的字面路径优先级独立于笔记中的历史 PHP 注册顺序。
        let expected = if path == "/late/photos/popular" {
            json!({"action":"Closure","parameters":[]})
        } else {
            json!({"action":row["action"],"parameters":row["parameters"]})
        };
        timeout(Duration::from_secs(6), async {
            let mut socket = TcpStream::connect(address).await.unwrap();
            socket
                .write_all(
                    format!("GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n")
                        .as_bytes(),
                )
                .await
                .unwrap();
            let mut response = String::new();
            socket.read_to_string(&mut response).await.unwrap();
            let (header, body) = response.split_once("\r\n\r\n").unwrap();
            assert!(header.starts_with("HTTP/1.1 200"), "{path}: {response}");
            assert_eq!(
                serde_json::from_str::<Value>(body).unwrap(),
                expected,
                "{path}"
            );
        })
        .await
        .unwrap();
    }
    server.abort();
    let _ = server.await;
}

impl openrust::routing::InvokableController for Photos {
    type Output = Response;

    fn invoke<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Self::Output, HttpError>> {
        self.handle(request)
    }
}

#[test]
fn invokable_dispatcher_registers_a_controller_type_without_a_method_pointer() {
    let mut router = Router::new();
    router
        .post(
            "/provision",
            openrust::routing::ControllerDispatcher::<Photos>::invokable(),
        )
        .unwrap();
    let routes = router.get_routes();
    assert_eq!(routes.len(), 1);
    assert_eq!(routes[0].action, std::any::type_name::<Photos>());
    assert_eq!(routes[0].method, "POST");
    assert_eq!(routes[0].uri, "provision");
}
