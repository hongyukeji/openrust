use std::{
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    auth::{
        Access, AuthFuture, AuthIdentifier, AuthManager, AuthResult, Authenticated, DatabaseUser,
        access::{Argument, GateRegistry, Policy, PolicyTarget, Response as Decision},
        guard::Auth as TypedAuth,
        middleware::Authorize,
    },
    contracts::{
        auth::Authenticatable, config::Repository, container::Container as _,
        foundation::Application as _, http::Kernel as _,
    },
    database::{
        DatabaseManager, Value,
        eloquent::{Model, ModelMetadata, ModelState},
    },
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, HttpFuture, Json as JsonResponse, Request, Response, StatusCode},
    routing::{ControllerDispatcher, RoutingError, controller},
    support::facades::{Gate, Route},
};
use serde_json::{Value as Json, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::timeout,
};

#[derive(Clone)]
struct Identity(&'static str);

impl Authenticatable for Identity {
    fn get_auth_identifier_name(&self) -> &str {
        "id"
    }
    fn get_auth_identifier(&self) -> AuthIdentifier {
        AuthIdentifier::String(self.0.into())
    }
    fn get_auth_password_name(&self) -> &str {
        "password"
    }
    fn get_auth_password(&self) -> Option<&str> {
        None
    }
    fn get_remember_token(&self) -> Option<&str> {
        None
    }
    fn set_remember_token(&mut self, _: Option<String>) {}
    fn get_remember_token_name(&self) -> &str {
        "remember_token"
    }
}

fn identity(user: Option<&dyn Authenticatable>, expected: &str) -> bool {
    matches!(user.map(Authenticatable::get_auth_identifier),
        Some(AuthIdentifier::String(id)) if id == expected)
}

struct Document(ModelState);

impl Model for Document {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata =
            ModelMetadata::new("gate_test_documents").timestamps(None, None);
        &META
    }
    fn from_state(state: ModelState) -> Self {
        Self(state)
    }
    fn state(&self) -> &ModelState {
        &self.0
    }
    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}

struct DocumentPolicy;

impl Policy<Document> for DocumentPolicy {
    fn has_ability(&self, ability: &str) -> bool {
        matches!(ability, "update" | "create" | "create-for" | "conceal")
    }

    fn before<'a>(
        &'a self,
        user: Option<&'a dyn Authenticatable>,
        _: &'a str,
        _: &'a [&'a Argument],
    ) -> AuthFuture<'a, AuthResult<Option<Decision>>> {
        Box::pin(async move { Ok(identity(user, "editor").then(Decision::allow)) })
    }

    fn evaluate<'a>(
        &'a self,
        ability: &'a str,
        user: Option<&'a dyn Authenticatable>,
        document: Option<&'a Document>,
        args: &'a [&'a Argument],
    ) -> AuthFuture<'a, AuthResult<Option<Decision>>> {
        Box::pin(async move {
            let decision = match ability {
                "conceal" => Decision::deny_as_not_found("Document is unavailable."),
                "create" => Decision::from(document.is_none() && identity(user, "owner")),
                "create-for" => Decision::from(
                    document.is_none()
                        && identity(user, "owner")
                        && args
                            .first()
                            .and_then(|arg| arg.downcast_ref::<Document>())
                            .is_some_and(|parent| {
                                parent.get_attribute("owner") == Some(&Value::from("owner"))
                            }),
                ),
                "update"
                    if document.is_some_and(|document| {
                        document.get_attribute("owner") == Some(&Value::from("owner"))
                    }) && identity(user, "owner")
                        && args
                            .first()
                            .and_then(|arg| arg.downcast_ref::<String>())
                            .is_some_and(|scope| scope == "internal") =>
                {
                    Decision::allow()
                }
                _ => Decision::deny("Only the owner may edit this document."),
            };
            Ok(Some(decision))
        })
    }
}

fn status(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Response::json(StatusCode::OK, json!({"ok":true})) })
}

struct DocumentController;

#[controller]
impl DocumentController {
    #[authorize("create-for", PolicyTarget::of::<Document>(), "document")]
    fn store<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        status(request)
    }
}

fn explicit(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let _ = Gate::authorize(request, "user-only", &[]).await?;
        let scope = Gate::for_user(Some(Arc::new(Identity("owner"))))?;
        assert!(scope.check(&["user-only", "public"], &[]).await?);
        assert!(scope.any(&["unknown", "public"], &[]).await?);
        assert!(scope.none(&["unknown", "denied"], &[]).await?);
        assert!(scope.allow_if(|user| identity(Some(user), "owner")).is_ok());
        assert!(scope.deny_if(|user| identity(Some(user), "owner")).is_err());
        Response::json(StatusCode::OK, json!({"ok":true}))
    })
}

async fn typed_identity(Authenticated(user): Authenticated<Identity>) -> JsonResponse<Json> {
    JsonResponse(json!({"user": user.0}))
}

async fn typed_guard_identity(auth: TypedAuth<Identity>) -> Result<JsonResponse<Json>, HttpError> {
    Ok(JsonResponse(json!({
        "id": auth.identifier().await?,
        "active": auth.check().await?,
    })))
}

fn view_private(user: &Identity, owner: &str) -> Access {
    if user.0 == owner {
        Access::allow()
    } else if user.0 == "editor" {
        Access::deny("Only the owner can view this document.")
    } else {
        Access::deny_as_not_found()
    }
}

async fn view_public(_: Option<&Identity>) -> bool {
    true
}

async fn typed_guard_can(auth: TypedAuth<Identity>) -> Result<JsonResponse<Json>, HttpError> {
    let owner = String::from("owner");
    Ok(JsonResponse(json!({
        "private":auth.can(view_private, owner.as_str()).await?,
        "public":auth.can(view_public, ()).await?,
        "password":auth.check_legacy_password(&openrust::hash::Password::from("fixture")).await?,
    })))
}

async fn typed_guard_authorize(auth: TypedAuth<Identity>) -> Result<JsonResponse<Json>, HttpError> {
    let owner = String::from("owner");
    auth.authorize(view_private, owner.as_str()).await?;
    Ok(JsonResponse(json!({"ok":true})))
}

async fn incompatible_identity(_: Authenticated<DatabaseUser>) -> JsonResponse<Json> {
    JsonResponse(json!({"unexpected": true}))
}

fn typed_request_identity(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = request.user_as::<Identity>(Some("test")).await?;
        Response::json(StatusCode::OK, json!({"user": user.map(|user| user.0)}))
    })
}

fn api() -> Result<(), RoutingError> {
    Route::get_with("/public", status, |route| {
        route.can("public", &[]);
        Ok(())
    })?;
    Route::get("/user", explicit)?;
    Route::get("/typed-user", typed_identity)?;
    Route::get("/typed-guard-user", typed_guard_identity)?;
    Route::get("/typed-guard-can", typed_guard_can)?;
    Route::get("/typed-guard-authorize", typed_guard_authorize)?;
    Route::get("/typed-wrong", incompatible_identity)?;
    Route::get("/typed-request-user", typed_request_identity)?;
    for ability in ["before", "after", "denied", "unknown", "status"] {
        Route::get_with(&format!("/{ability}"), status, |route| {
            route.can(ability, &[]);
            Ok(())
        })?;
    }
    Route::get_with("/update/{document}", status, |route| {
        route
            .model::<Document>("document")?
            .can("update", &["document", "'internal'"])
            .middleware_name("auth");
        Ok(())
    })?;
    Route::get_with("/conceal/{document}", status, |route| {
        route
            .model::<Document>("document")?
            .can("conceal", &["document"]);
        Ok(())
    })?;
    Route::get_with("/create", status, |route| {
        route.middleware(Arc::new(
            Authorize::new("create", std::iter::empty::<String>())
                .with_argument(PolicyTarget::of::<Document>()),
        ));
        Ok(())
    })?;
    Route::get_with(
        "/controller/create/{document}",
        ControllerDispatcher::new(DocumentController::store).with_middleware("store"),
        |route| {
            route.model::<Document>("document")?;
            Ok(())
        },
    )
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

async fn request(address: SocketAddr, path: &str, user: &str, status: u16) -> Json {
    timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream.write_all(format!("GET /api{path} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nConnection: close\r\nX-Test-User: {user}\r\n\r\n").as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with(&format!("HTTP/1.1 {status} ")), "{path} {response}");
        serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
    }).await.unwrap()
}

fn register(registry: &GateRegistry, observed: &Arc<AtomicUsize>, public: bool) {
    registry.define_guest("public", move |_, _| {
        Box::pin(async move { Ok(public.into()) })
    });
    registry.define("user-only", |_, _| {
        Box::pin(async { Ok(Decision::allow()) })
    });
    registry.define("denied", |_, _| {
        Box::pin(async { Ok(Decision::deny("Explicit denial.")) })
    });
    registry.define("status", |_, _| {
        Box::pin(async {
            Ok(Decision::deny_with_status(
                StatusCode::CONFLICT,
                "Document is locked.",
            ))
        })
    });
    // A typed policy with a matching ability takes precedence over the named gate.
    registry.define("update", |_, _| {
        Box::pin(async { Ok(Decision::deny("Named callback was reached.")) })
    });
    registry.policy(DocumentPolicy);
    registry.default_denial_response(Decision::deny("No applicable ability."));
    registry.before(|user, ability, _| {
        Box::pin(async move {
            Ok((ability == "before" && identity(user, "admin")).then(Decision::allow))
        })
    });
    let observed = observed.clone();
    registry.after(move |_, ability, result, _| {
        if ability == "before" && result.is_some_and(Decision::allowed) {
            observed.fetch_add(1, Ordering::Relaxed);
        }
        Box::pin(async move { Ok(matches!(ability, "after" | "denied").then(Decision::allow)) })
    });
}

async fn start(
    config: Json,
    public: bool,
) -> (
    SocketAddr,
    tokio::task::JoinHandle<()>,
    Arc<AtomicUsize>,
    openrust::database::Connection,
) {
    let mut app = Application::configure(std::env::temp_dir())
        .with_config(|_, _| {
            Ok([
                ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                (
                    "auth".into(),
                    json!({
                        "defaults":{"guard":"test"},
                        "guards":{"test":{"driver":"header"}}
                    }),
                ),
            ]
            .into())
        })
        .with_routing(Routing::default().api(api))
        .create()
        .unwrap();
    app.boot().await.unwrap();
    app.container()
        .bind::<DocumentController, _>(|_| Ok(Arc::new(DocumentController)))
        .unwrap();
    let repository = app.container().get::<dyn Repository>("config").unwrap();
    repository.set("database.default", json!("gate")).unwrap();
    repository.set("database.connections.gate", config).unwrap();
    let connection = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    let auth = app.container().make::<AuthManager>().unwrap();
    auth.via_request("header", |request| {
        Box::pin(async move {
            let user = match request
                .headers()
                .get("x-test-user")
                .and_then(|header| header.to_str().ok())
            {
                Some("owner") => Some(Identity("owner")),
                Some("editor") => Some(Identity("editor")),
                Some("admin") => Some(Identity("admin")),
                Some("other") => Some(Identity("other")),
                _ => None,
            };
            Ok(user.map(|user| Box::new(user) as Box<dyn Authenticatable>))
        })
    });
    let observed = Arc::new(AtomicUsize::new(0));
    register(
        &app.container().make::<GateRegistry>().unwrap(),
        &observed,
        public,
    );
    for sql in [
        "DROP TABLE IF EXISTS gate_test_documents",
        "CREATE TABLE gate_test_documents (id BIGINT PRIMARY KEY, owner VARCHAR(30))",
        "INSERT INTO gate_test_documents VALUES (1, 'owner')",
    ] {
        connection.statement(sql, &[]).await.unwrap();
    }
    let mut kernel = Kernel::new(app);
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
    (address, server, observed, connection)
}

async fn verify(config: Json) {
    let (address, server, observed, connection) = start(config, true).await;
    request(address, "/public", "", 200).await;
    request(address, "/user", "", 403).await;
    request(address, "/user", "owner", 200).await;
    assert_eq!(
        request(address, "/typed-user", "owner", 200).await,
        json!({"user": "owner"})
    );
    request(address, "/typed-user", "", 401).await;
    assert_eq!(
        request(address, "/typed-guard-user", "owner", 200).await,
        json!({"id": "owner", "active": true})
    );
    assert_eq!(
        request(address, "/typed-guard-user", "", 200).await,
        json!({"id": null, "active": false})
    );
    for (user, permitted) in [("", false), ("other", false), ("owner", true)] {
        assert_eq!(
            request(address, "/typed-guard-can", user, 200).await,
            json!({"private":permitted,"public":true,"password":false})
        );
    }
    request(address, "/typed-guard-authorize", "", 403).await;
    assert_eq!(
        request(address, "/typed-guard-authorize", "editor", 403).await["message"],
        "Only the owner can view this document."
    );
    request(address, "/typed-guard-authorize", "other", 404).await;
    request(address, "/typed-guard-authorize", "owner", 200).await;
    request(address, "/typed-wrong", "owner", 500).await;
    assert_eq!(
        request(address, "/typed-request-user", "editor", 200).await,
        json!({"user": "editor"})
    );
    assert_eq!(
        request(address, "/typed-request-user", "", 200).await,
        json!({"user": null})
    );
    request(address, "/before", "admin", 200).await;
    assert_eq!(observed.load(Ordering::Relaxed), 1);
    request(address, "/after", "", 200).await;
    assert_eq!(
        request(address, "/denied", "owner", 403).await["message"],
        "Explicit denial."
    );
    assert_eq!(
        request(address, "/unknown", "", 403).await["message"],
        "No applicable ability."
    );
    assert_eq!(
        request(address, "/status", "owner", 409).await["message"],
        "Document is locked."
    );
    request(address, "/update/99", "", 401).await;
    request(address, "/update/99", "owner", 404).await;
    let (_, denied) = tokio::join!(
        request(address, "/update/1", "owner", 200),
        request(address, "/update/1", "other", 403),
    );
    assert_eq!(denied["message"], "Only the owner may edit this document.");
    request(address, "/update/1", "editor", 200).await;
    assert_eq!(
        request(address, "/conceal/1", "owner", 404).await["message"],
        "Document is unavailable."
    );
    request(address, "/create", "owner", 200).await;
    request(address, "/controller/create/1", "owner", 200).await;
    request(address, "/controller/create/1", "other", 403).await;
    request(address, "/controller/create/99", "owner", 404).await;

    let (isolated, other, _, isolated_db) =
        start(json!({"driver":"sqlite","database":":memory:"}), false).await;
    let _ = tokio::join!(
        request(address, "/public", "", 200),
        request(isolated, "/public", "", 403)
    );
    other.abort();
    server.abort();
    isolated_db
        .statement("DROP TABLE gate_test_documents", &[])
        .await
        .unwrap();
    connection
        .statement("DROP TABLE gate_test_documents", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn authorization_over_http_with_sqlite() {
    verify(json!({"driver":"sqlite","database":":memory:"})).await;
}

#[tokio::test]
async fn authorization_over_http_with_mysql() {
    let url = std::env::var("TEST_ELOQUENT_MYSQL_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_ELOQUENT_MYSQL").is_none());
    if let Some(url) = url {
        verify(json!({"url":url})).await;
    }
}

#[tokio::test]
async fn authorization_over_http_with_postgres() {
    let url = std::env::var("TEST_AUTHORIZATION_POSTGRES_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_AUTHORIZATION_POSTGRES").is_none());
    if let Some(url) = url {
        verify(json!({"url":url})).await;
    }
}

#[tokio::test]
async fn gate_evaluated_delivers_original_arguments_and_raw_result_over_http() {
    use std::{any::TypeId, sync::Mutex};

    use openrust::{
        auth::{AuthError, access::events::GateEvaluated},
        contracts::events::{Dispatcher as _, Event, Listener},
        events::{Delivery, Dispatcher, EventContext, EventFuture, EventResult, ListenerResponse},
    };

    struct Subject(u64);
    type Trace = Arc<Mutex<Vec<String>>>;

    struct Record(Trace);
    impl Listener for Record {
        fn handle<'a>(
            &'a self,
            payload: &'a dyn Event,
            context: &'a mut EventContext<'_>,
        ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
            Box::pin(async move {
                let event = payload.downcast_ref::<GateEvaluated>().unwrap();
                let caller = event.caller.unwrap();
                assert_eq!(caller.file(), file!());
                assert!(caller.line() > 0);
                assert_eq!(event.callers(context).unwrap(), [caller]);
                let arguments = event.arguments(context).unwrap();
                assert_eq!(
                    event.argument_types,
                    [TypeId::of::<Subject>(), TypeId::of::<String>()]
                );
                assert_eq!(arguments[0].downcast_ref::<Subject>().unwrap().0, 17);
                assert_eq!(arguments[1].downcast_ref::<String>().unwrap(), "original");
                let user = event.user.as_deref().map(|user| user.get_auth_identifier());
                let identity = match user {
                    Some(AuthIdentifier::String(user)) => user,
                    None => "guest".into(),
                    _ => panic!("unexpected identity"),
                };
                let decision = event.result.as_ref().map(|result| {
                    (
                        result.allowed(),
                        result.status().map(|status| status.as_u16()),
                    )
                });
                self.0
                    .lock()
                    .unwrap()
                    .push(format!("event:{}:{identity}:{decision:?}", event.ability));
                Ok(None)
            })
        }
    }

    fn probe(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let ability = request.query(Some("ability"))?.unwrap();
            let gate = Gate::for_request(request).await?;
            let result = gate
                .inspect(
                    ability.as_str().unwrap(),
                    &[&Subject(17), &String::from("original")],
                )
                .await?;
            assert_eq!(
                gate.allow_if(|_| true).is_ok(),
                request.headers().get("x-test-user").unwrap() == "owner"
            );
            Response::json(
                StatusCode::OK,
                json!({"allowed": result.allowed(), "status": result.status().map(|status|status.as_u16())}),
            )
        })
    }

    let app = Application::configure(std::env::temp_dir())
        .with_config(|_, _| {
            Ok([
                ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                (
                    "auth".into(),
                    json!({
                        "defaults": {"guard": "test"},
                        "guards": {"test": {"driver": "event-test"}}
                    }),
                ),
            ]
            .into())
        })
        .with_routing(Routing::default().api(|| {
            Route::get("/gate-event", probe)?;
            Ok(())
        }))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let app = kernel.get_application();
    app.container()
        .make::<AuthManager>()
        .unwrap()
        .via_request("event-test", |request| {
            Box::pin(async move {
                Ok((request.headers().get("x-test-user").unwrap() == "owner")
                    .then(|| Box::new(Identity("owner")) as Box<dyn Authenticatable>))
            })
        });

    let trace: Trace = Arc::default();
    app.container()
        .make::<Dispatcher>()
        .unwrap()
        .listen(
            "GateEvaluated",
            Arc::new(Record(trace.clone())),
            Delivery::Sync,
        )
        .unwrap();
    let gate = app.container().make::<GateRegistry>().unwrap();
    gate.default_denial_response(Decision::deny_as_not_found("missing"));
    gate.before({
        let trace = trace.clone();
        move |_, ability, _| {
            trace.lock().unwrap().push(format!("before:{ability}"));
            Box::pin(async move { Ok((ability == "before").then(Decision::allow)) })
        }
    });
    gate.after({
        let trace = trace.clone();
        move |_, ability, decision, _| {
            trace.lock().unwrap().push(format!("after:{ability}"));
            Box::pin(async move {
                assert_eq!(decision.is_some(), ability == "before");
                Ok((ability == "hook")
                    .then(|| Decision::deny_with_status(StatusCode::CONFLICT, "hook")))
            })
        }
    });
    gate.define_guest("before", |_, _| {
        Box::pin(async { panic!("the before hook already decided") })
    });
    gate.define_guest("error", |_, _| {
        Box::pin(async { Err(AuthError::InvalidIdentity) })
    });

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = transport.with_state(Arc::new(kernel)).into_make_service();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    for (ability, user, response, raw) in [
        (
            "before",
            "owner",
            json!({"allowed": true,"status": null}),
            "Some((true, None))",
        ),
        (
            "hook",
            "",
            json!({"allowed": false,"status": 409}),
            "Some((false, Some(409)))",
        ),
        (
            "missing",
            "",
            json!({"allowed": false,"status": 404}),
            "None",
        ),
    ] {
        let path = format!("/gate-event?ability={ability}");
        assert_eq!(request(address, &path, user, 200).await, response);
        let identity = if user.is_empty() { "guest" } else { user };
        assert_eq!(
            std::mem::take(&mut *trace.lock().unwrap()),
            [
                format!("before:{ability}"),
                format!("after:{ability}"),
                format!("event:{ability}:{identity}:{raw}"),
            ]
        );
    }
    request(address, "/gate-event?ability=error", "", 500).await;
    assert_eq!(*trace.lock().unwrap(), ["before:error"]);
    server.abort();
}

#[test]
fn response_status_setters_preserve_decision_and_can_clear_status() {
    let allowed = Decision::allow().as_not_found();
    assert!(allowed.allowed());
    assert_eq!(allowed.status(), Some(StatusCode::NOT_FOUND));
    let denied = Decision::deny("拒绝访问").with_status(StatusCode::CONFLICT);
    assert!(denied.denied());
    assert_eq!(denied.status(), Some(StatusCode::CONFLICT));
    assert_eq!(denied.message(), "拒绝访问");
    let missing = denied.as_not_found();
    assert_eq!(missing.status(), Some(StatusCode::NOT_FOUND));
    let cleared = missing.with_status(None);
    assert_eq!(cleared.status(), None);
    assert!(cleared.denied());
    assert_eq!(cleared.message(), "拒绝访问");
}
