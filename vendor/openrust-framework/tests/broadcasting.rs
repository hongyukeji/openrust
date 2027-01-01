use std::{
    ffi::OsString,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    auth::{AuthIdentifier, AuthManager},
    broadcasting::{
        BroadcastChannel, BroadcastException, BroadcastFuture, BroadcastManager, BroadcastPayload,
        BroadcastResult, Channel, ChannelAuthorization, ChannelBindings, ChannelModels,
        ChannelOptions, ChannelParameters, PresenceChannel, PrivateChannel,
    },
    contracts::{
        auth::Authenticatable,
        broadcasting::{
            Broadcaster, ChannelHandler, Factory, ShouldBeUnique, ShouldBroadcast,
            ShouldBroadcastNow,
        },
        events::{Dispatcher as _, Event, ShouldDispatchAfterCommit},
        foundation::Application as _,
        http::Kernel as _,
    },
    database::{
        DatabaseManager, Value as DbValue,
        eloquent::{Model, ModelMetadata, ModelState},
    },
    events::{DispatchResult, Dispatcher, EventContext},
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    queue::{JobContext, QueueManager, events::UniqueJobSkipped},
    routing::{Router, RoutingError},
    support::{
        ProviderResult, ServiceProvider,
        facades::{Broadcast, Db},
    },
};
use serde_json::{Value, json};

#[path = "../src/foundation/console/stubs/broadcasting-routes.stub.rs"]
mod installed_channel_routes;

type Delivery = (Vec<String>, String, BroadcastPayload, Option<String>);

#[derive(Default)]
struct Recorder {
    delivered: Mutex<Vec<Delivery>>,
    fail_once: AtomicBool,
}

impl Broadcaster for Recorder {
    fn auth<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> BroadcastFuture<'a, BroadcastResult<Response>> {
        Box::pin(async move {
            let channel = request
                .query(Some("channel_name"))
                .ok()
                .flatten()
                .and_then(|value| value.as_str().map(str::to_owned))
                .ok_or(BroadcastException::InvalidChannel)?;
            let (channel, presence) = if let Some(name) = channel.strip_prefix("private-") {
                (name, false)
            } else if let Some(name) = channel.strip_prefix("presence-") {
                (name, true)
            } else {
                return Err(BroadcastException::AccessDenied);
            };
            let registry = Broadcast::channel_registry()?;
            let kind = if presence {
                openrust::broadcast::ChannelKind::Presence
            } else {
                openrust::broadcast::ChannelKind::Private
            };
            let previous_parameters = request.resolved_route().map(|route| route.parameters);
            let result = registry
                .authorize_request_for_kind(channel, kind, request)
                .await;
            assert_eq!(
                request.resolved_route().map(|route| route.parameters),
                previous_parameters
            );
            let (_, result) = result?;
            match (&result, presence) {
                (ChannelAuthorization::Allowed, false)
                | (
                    ChannelAuthorization::Presence(_) | ChannelAuthorization::PresenceMember(_),
                    true,
                ) => self.valid_authentication_response(request, result).await,
                _ => Err(BroadcastException::AccessDenied),
            }
        })
    }

    fn valid_authentication_response<'a>(
        &'a self,
        _: &'a mut Request,
        result: ChannelAuthorization,
    ) -> BroadcastFuture<'a, BroadcastResult<Response>> {
        Box::pin(async move {
            let response = match result {
                ChannelAuthorization::Presence(data) => json!({"member": data}),
                ChannelAuthorization::PresenceMember(member) => json!({"member": member.info()}),
                ChannelAuthorization::Allowed => json!({"authorized": true}),
                ChannelAuthorization::Denied | ChannelAuthorization::Abstain => {
                    return Err(BroadcastException::AccessDenied);
                }
            };
            Response::json(StatusCode::OK, response)
                .map_err(|source| BroadcastException::Backend(Box::new(source)))
        })
    }

    fn broadcast<'a>(
        &'a self,
        channels: &'a [BroadcastChannel],
        event: &'a str,
        payload: &'a BroadcastPayload,
        socket: Option<&'a str>,
    ) -> BroadcastFuture<'a, BroadcastResult<()>> {
        Box::pin(async move {
            if self.fail_once.swap(false, Ordering::SeqCst) {
                return Err(BroadcastException::Backend(
                    std::io::Error::other("retry").into(),
                ));
            }
            self.delivered.lock().unwrap().push((
                channels
                    .iter()
                    .map(|channel| channel.wire_name().into_owned())
                    .collect(),
                event.to_owned(),
                payload.clone(),
                socket.map(str::to_owned),
            ));
            Ok(())
        })
    }
}

#[tokio::test]
async fn broadcasting_rejects_invalid_final_configuration_in_boot_and_artisan() {
    use openrust::{foundation::BootstrapError, testing::TestApp};

    for (value, diagnostic) in [
        (json!(false), "broadcasting 必须为配置映射"),
        (Value::Null, "broadcasting 必须为配置映射"),
        (
            json!({"connections":[]}),
            "broadcasting.connections 必须为配置映射",
        ),
        (
            json!({"default":"missing-connection"}),
            "missing-connection",
        ),
        (json!({"queue_connection":"missing-queue"}), "missing-queue"),
        (
            json!({"default":"null", "connections":{"null":{"driver":"missing-driver"}}}),
            "missing-driver",
        ),
    ] {
        let application = || {
            let value = value.clone();
            TestApp::create(|builder| {
                builder.booted_sync(move |app| {
                    app.config()?.set("broadcasting", value)?;
                    Ok(())
                })
            })
            .unwrap()
        };
        let error = application()
            .boot()
            .await
            .expect_err("最终广播配置无效，应启动失败");
        assert!(
            matches!(&error, BootstrapError::Broadcast(message) if message.contains(diagnostic)),
            "{error:?}"
        );
        let worker = application()
            .artisan(["queue:work", "--once", "--sleep=0"])
            .await;
        worker.assert_exit_code(1);
        assert!(
            worker.stderr.contains("广播配置无效") && worker.stderr.contains(diagnostic),
            "{worker:?}"
        );
    }
}

#[tokio::test]
async fn broadcasting_uses_the_driver_registered_in_booted_on_the_first_http_request() {
    use openrust::{
        contracts::container::Container as _, support::facades::Route, testing::TestApp,
    };

    for initial_driver in ["null", "late"] {
        let recorder = Arc::new(Recorder::default());
        let registered = recorder.clone();
        let mut app = TestApp::create(|builder| {
            builder
                .booting(move |app| {
                    app.config()?.set(
                        "broadcasting",
                        json!({"default":"probe", "connections":{"probe":{"driver":initial_driver}}}),
                    )?;
                    Ok(())
                })
                .booted_sync(move |app| {
                    app.container()
                        .make::<BroadcastManager>()?
                        .extend("late", move |_| Ok(registered.clone()))?;
                    app.config()?
                        .set("broadcasting.connections.probe", json!({"driver":"late"}))?;
                    Ok(())
                })
                .with_route_files(Routing::default().web(|| {
                    Route::get("/broadcast-ready", || async {
                        Broadcast::on([BroadcastChannel::from("startup")])
                            .r#as("startup.ready")
                            .send_now()
                            .await?;
                        Ok::<_, HttpError>(Response::empty(StatusCode::NO_CONTENT))
                    })?;
                    Ok(())
                }))
        })
        .unwrap();

        app.boot().await.unwrap();
        assert!(recorder.delivered.lock().unwrap().is_empty());
        app.get("/broadcast-ready")
            .await
            .unwrap()
            .assert_no_content();
        assert_eq!(
            *recorder.delivered.lock().unwrap(),
            [(
                vec!["startup".into()],
                "startup.ready".into(),
                BroadcastPayload::new(),
                None
            )],
            "启动前配置为 {initial_driver}"
        );
    }
}

#[derive(Clone)]
struct Identity;
impl Authenticatable for Identity {
    fn get_auth_identifier_name(&self) -> &str {
        "id"
    }
    fn get_auth_identifier(&self) -> AuthIdentifier {
        AuthIdentifier::String("42".into())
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

#[derive(Clone, openrust::auth::Authenticatable, openrust::auth::MustVerifyEmail)]
struct VerifiedChannelMember {
    id: u64,
    email: String,
    email_verified_at: bool,
    password: Option<openrust::hash::PasswordHash>,
    remember_token: Option<openrust::auth::RememberToken>,
}

impl From<&VerifiedChannelMember> for openrust::mail::Address {
    fn from(member: &VerifiedChannelMember) -> Self {
        Self {
            address: member.email.clone(),
            name: None,
        }
    }
}

struct Register(Arc<Recorder>);
impl ServiceProvider for Register {
    fn boot<'a>(&'a mut self, app: &'a Application) -> BroadcastFuture<'a, ProviderResult> {
        Box::pin(async move {
            let recorder = self.0.clone();
            app.make::<BroadcastManager>()
                .await?
                .extend("record", move |_| Ok(recorder.clone()))?;
            let auth = app.make::<AuthManager>().await?;
            auth.via_request("header", |request| {
                Box::pin(async move {
                    let user: Option<Box<dyn Authenticatable>> =
                        match request.try_header("x-identity").ok().flatten() {
                            Some("42") => Some(Box::new(Identity)),
                            Some("verified") => Some(Box::new(VerifiedChannelMember {
                                id: 73,
                                email: "member@example.test".into(),
                                email_verified_at: true,
                                password: None,
                                remember_token: None,
                            })),
                            _ => None,
                        };
                    Ok(user)
                })
            });
            auth.via_request("empty", |_| Box::pin(async { Ok(None) }));
            let dispatcher = app.make::<Dispatcher>().await?;
            dispatcher.register_broadcast_now::<Notice<1>>();
            dispatcher.mark_after_commit::<Notice<1>>();
            dispatcher.register_broadcast::<Notice<2>>();
            #[cfg(feature = "inertia")]
            {
                dispatcher.register_broadcast_now::<LiveNotice<1>>();
                dispatcher.register_broadcast::<LiveNotice<2>>();
                dispatcher.register_broadcast::<LiveNotice<3>>();
            }
            dispatcher.register_unique_broadcast::<UniqueNotice<1>>();
            dispatcher.register_unique_broadcast::<UniqueNotice<2>>();
            dispatcher.register_unique_broadcast::<UniqueNotice<3>>();
            Ok(())
        })
    }
}

struct Notice<const MODE: u8>(bool);
impl<const MODE: u8> Event for Notice<MODE> {
    fn name(&self) -> &str {
        "notice"
    }
}
impl<const MODE: u8> ShouldBroadcast for Notice<MODE> {
    fn broadcast_on(&self) -> Vec<BroadcastChannel> {
        vec![
            BroadcastChannel::Public(Channel {
                name: "news".into(),
            }),
            BroadcastChannel::Private(PrivateChannel {
                name: "orders.42".into(),
            }),
            BroadcastChannel::Presence(PresenceChannel {
                name: "rooms.42".into(),
            }),
        ]
    }
    fn broadcast_as(&self) -> Option<&str> {
        (MODE == 2).then_some("notice.queued")
    }
    fn broadcast_data(&self) -> BroadcastPayload {
        BroadcastPayload::from_iter([("id".into(), json!(42))])
    }
    fn broadcast_when(&self) -> bool {
        self.0
    }
    fn broadcast_queue(&self) -> Option<&str> {
        Some("broadcasts")
    }
    fn broadcast_after_commit(&self) -> Option<bool> {
        Some(true)
    }
}
impl ShouldBroadcastNow for Notice<1> {}
impl ShouldDispatchAfterCommit for Notice<1> {}

#[cfg(feature = "inertia")]
struct LiveNotice<const MODE: u8>;

#[cfg(feature = "inertia")]
impl<const MODE: u8> Event for LiveNotice<MODE> {
    fn name(&self) -> &str {
        "live.notice"
    }
}

#[cfg(feature = "inertia")]
impl<const MODE: u8> ShouldBroadcast for LiveNotice<MODE> {
    fn broadcast_on(&self) -> Vec<BroadcastChannel> {
        vec!["news".into()]
    }

    fn broadcast_data(&self) -> BroadcastPayload {
        BroadcastPayload::from_iter([("revision".into(), json!(4))])
    }

    fn broadcast_props(&self) -> BroadcastResult<BroadcastPayload> {
        if MODE == 3 {
            return Err(BroadcastException::Backend(
                std::io::Error::other("模拟实时属性错误").into(),
            ));
        }
        Ok(BroadcastPayload::from_iter([(
            "account.status".into(),
            json!("ready"),
        )]))
    }

    fn broadcast_queue(&self) -> Option<&str> {
        Some("broadcasts")
    }
}

#[cfg(feature = "inertia")]
impl ShouldBroadcastNow for LiveNotice<1> {}

struct UniqueNotice<const KIND: u8>(String);

impl<const KIND: u8> Event for UniqueNotice<KIND> {
    fn name(&self) -> &str {
        "unique.notice"
    }
}

impl<const KIND: u8> ShouldBroadcast for UniqueNotice<KIND> {
    fn broadcast_on(&self) -> Vec<BroadcastChannel> {
        vec!["unique".into()]
    }
    fn broadcast_data(&self) -> BroadcastPayload {
        BroadcastPayload::from_iter([("id".into(), json!(self.0)), ("kind".into(), json!(KIND))])
    }
    fn broadcast_queue(&self) -> Option<&str> {
        Some("broadcasts")
    }
    fn should_broadcast_now(&self) -> bool {
        KIND == 3
    }
    fn broadcast_after_commit(&self) -> Option<bool> {
        Some(true)
    }
}

impl<const KIND: u8> ShouldBeUnique for UniqueNotice<KIND> {
    fn unique_id(&self) -> &str {
        &self.0
    }
    fn unique_for(&self) -> Option<u64> {
        Some(if self.0 == "expiring" { 1 } else { 60 })
    }
    fn unique_via(&self) -> Option<&str> {
        Some("event-locks")
    }
}

struct Room(ModelState);

impl Model for Room {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("channel_rooms").timestamps(None, None);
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
    fn get_route_key_name() -> &'static str {
        "slug"
    }
}

struct RoomChannel;

impl ChannelHandler for RoomChannel {
    fn join_bound<'a>(
        &'a self,
        user: &'a dyn Authenticatable,
        parameters: &'a ChannelParameters,
        models: &'a ChannelModels,
    ) -> BroadcastFuture<'a, BroadcastResult<ChannelAuthorization>> {
        Box::pin(async move {
            if let Some(value) = models.get::<String>("explicit") {
                return Ok(if value == "bound" {
                    ChannelAuthorization::Allowed
                } else {
                    ChannelAuthorization::Denied
                });
            }
            let room = models
                .get::<Room>("room")
                .expect("room argument should be bound");
            let owner = room.get_attribute_value("owner").unwrap();
            let allowed = match owner {
                Some(DbValue::Text(owner)) => {
                    user.get_auth_identifier() == AuthIdentifier::String(owner)
                }
                _ => false,
            };
            Ok(if allowed {
                ChannelAuthorization::Presence(BroadcastPayload::from_iter([(
                    "room".into(),
                    json!(parameters["room"].clone()),
                )]))
            } else {
                ChannelAuthorization::Denied
            })
        })
    }
}

fn routes(_: &Application) -> Result<Router, RoutingError> {
    let mut router = Router::new();
    router.bind("explicit", |context| {
        Box::pin(async move { Ok((context.value() == "key").then(|| "bound".to_owned())) })
    });
    router.get("/broadcast/anonymous-now", anonymous_now);
    router.get("/broadcast/anonymous", anonymous_queued);
    router.get("/broadcast/typed", typed_pending_http);
    router.get("/broadcast/channel", channel_message_http);
    router.get("/broadcast/unique/{id}", send_unique::<1>);
    router.get("/broadcast/unique-other/{id}", send_unique::<2>);
    router.get("/broadcast/unique-now/{id}", send_unique::<3>);
    router.get("/broadcast/commit/{id}", transaction_unique::<true>);
    router.get("/broadcast/rollback/{id}", transaction_unique::<false>);
    Ok(router)
}

fn custom_channel_routes(app: &Application) -> Result<Router, RoutingError> {
    let mut router = routes(app)?;
    router.group_with(openrust::routing::RouteGroup::new().middleware_name("web"), |router| {
        router.get("/custom-channel/token", |session: openrust::session::Session| async move {
            session.token()
        });
        let mut channels = openrust::broadcast::Channels::default();
        channels.via("probe");
        channels.private("custom.{id}", |openrust::routing::Params(id): openrust::routing::Params<u64>| async move { id == 42 });
        channels.private("default-channel", || async { false });
        router.post("/custom-channel/auth", channels).scope_bindings();
        Ok(())
    })?;
    Ok(router)
}

fn channel_message_http(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        openrust::broadcast::private("exports.42")
            .send_now("export.progress", json!({"percent": 75}))
            .to_others()
            .via("probe")
            .await?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}

fn typed_pending_http(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let notice = TypedBroadcastNotice {
            id: 42,
            internal: "hidden".into(),
            private: "private".into(),
        };
        assert_eq!(notice.internal, "hidden");
        assert_eq!(notice.private, "private");
        openrust::broadcast::event(notice)
            .to_others()
            .via("probe")
            .await?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}

fn anonymous_now(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Broadcast::on([
            BroadcastChannel::from("news"),
            PrivateChannel {
                name: "alerts".into(),
            }
            .into(),
        ])
        .r#as("anonymous.ready")
        .with(BroadcastPayload::from_iter([("ok".into(), json!(true))]))
        .to_others(request)
        .send_now()
        .await?;
        Broadcast::private("discarded")
            .via("null")
            .send_now()
            .await?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}

fn anonymous_queued(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Broadcast::presence("lobby").send().await?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}

fn send_unique<const KIND: u8>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = request.route("id").unwrap().to_owned();
        openrust::support::facades::Event::dispatch(UniqueNotice::<KIND>(id)).await?;
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}

fn transaction_unique<const COMMIT: bool>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = request.route("id").unwrap().to_owned();
        let database = Db::connection(None)?;
        let mut transaction = database.begin_transaction().await?;
        openrust::support::facades::Event::dispatch_in_transaction(
            UniqueNotice::<1>(id),
            &mut transaction,
        )
        .await?;
        if COMMIT {
            transaction.commit().await?;
        } else {
            transaction.roll_back(None).await?;
        }
        Ok(Response::empty(StatusCode::NO_CONTENT))
    })
}

fn channels() -> BroadcastResult<()> {
    let options = || ChannelOptions {
        guards: vec!["header".into()],
    };
    Broadcast::channel_with_options(
        "orders.{id}",
        |user: &dyn Authenticatable, parameters: &ChannelParameters| {
            Ok(
                if user.get_auth_identifier() == AuthIdentifier::String(parameters["id"].clone()) {
                    ChannelAuthorization::Allowed
                } else {
                    ChannelAuthorization::Denied
                },
            )
        },
        options(),
    )?;
    Broadcast::channel_with_options(
        "rooms.{id}",
        |_: &dyn Authenticatable, parameters: &ChannelParameters| {
            Ok(ChannelAuthorization::Presence(BroadcastPayload::from_iter(
                [("room".into(), json!(parameters["id"]))],
            )))
        },
        options(),
    )?;
    Broadcast::channel_with_bindings(
        "models.{room}",
        RoomChannel,
        ChannelOptions {
            guards: vec!["empty".into(), "header".into()],
        },
        ChannelBindings::default().model::<Room>("room"),
    )?;
    Broadcast::channel_with_bindings(
        "explicit.{explicit}",
        RoomChannel,
        options(),
        ChannelBindings::default().model::<Room>("explicit"),
    )?;
    Broadcast::channel_with_options(
        "overlap.{room}",
        |_: &dyn Authenticatable, parameters: &ChannelParameters| {
            Ok(if parameters["room"] == "deny" {
                ChannelAuthorization::Denied
            } else {
                ChannelAuthorization::Abstain
            })
        },
        options(),
    )?;
    for pattern in ["overlap.allow", "overlap.deny"] {
        Broadcast::channel_with_options(
            pattern,
            |_: &dyn Authenticatable, _: &ChannelParameters| Ok(ChannelAuthorization::Allowed),
            options(),
        )?;
    }
    Ok(())
}

fn application(recorder: Arc<Recorder>) -> Application {
    application_at(recorder, &std::env::temp_dir())
}

fn application_at(recorder: Arc<Recorder>, root: &Path) -> Application {
    application_builder(recorder, root)
        .with_route_files(Routing::new(routes))
        .with_broadcasting(channels)
        .create()
}

fn application_builder(
    recorder: Arc<Recorder>,
    root: &Path,
) -> openrust::foundation::configuration::ApplicationBuilder {
    Application::configure_at(root.to_path_buf())
        .with_config(|root, _| {
            let sqlite_file = root.join("broadcast-probe.sqlite");
            let database = if sqlite_file.is_file() { sqlite_file.to_string_lossy() } else { ":memory:".into() };
            Ok([
                ("app".into(), json!({"key": "x".repeat(32), "locale": "en"})),
                ("auth".into(), json!({"defaults":{"guard":"header"},"guards":{"header":{"driver":"header"},"empty":{"driver":"empty"}}})),
                ("database".into(), json!({"default":"broadcast","connections":{"broadcast":{"driver":"sqlite","database":database}}})),
                ("session".into(), json!({"driver":"array","lottery":[0,100]})),
                ("broadcasting".into(), json!({"default":"probe","connections":{"probe":{"driver":"record"}}})),
                ("cache".into(), json!({"default":"array","stores":{"array":{"driver":"array"},"event-locks":{"driver":"file","path":"broadcast-locks"}}})),
                ("queue".into(), json!({"default":"db","connections":{"db":{"driver":"database","queue":"default","table":"jobs","retry_after":30}}})),
            ].into())
        })
        .with_providers(vec![Box::new(Register(recorder))])
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

#[derive(serde::Deserialize)]
struct ChannelSettings {
    locale: String,
}

impl openrust::config::ConfigSection for ChannelSettings {
    const KEY: &'static str = "app";
}

struct ChannelProof(bool);

#[derive(Clone)]
struct ChannelRouteRoom(u64);

static CHANNEL_MODEL_LOOKUPS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

impl openrust::routing::RouteModel for ChannelRouteRoom {
    const PARAMETER: &'static str = "room";
    type Key = u64;

    async fn find(key: Self::Key) -> Result<Option<Self>, HttpError> {
        CHANNEL_MODEL_LOOKUPS.fetch_add(1, Ordering::SeqCst);
        Ok((key == 42).then_some(Self(key)))
    }
}

struct ChannelBodyProof {
    room: u64,
    proof: String,
}

impl openrust::http::FromRequest for ChannelBodyProof {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        let room = request.route_as::<u64>("room")?;
        let body = request.json_as::<Value>().await?;
        let proof = body["proof"].as_str().unwrap_or_default().to_owned();
        Ok(Self { room, proof })
    }
}

#[openrust::query]
struct ChannelQuery {
    proof: String,
}

impl openrust::http::FromRequestParts for ChannelProof {
    async fn from_request_parts(
        parts: &mut openrust::http::RequestParts,
    ) -> Result<Self, HttpError> {
        Ok(Self(
            parts
                .headers
                .get("x-channel-proof")
                .is_some_and(|value| value == "accepted"),
        ))
    }
}

fn typed_channels(channels: &mut openrust::broadcast::Channels) {
    channels.via("probe");
    channels.private(
        "verified",
        |member: openrust::auth::Authenticated<VerifiedChannelMember>,
         verification: openrust::auth::EmailVerification<VerifiedChannelMember>| async move {
            verification.send_link(&member).await?;
            Ok(member.id == 73 && member.email_verified_at)
        },
    );
    #[cfg(feature = "inertia")]
    channels.private(
        "inertia",
        |inertia: openrust::inertia::Inertia, request: Request| async move {
            inertia.config().current_version() == "channel-assets" && request.inertia().is_some()
        },
    );
    channels.private(
        "model.{room}",
        |room: openrust::routing::Bound<ChannelRouteRoom>, request: Request| async move {
            let lookups = CHANNEL_MODEL_LOOKUPS.load(Ordering::SeqCst);
            let resolved = request.model::<ChannelRouteRoom>("room").await?;
            assert_eq!(CHANNEL_MODEL_LOOKUPS.load(Ordering::SeqCst), lookups);
            Ok(room.0.0 == 42 && resolved.0 == room.0.0 && request.route("room") == Some("42"))
        },
    );
    channels.private(
        "many.{id}",
        |first: ChannelProof,
         _: ChannelProof,
         _: ChannelProof,
         _: ChannelProof,
         _: ChannelProof,
         _: ChannelProof,
         _: ChannelProof,
         _: ChannelProof,
         _: ChannelProof,
         _: ChannelProof,
         _: ChannelProof,
         _: ChannelProof,
         _: ChannelProof,
         _: ChannelProof,
         last: ChannelProof,
         request: Request| async move { first.0 && last.0 && request.route("id") == Some("42") },
    );
    channels.private(
        "custom-body.{room}",
        |room: openrust::routing::Bound<ChannelRouteRoom>, body: ChannelBodyProof| async move {
            body.room == room.0.0 && body.proof == "trusted"
        },
    );
    channels.private(
        "query",
        |query: openrust::validation::Query<ChannelQuery>| async move { query.proof == "trusted" },
    );
    channels.private(
        "session.{id}",
        |openrust::routing::Params(id): openrust::routing::Params<u64>,
         session: openrust::session::Session,
         identity: openrust::auth::Authenticated<Identity>,
         proof: ChannelProof| async move {
            if id != 42 || identity.get_auth_identifier().to_string() != "42" || !proof.0 {
                return Ok(false);
            }
            session.try_put("authorized_channel", id)?;
            Ok(session.try_get::<u64>("authorized_channel")? == Some(id))
        },
    );
    channels.private(
        "session-read",
        |session: openrust::session::Session,
         auth: openrust::auth::guard::Auth<Identity>,
         openrust::http::Json(body): openrust::http::Json<Value>| async move {
            Ok(auth
                .identifier()
                .await?
                .is_some_and(|id| id.to_string() == "42")
                && session.try_get::<u64>("authorized_channel")? == Some(42)
                && body["proof"] == "trusted")
        },
    );
    channels.private("request.{id}", |request: Request| async move {
        Ok(request.route_as::<u64>("id")? == 42
            && request.route("id") == Some("42")
            && request.try_header("x-identity")? == Some("42"))
    });
    channels.private(
        "body.{id}",
        |openrust::routing::Params(id): openrust::routing::Params<u64>,
         openrust::http::Json(body): openrust::http::Json<Value>| async move {
            id == 42 && body["proof"] == "trusted"
        },
    );
    channels.private(
        "configured.{id}",
        |openrust::routing::Params(id): openrust::routing::Params<u64>,
         manager: openrust::container::Inject<BroadcastManager>,
         config: openrust::config::Section<ChannelSettings>| async move {
            id == 42 && config.locale == "en" && manager.connection(Some("probe")).is_ok()
        },
    );
    channels.private(
        "injected.{id}",
        |openrust::routing::Params(id): openrust::routing::Params<u64>,
         manager: openrust::container::Inject<BroadcastManager>| async move {
            id == 42 && manager.connection(Some("probe")).is_ok()
        },
    );
    channels.private(
        "injected-only",
        |manager: openrust::container::Inject<BroadcastManager>| async move {
            manager.connection(Some("probe")).is_ok()
        },
    );
    channels.private(
        "numeric.{1}",
        |openrust::routing::Params(id): openrust::routing::Params<u64>| async move { id == 42 },
    );
    channels.private(
        "shared.{id}",
        |openrust::routing::Params(id): openrust::routing::Params<u64>| async move { id == 7 },
    );
    channels.presence(
        "shared.{id}",
        |openrust::routing::Params(id): openrust::routing::Params<u64>| async move {
            Ok(Some(openrust::broadcast::Member::new(
                id.to_string(),
                json!({"name":"Member"}),
            )?))
        },
    );
    installed_channel_routes::routes(channels);
    channels.presence(
        "typed-room.{id}",
        |openrust::routing::Params(id): openrust::routing::Params<u64>| async move {
            if id == 0 {
                return Ok(None);
            }
            Ok(Some(openrust::broadcast::Member::new(
                id.to_string(),
                json!({"name":"Member"}),
            )?))
        },
    );
    channels.private("typed.{z}.{a}", |openrust::routing::Params((first, second)): openrust::routing::Params<(u64, u64)>| async move { first == 42 && second == 7 });
    channels.private(
        "result.{id}",
        |openrust::routing::Params(id): openrust::routing::Params<u64>| async move {
            if id == 0 {
                return Err(openrust::abort(422));
            }
            Ok(id == 42)
        },
    );
    channels.private("failure", || async {
        Err(openrust::fail("频道授权失败"))
    });
}

#[test]
fn typed_channel_registration_rejects_invalid_and_duplicate_patterns() {
    use openrust::broadcast::Channels;
    for pattern in [
        "",
        "room.",
        ".room",
        "room..other",
        "room.{x}.{x}",
        "room.{}",
        "room.{a-b}",
        "room.pre{id}",
        "room.{id}suffix",
        "room.bad space",
    ] {
        assert!(
            std::panic::catch_unwind(|| {
                Channels::default().private(pattern, || async { true });
            })
            .is_err(),
            "{pattern}"
        );
    }
    assert!(
        std::panic::catch_unwind(|| {
            Channels::default()
                .private("room", || async { true })
                .private("room", || async { false });
        })
        .is_err()
    );
}

#[tokio::test]
async fn typed_channel_routes_register_the_installed_example_and_ordered_parameters() {
    let root = tempfile::tempdir().unwrap();
    let builder = application_builder(Arc::default(), root.path());
    #[cfg(feature = "inertia")]
    let builder = builder.with_middleware(|middleware, _| {
        struct ChannelPages;
        impl openrust::inertia::Middleware for ChannelPages {
            fn version(&self) -> Option<String> {
                Some("channel-assets".into())
            }
        }
        middleware.web(|web| {
            web.append(openrust::inertia::middleware(ChannelPages));
        });
    });
    let mut app = builder
        .with_route_files(Routing::new(custom_channel_routes).channels(typed_channels))
        .create();
    app.boot().await.unwrap();
    app.config()
        .unwrap()
        .set("broadcasting.default", json!("null"))
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = axum::Router::new()
        .fallback(transport)
        .with_state(Arc::new(kernel));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let token_response = client
        .get(format!("http://{address}/custom-channel/token"))
        .send()
        .await
        .unwrap();
    assert_eq!(token_response.status().as_u16(), 200);
    let custom_cookies = token_response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok()?.split(';').next())
        .collect::<Vec<_>>()
        .join("; ");
    let token = token_response.text().await.unwrap();
    for (channel, expected) in [
        ("private-custom.42", 200),
        ("private-custom.7", 403),
        ("private-default-channel", 403),
    ] {
        let response = client
            .post(format!(
                "http://{address}/custom-channel/auth?channel_name={channel}"
            ))
            .header("Accept", "application/json")
            .header("x-identity", "42")
            .header("Cookie", &custom_cookies)
            .header("x-csrf-token", &token)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), expected, "{channel}");
    }
    let get = client
        .get(format!(
            "http://{address}/broadcasting/auth?channel_name=private-default-channel"
        ))
        .header("Accept", "application/json")
        .send()
        .await
        .unwrap();
    assert_eq!(get.status().as_u16(), 405);
    let denied = client
        .post(format!(
            "http://{address}/broadcasting/auth?channel_name=private-default-channel"
        ))
        .header("Accept", "application/json")
        .header("x-identity", "42")
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status().as_u16(), 403);
    let (custom, default) = tokio::join!(
        client
            .post(format!(
                "http://{address}/custom-channel/auth?channel_name=private-default-channel"
            ))
            .header("x-identity", "42")
            .header("Cookie", &custom_cookies)
            .header("x-csrf-token", &token)
            .send(),
        client
            .post(format!(
                "http://{address}/broadcasting/auth?channel_name=private-default-channel"
            ))
            .header("x-csrf-token", &token)
            .header("Cookie", &custom_cookies)
            .header("x-identity", "42")
            .send(),
    );
    assert_eq!(custom.unwrap().status().as_u16(), 403);
    assert_eq!(default.unwrap().status().as_u16(), 200);
    let response = client
        .post(format!(
            "http://{address}/broadcasting/auth?channel_name=private-session.42"
        ))
        .header("x-csrf-token", &token)
        .header("Cookie", &custom_cookies)
        .header("Accept", "application/json")
        .header("x-identity", "42")
        .header("x-channel-proof", "accepted")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 200);
    for (proof, expected) in [("accepted", 200), ("other", 403)] {
        let response = client
            .post(format!(
                "http://{address}/broadcasting/auth?channel_name=private-many.42"
            ))
            .header("x-csrf-token", &token)
            .header("Cookie", &custom_cookies)
            .header("Accept", "application/json")
            .header("x-identity", "42")
            .header("x-channel-proof", proof)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), expected);
    }
    let cookies = response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok()?.split(';').next())
        .collect::<Vec<_>>()
        .join("; ");
    assert!(!cookies.is_empty());
    let fresh = client
        .get(format!("http://{address}/custom-channel/token"))
        .send()
        .await
        .unwrap();
    let fresh_cookies = fresh
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok()?.split(';').next())
        .collect::<Vec<_>>()
        .join("; ");
    let fresh_token = fresh.text().await.unwrap();
    for (cookie, csrf, proof, expected) in [
        (&cookies[..], &token[..], "trusted", 200),
        (&fresh_cookies[..], &fresh_token[..], "trusted", 403),
        (&cookies[..], &token[..], "other", 403),
    ] {
        let response = client
            .post(format!(
                "http://{address}/broadcasting/auth?channel_name=private-session-read"
            ))
            .header("x-csrf-token", csrf)
            .header("Accept", "application/json")
            .header("x-identity", "42")
            .header("Cookie", cookie)
            .json(&json!({"proof": proof}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), expected);
    }
    for (channel, identity, expected) in [
        ("private-default-channel", "42", 200),
        ("private-example-channel", "42", 403),
        ("private-default-channel", "anonymous", 403),
        ("private-custom.42", "42", 403),
        ("private-verified", "verified", 200),
        ("private-verified", "anonymous", 403),
        #[cfg(feature = "inertia")]
        ("private-inertia", "42", 200),
        #[cfg(feature = "inertia")]
        ("private-inertia", "anonymous", 403),
        ("private-numeric.42", "42", 200),
        ("private-numeric.7", "42", 403),
        ("private-injected.42", "42", 200),
        ("private-injected.7", "42", 403),
        ("private-injected.bad", "42", 404),
        ("private-injected-only", "42", 200),
        ("private-configured.42", "42", 200),
        ("private-configured.7", "42", 403),
        ("private-request.42", "42", 200),
        ("private-request.7", "42", 403),
        ("private-request.bad", "42", 404),
        ("private-request.42", "anonymous", 403),
        ("private-model.42", "42", 200),
        ("private-model.7", "42", 404),
        ("private-model.bad", "42", 404),
        ("private-session.42", "42", 403),
        ("private-session.42", "anonymous", 403),
        ("private-query&proof=trusted", "42", 200),
        ("private-query&proof=other", "42", 403),
        ("private-shared.7", "42", 200),
        ("private-shared.42", "42", 403),
        ("presence-shared.42", "42", 200),
        ("presence-shared.7", "42", 403),
        ("presence-typed-room.42", "42", 200),
        ("presence-typed-room.7", "42", 403),
        ("presence-typed-room.0", "42", 403),
        ("presence-typed-room.42", "anonymous", 403),
        ("private-typed.42.7", "42", 200),
        ("private-typed.7.42", "42", 403),
        ("private-typed.bad.7", "42", 404),
        ("private-result.42", "42", 200),
        ("private-result.7", "42", 403),
        ("private-result.0", "42", 422),
        ("private-failure", "42", 500),
    ] {
        let response = client
            .post(format!(
                "http://{address}/broadcasting/auth?channel_name={channel}"
            ))
            .header("x-csrf-token", &token)
            .header("Cookie", &custom_cookies)
            .header("Accept", "application/json")
            .header("x-identity", identity)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), expected, "{channel} {identity}");
        assert_eq!(
            response.headers().get("cache-control").unwrap(),
            "no-store, private"
        );
    }
    for (channel, proof, expected) in [
        ("private-body.42", "trusted", 200),
        ("private-body.7", "trusted", 403),
        ("private-body.42", "unknown", 403),
        ("private-custom-body.42", "trusted", 200),
        ("private-custom-body.42", "unknown", 403),
        ("private-custom-body.7", "trusted", 404),
    ] {
        let response = client
            .post(format!(
                "http://{address}/broadcasting/auth?channel_name={channel}"
            ))
            .header("x-csrf-token", &token)
            .header("Cookie", &custom_cookies)
            .header("Accept", "application/json")
            .header("x-identity", "42")
            .json(&json!({"proof": proof}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), expected, "{channel} {proof}");
    }
    let response = client
        .post(format!(
            "http://{address}/broadcasting/auth?channel_name=private-body.42"
        ))
        .header("x-csrf-token", &token)
        .header("Cookie", &custom_cookies)
        .header("Accept", "application/json")
        .header("x-identity", "42")
        .body("proof=trusted")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 415);
    server.abort();
    let app = application_builder(Arc::default(), root.path())
        .with_route_files(Routing::new(routes).channels(typed_channels))
        .create();
    assert_eq!(
        app.handle_command(&["channel:list".into()]).await.unwrap(),
        0
    );
}

#[tokio::test]
async fn custom_channel_route_uses_its_registry_without_a_default_registration() {
    use openrust::testing::{MakesHttpRequests, TestApp};

    let root = tempfile::tempdir().unwrap();
    let app = TestApp::create(|_| {
        application_builder(Arc::default(), root.path())
            .with_route_files(Routing::new(custom_channel_routes))
    })
    .unwrap();
    let app = app.app();
    let response = MakesHttpRequests::get(app, "/custom-channel/token")
        .send()
        .await
        .unwrap();
    let token = response.text();
    app.post("/custom-channel/auth?channel_name=private-custom.42")
        .with_cookies_from(&response)
        .header("x-csrf-token", &token)
        .header("x-identity", "42")
        .send()
        .await
        .unwrap()
        .assert_ok();
    MakesHttpRequests::get(app, "/broadcasting/auth?channel_name=private-custom.42")
        .send()
        .await
        .unwrap()
        .assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn actual_channel_requests_use_guard_rules_and_presence_payloads() {
    let mut app = application(Arc::default());
    app.boot().await.unwrap();
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.get_schema_builder()
        .create("channel_rooms", |table| {
            table.id();
            table.string("slug", 100).unique();
            table.string("owner", 100);
        })
        .await
        .unwrap();
    db.statement(
        "insert into channel_rooms (slug, owner) values ('lobby', '42'), ('other', '99')",
        &[],
    )
    .await
    .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    for (method, channel, identity, status, expected) in [
        (
            "GET",
            "private-orders.42",
            "42",
            200,
            json!({"authorized": true}),
        ),
        (
            "POST",
            "presence-rooms.42",
            "42",
            200,
            json!({"member":{"room":"42"}}),
        ),
        ("GET", "private-orders.43", "42", 403, Value::Null),
        ("POST", "private-orders.42", "anonymous", 403, Value::Null),
        ("GET", "orders.42", "42", 403, Value::Null),
        ("GET", "private-missing.42", "42", 403, Value::Null),
        ("PUT", "private-orders.42", "42", 405, Value::Null),
        (
            "POST",
            "presence-models.lobby",
            "42",
            200,
            json!({"member":{"room":"lobby"}}),
        ),
        ("GET", "presence-models.other", "42", 403, Value::Null),
        ("GET", "presence-models.missing", "42", 403, Value::Null),
        (
            "GET",
            "presence-models.lobby",
            "anonymous",
            403,
            Value::Null,
        ),
        (
            "GET",
            "private-explicit.key",
            "42",
            200,
            json!({"authorized":true}),
        ),
        ("GET", "private-explicit.missing", "42", 404, Value::Null),
        (
            "GET",
            "private-overlap.allow",
            "42",
            200,
            json!({"authorized":true}),
        ),
        ("GET", "private-overlap.deny", "42", 403, Value::Null),
    ] {
        let response = client
            .request(
                method.parse().unwrap(),
                format!("http://{address}/broadcasting/auth?channel_name={channel}"),
            )
            .header("Accept", "application/json")
            .header("x-identity", identity)
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.status().as_u16(),
            status,
            "{method} {channel} {identity}"
        );
        if status == 200 {
            assert_eq!(response.json::<Value>().await.unwrap(), expected);
        }
    }
    server.abort();
    let status = application(Arc::default())
        .handle_command(&["channel:list".into()])
        .await
        .unwrap();
    assert_eq!(status, 0);
}

#[derive(openrust::event::Event)]
#[event(broadcast(
    immediately,
    public = "news",
    private = "orders.{id}",
    presence = "rooms.{id}",
    name = "order.updated"
))]
struct TypedBroadcastNotice {
    #[event(rename = "order_id")]
    pub id: u64,
    #[event(skip)]
    pub internal: String,
    private: String,
}

#[derive(openrust::event::Event)]
#[event(broadcast)]
struct TypedQueuedNotice {
    pub id: u64,
}

#[derive(openrust::event::Event)]
#[event(broadcast(immediately))]
struct ConditionalNotice {
    pub id: u64,
    enabled: bool,
    destinations: bool,
    invalid_payload: bool,
}

impl openrust::broadcast::Broadcast for ConditionalNotice {
    fn broadcast_when(&self) -> bool {
        self.enabled
    }

    fn broadcast_on(&self) -> openrust::Result<Vec<openrust::broadcast::Channel>> {
        if self.destinations {
            Ok(vec![openrust::broadcast::Channel::public("news")?])
        } else {
            Ok(Vec::new())
        }
    }

    fn broadcast_with(&self) -> openrust::Result<Value> {
        if self.invalid_payload {
            Ok(json!([self.id]))
        } else {
            Ok(json!({"id": self.id}))
        }
    }
}

#[tokio::test]
async fn caught_dispatch_errors_never_schedule_broadcasts_or_listeners_at_commit() {
    use openrust::event::{Dispatcher, Event};

    let recorder = Arc::new(Recorder::default());
    let root = tempfile::tempdir().unwrap();
    let mut app = application_at(recorder.clone(), root.path());
    app.boot().await.unwrap();
    for (key, driver) in [
        ("BROADCAST_TEST_MYSQL_URL", "mysql"),
        ("BROADCAST_TEST_POSTGRES_URL", "pgsql"),
    ] {
        if let Ok(url) = std::env::var(key) {
            app.config()
                .unwrap()
                .set(
                    "database.connections.broadcast",
                    json!({"driver":driver, "url":url}),
                )
                .unwrap();
            break;
        }
    }
    app.scope(async {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut dispatcher = Dispatcher::current().unwrap();
        // 先注册普通监听器，确保即时失败不会留下已经登记的提交回调。
        dispatcher.listen({
            let calls = calls.clone();
            let recorder = recorder.clone();
            move |event: Event<ConditionalNotice>| {
                let calls = calls.clone();
                let recorder = recorder.clone();
                async move {
                    let count = recorder.delivered.lock().unwrap().len();
                    calls.lock().unwrap().push((event.id, count));
                }
            }
        });
        dispatcher.listen_at_dispatch(|event: Event<ConditionalNotice>| async move {
            if event.id == 1 {
                return Err(openrust::fail("rejected before commit"));
            }
            Ok(())
        });
        let notice = |id| ConditionalNotice {
            id,
            enabled: true,
            destinations: true,
            invalid_payload: false,
        };
        let mut tx = Db::begin_transaction().await.unwrap();
        tx.scope(async |_| {
            let error = notice(1).dispatch().await.unwrap_err();
            assert!(
                error
                    .chain()
                    .any(|e| e.to_string().contains("rejected before commit"))
            );
            notice(2).dispatch().await.unwrap();
            Ok(())
        })
        .await
        .unwrap();
        tx.begin_transaction().await.unwrap();
        tx.scope(async |_| {
            notice(3).dispatch().await.unwrap();
            Ok(())
        })
        .await
        .unwrap();
        tx.roll_back(Some(1)).await.unwrap();
        assert!(recorder.delivered.lock().unwrap().is_empty());
        assert!(calls.lock().unwrap().is_empty());
        tx.commit().await.unwrap();
        assert_eq!(*calls.lock().unwrap(), [(2, 1)]);
        let messages = recorder.delivered.lock().unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(
            messages[0].2,
            BroadcastPayload::from_iter([("id".into(), json!(2))])
        );
    })
    .await;
}

#[tokio::test]
async fn typed_broadcast_conditions_and_failures_preserve_listener_order() {
    let recorder = Arc::new(Recorder::default());
    let root = tempfile::tempdir().unwrap();
    let mut app = application_at(recorder.clone(), root.path());
    app.boot().await.unwrap();
    app.scope(async {
        let received = Arc::new(Mutex::new(Vec::new()));
        openrust::event::Dispatcher::current().unwrap().listen({
            let received = received.clone();
            move |event: openrust::event::Event<ConditionalNotice>| {
                let received = received.clone();
                async move {
                    received.lock().unwrap().push(event.id);
                    if event.id == 5 {
                        return Err(openrust::fail("listener rejected notice"));
                    }
                    Ok(())
                }
            }
        });
        let fake = openrust::broadcast::fake();
        for (id, enabled, destinations) in [(1, false, true), (2, true, false), (3, true, true)] {
            ConditionalNotice {
                id,
                enabled,
                destinations,
                invalid_payload: false,
            }
            .dispatch()
            .await
            .unwrap();
        }
        fake.assert_broadcasted_times::<ConditionalNotice>(1);
        assert_eq!(*received.lock().unwrap(), [1, 2, 3]);
        assert!(
            ConditionalNotice {
                id: 4,
                enabled: true,
                destinations: true,
                invalid_payload: true
            }
            .dispatch()
            .await
            .is_err()
        );
        fake.assert_broadcasted_times::<ConditionalNotice>(1);
        drop(fake);
        recorder.fail_once.store(true, Ordering::SeqCst);
        let error = ConditionalNotice {
            id: 5,
            enabled: true,
            destinations: true,
            invalid_payload: false,
        }
        .dispatch()
        .await
        .unwrap_err();
        let messages: Vec<_> = error.chain().map(ToString::to_string).collect();
        assert!(
            messages.iter().any(|message| message.contains("retry")),
            "{messages:?}"
        );
        assert!(
            !messages
                .iter()
                .any(|message| message == "event listener failed"),
            "{messages:?}"
        );
        assert_eq!(*received.lock().unwrap(), [1, 2, 3]);
        assert!(
            ConditionalNotice {
                id: 5,
                enabled: true,
                destinations: true,
                invalid_payload: false
            }
            .dispatch()
            .await
            .is_err()
        );
        assert_eq!(*received.lock().unwrap(), [1, 2, 3, 5]);
        assert_eq!(recorder.delivered.lock().unwrap().len(), 1);
    })
    .await;
}

#[openrust::model::model(table = "channel_rooms", route_key = "slug")]
struct ChannelRoom {
    id: i64,
    slug: String,
    owner: String,
}

#[derive(openrust::event::Event)]
#[event(broadcast(immediately, private = "rooms.{room}", public = "updates.{id}"))]
struct ModelChannelNotice {
    room: ChannelRoom,
    pub id: i64,
}

#[tokio::test]
async fn typed_channel_placeholder_uses_model_route_key() {
    let recorder = Arc::new(Recorder::default());
    let root = tempfile::tempdir().unwrap();
    let mut app = application_at(recorder.clone(), root.path());
    app.boot().await.unwrap();
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.get_schema_builder()
        .create("channel_rooms", |table| {
            table.id();
            table.string("slug", 100);
            table.string("owner", 100);
        })
        .await
        .unwrap();
    db.statement(
        "insert into channel_rooms (slug, owner) values ('lobby', '42')",
        &[],
    )
    .await
    .unwrap();
    app.scope(async {
        let room = ChannelRoom::find_or_fail(1).await.unwrap();
        ModelChannelNotice { room, id: 12 }
            .dispatch()
            .await
            .unwrap();
    })
    .await;
    let records = recorder.delivered.lock().unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].0, ["private-rooms.lobby", "updates.12"]);
    assert_eq!(
        records[0].2,
        BroadcastPayload::from_iter([("id".into(), json!(12))])
    );
}

impl openrust::broadcast::Broadcast for TypedQueuedNotice {
    fn broadcast_on(&self) -> openrust::Result<Vec<openrust::broadcast::Channel>> {
        Ok(vec![openrust::broadcast::Channel::private(format!(
            "orders.{}",
            self.id
        ))?])
    }
}

#[tokio::test]
async fn typed_broadcast_derive_uses_actual_broadcaster_and_queue() {
    let recorder = Arc::new(Recorder::default());
    let root = tempfile::tempdir().unwrap();
    let mut app = application_at(recorder.clone(), root.path());
    app.boot().await.unwrap();
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    create_jobs(&db).await;
    app.scope(async {
        let mut tx = Db::begin_transaction().await.unwrap();
        tx.scope_boxed(|_| {
            Box::pin(async {
                TypedBroadcastNotice {
                    id: 42,
                    internal: "hidden".into(),
                    private: "private".into(),
                }
                .dispatch()
                .await
                .unwrap();
                Ok(())
            })
        })
        .await
        .unwrap();
        assert!(recorder.delivered.lock().unwrap().is_empty());
        tx.roll_back(None).await.unwrap();
        let mut tx = Db::begin_transaction().await.unwrap();
        tx.scope_boxed(|_| {
            Box::pin(async {
                TypedBroadcastNotice {
                    id: 42,
                    internal: "hidden".into(),
                    private: "private".into(),
                }
                .dispatch()
                .await
                .unwrap();
                Ok(())
            })
        })
        .await
        .unwrap();
        assert!(recorder.delivered.lock().unwrap().is_empty());
        tx.commit().await.unwrap();
        TypedQueuedNotice { id: 43 }.dispatch().await.unwrap();
    })
    .await;
    let queue = app
        .make::<QueueManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    assert_eq!(queue.size(Some("default")).await.unwrap(), 1);
    assert_eq!(
        app.handle_command(&[
            "queue:work".into(),
            "--once".into(),
            "--queue=default".into()
        ])
        .await
        .unwrap(),
        0
    );
    let deliveries = recorder.delivered.lock().unwrap();
    assert_eq!(deliveries.len(), 2);
    assert_eq!(
        deliveries[0].0,
        ["news", "private-orders.42", "presence-rooms.42"]
    );
    assert_eq!(deliveries[0].1, "order.updated");
    assert_eq!(
        deliveries[0].2,
        BroadcastPayload::from_iter([("order_id".into(), json!(42))])
    );
    assert_eq!(deliveries[1].0, ["private-orders.43"]);
    assert_eq!(deliveries[1].1, "TypedQueuedNotice");
    assert_eq!(
        deliveries[1].2,
        BroadcastPayload::from_iter([("id".into(), json!(43))])
    );
}

#[tokio::test]
async fn typed_pending_broadcast_uses_socket_and_queue_options() {
    let recorder = Arc::new(Recorder::default());
    let root = tempfile::tempdir().unwrap();
    let mut app = application_at(recorder.clone(), root.path());
    app.boot().await.unwrap();
    let config = app.config().unwrap();
    config
        .set("broadcasting.queue_connection", json!("db"))
        .unwrap();
    config
        .set("broadcasting.queue", json!("configured"))
        .unwrap();
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    create_jobs(&db).await;
    app.scope(async {
        drop(openrust::broadcast::event(TypedQueuedNotice { id: 1 }));
        assert!(
            openrust::broadcast::event(TypedQueuedNotice { id: 2 })
                .except_socket("invalid")
                .await
                .is_err()
        );
        openrust::broadcast::event(TypedQueuedNotice { id: 3 })
            .except_socket("12.34")
            .await
            .unwrap();
        openrust::broadcast::event(TypedQueuedNotice { id: 4 })
            .except_socket("56.78")
            .via("probe")
            .on_connection("db")
            .on_queue("explicit")
            .await
            .unwrap();
    })
    .await;
    let queue = app
        .make::<QueueManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    assert_eq!(queue.size(Some("configured")).await.unwrap(), 1);
    assert_eq!(queue.size(Some("explicit")).await.unwrap(), 1);
    assert_eq!(queue.size(Some("default")).await.unwrap(), 0);
    for name in ["configured", "explicit"] {
        let mut job = queue.pop(Some(name)).await.unwrap().unwrap();
        check_broadcast_job(job.payload(), std::any::type_name::<TypedQueuedNotice>());
        job.fire(&mut JobContext::default()).await.unwrap();
        job.delete().await.unwrap();
    }
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    let client = reqwest::Client::new();
    for (socket, status) in [("invalid", 400), ("123.456", 204)] {
        let response = client
            .get(format!("http://{address}/broadcast/typed"))
            .header("X-Socket-ID", socket)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), status);
    }
    server.abort();
    let deliveries = recorder.delivered.lock().unwrap();
    assert_eq!(deliveries.len(), 3);
    assert_eq!(deliveries[0].3.as_deref(), Some("12.34"));
    assert_eq!(deliveries[1].3.as_deref(), Some("56.78"));
    assert_eq!(deliveries[2].3.as_deref(), Some("123.456"));
}

#[tokio::test]
async fn typed_event_fake_intercepts_broadcast_before_delivery() {
    let recorder = Arc::new(Recorder::default());
    let root = tempfile::tempdir().unwrap();
    let mut app = application_at(recorder.clone(), root.path());
    app.boot().await.unwrap();
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    create_jobs(&db).await;
    app.scope(async {
        let fake = openrust::event::fake();
        openrust::broadcast::event(TypedBroadcastNotice {
            id: 42,
            internal: "hidden".into(),
            private: "private".into(),
        })
        .except_socket("12.34")
        .await
        .unwrap();
        TypedQueuedNotice { id: 43 }.dispatch_background().unwrap();
        fake.assert_dispatched_where::<TypedBroadcastNotice>(|notice| notice.id == 42)
            .assert_dispatched_where::<TypedQueuedNotice>(|notice| notice.id == 43);
        assert!(recorder.delivered.lock().unwrap().is_empty());
    })
    .await;
    let queue = app
        .make::<QueueManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    assert_eq!(queue.size(Some("default")).await.unwrap(), 0);
}

#[tokio::test]
async fn typed_broadcast_fake_records_delivery_without_queueing_or_publishing() {
    let recorder = Arc::new(Recorder::default());
    let root = tempfile::tempdir().unwrap();
    let mut app = application_at(recorder.clone(), root.path());
    app.boot().await.unwrap();
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    create_jobs(&db).await;
    app.scope(async {
        use openrust::broadcast;
        let received = Arc::new(Mutex::new(Vec::new()));
        openrust::event::Dispatcher::current().unwrap().listen({
            let received = received.clone();
            move |event: openrust::event::Event<TypedQueuedNotice>| {
                let received = received.clone();
                async move {
                    received.lock().unwrap().push(event.id);
                }
            }
        });
        let fake = broadcast::fake();
        broadcast::event(TypedBroadcastNotice {
            id: 42,
            internal: "hidden".into(),
            private: "private".into(),
        })
        .except_socket("12.34")
        .await
        .unwrap();
        fake.assert_broadcasted_where::<TypedBroadcastNotice>(|delivery| {
            delivery.channels == ["news", "private-orders.42", "presence-rooms.42"]
                && delivery.payload == json!({"order_id": 42})
                && delivery.socket.as_deref() == Some("12.34")
                && delivery.connection == "probe"
                && !delivery.queued
        });
        assert_eq!(fake.broadcast_named("order.updated").len(), 1);
        let mut rollback = Db::begin_transaction().await.unwrap();
        rollback
            .scope_boxed(|_| {
                Box::pin(async {
                    TypedQueuedNotice { id: 40 }.dispatch().await.unwrap();
                    Ok(())
                })
            })
            .await
            .unwrap();
        rollback.roll_back(None).await.unwrap();
        fake.assert_not_broadcasted::<TypedQueuedNotice>();
        let mut tx = Db::begin_transaction().await.unwrap();
        tx.scope_boxed(|_| {
            Box::pin(async {
                TypedQueuedNotice { id: 43 }.dispatch().await.unwrap();
                Ok(())
            })
        })
        .await
        .unwrap();
        fake.assert_not_broadcasted::<TypedQueuedNotice>();
        tx.commit().await.unwrap();
        fake.assert_broadcasted::<TypedQueuedNotice>()
            .assert_broadcasted_where::<TypedQueuedNotice>(|delivery| delivery.queued);
        assert!(
            broadcast::event(TypedQueuedNotice { id: 44 })
                .via("missing")
                .await
                .is_err()
        );
        assert!(
            broadcast::event(TypedQueuedNotice { id: 44 })
                .on_connection("missing")
                .await
                .is_err()
        );
        fake.assert_broadcasted_times::<TypedQueuedNotice>(1);
        let event_fake = openrust::event::fake();
        TypedQueuedNotice { id: 45 }.dispatch().await.unwrap();
        event_fake.assert_dispatched::<TypedQueuedNotice>();
        fake.assert_broadcasted_times::<TypedQueuedNotice>(1);
        drop(event_fake);
        let nested = broadcast::fake();
        TypedQueuedNotice { id: 46 }.dispatch().await.unwrap();
        nested.assert_broadcasted_times::<TypedQueuedNotice>(1);
        fake.assert_broadcasted_times::<TypedQueuedNotice>(1);
        drop(nested);
        TypedQueuedNotice { id: 47 }.dispatch().await.unwrap();
        fake.assert_broadcasted_times::<TypedQueuedNotice>(2);
        assert_eq!(*received.lock().unwrap(), [43, 46, 47]);
        assert!(recorder.delivered.lock().unwrap().is_empty());
    })
    .await;
    let queue = app
        .make::<QueueManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    assert_eq!(queue.size(Some("default")).await.unwrap(), 0);
}

#[tokio::test]
async fn broadcast_fake_shared_by_concurrent_requests_and_isolated_between_applications() {
    let first_recorder = Arc::new(Recorder::default());
    let second_recorder = Arc::new(Recorder::default());
    let first_root = tempfile::tempdir().unwrap();
    let second_root = tempfile::tempdir().unwrap();
    let mut first = Kernel::new(application_at(first_recorder.clone(), first_root.path()));
    let mut second = Kernel::new(application_at(second_recorder.clone(), second_root.path()));
    first.bootstrap().await.unwrap();
    second.bootstrap().await.unwrap();
    let outer = first
        .get_application()
        .scope(async { openrust::broadcast::fake() })
        .await;
    let inner = first
        .get_application()
        .scope(async { openrust::broadcast::fake() })
        .await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let first_address = listener.local_addr().unwrap();
    let first_server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(first)).into_make_service(),
        )
        .await
        .unwrap();
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let second_address = listener.local_addr().unwrap();
    let second_server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(second)).into_make_service(),
        )
        .await
        .unwrap();
    });
    let client = reqwest::Client::new();
    let send = |address, socket: &'static str| {
        let client = client.clone();
        async move {
            client
                .get(format!("http://{address}/broadcast/channel"))
                .header("X-Socket-ID", socket)
                .send()
                .await
                .unwrap()
                .status()
        }
    };
    let (left, right, independent) = tokio::join!(
        send(first_address, "1.2"),
        send(first_address, "3.4"),
        send(second_address, "5.6")
    );
    assert_eq!(
        (left.as_u16(), right.as_u16(), independent.as_u16()),
        (204, 204, 204)
    );
    outer.assert_nothing_broadcasted();
    let records = inner.broadcast_named("export.progress");
    let mut sockets = records
        .iter()
        .map(|record| record.socket.as_deref().unwrap())
        .collect::<Vec<_>>();
    sockets.sort_unstable();
    assert_eq!(sockets, ["1.2", "3.4"]);
    assert!(first_recorder.delivered.lock().unwrap().is_empty());
    assert_eq!(second_recorder.delivered.lock().unwrap().len(), 1);
    drop(outer);
    assert_eq!(send(first_address, "7.8").await, 204);
    assert_eq!(inner.broadcast_named("export.progress").len(), 3);
    drop(inner);
    assert_eq!(send(first_address, "9.10").await, 204);
    assert_eq!(first_recorder.delivered.lock().unwrap().len(), 1);
    first_server.abort();
    second_server.abort();
}

#[tokio::test]
async fn named_channel_messages_use_real_http_queue_and_transaction_boundaries() {
    use openrust::broadcast;
    use std::future::IntoFuture;
    let recorder = Arc::new(Recorder::default());
    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("broadcast-probe.sqlite")).unwrap();
    let mut app = application_at(recorder.clone(), root.path());
    app.boot().await.unwrap();
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    create_jobs(&db).await;
    app.scope(async {
        let broadcasts = broadcast::fake();
        let events = openrust::event::fake();
        let payload = json!({"id": 73, "nested": {"ready": true}});
        drop(
            broadcast::public("updates")
                .send("ignored", &payload)
                .into_future(),
        );
        for name in ["", "pusher:reserved", "line\nbreak"] {
            assert!(
                broadcast::public("updates")
                    .send(name, &payload)
                    .await
                    .is_err()
            );
        }
        assert!(
            broadcast::public("bad channel")
                .send("changed", &payload)
                .await
                .is_err()
        );
        assert!(
            broadcast::public("updates")
                .send("changed", json!([1]))
                .await
                .is_err()
        );
        assert!(
            broadcast::public("updates")
                .send("changed", &payload)
                .except_socket("1.2.3")
                .await
                .is_err()
        );
        assert!(
            broadcast::public("updates")
                .send("changed", &payload)
                .via("missing")
                .await
                .is_err()
        );
        assert!(
            broadcast::public("updates")
                .send("changed", &payload)
                .on_connection("missing")
                .await
                .is_err()
        );
        broadcasts.assert_nothing_broadcasted();
        let mut transaction = Db::begin_transaction().await.unwrap();
        transaction
            .scope_boxed(|_| {
                let payload = payload.clone();
                Box::pin(async move {
                    broadcast::public("updates")
                        .send("TypedQueuedNotice", &payload)
                        .await
                        .unwrap();
                    broadcast::presence("rooms.9")
                        .send_now(".room.changed", json!({"members": 2}))
                        .await
                        .unwrap();
                    Ok(())
                })
            })
            .await
            .unwrap();
        assert!(broadcasts.broadcast_named("TypedQueuedNotice").is_empty());
        assert!(!broadcasts.broadcast_named(".room.changed")[0].queued);
        transaction.commit().await.unwrap();
        let records = broadcasts.broadcast_named("TypedQueuedNotice");
        assert_eq!(records[0].payload, payload);
        assert_eq!(records[0].channels, ["updates"]);
        assert!(records[0].queued);
        events.assert_not_dispatched::<TypedQueuedNotice>();
        broadcasts.assert_not_broadcasted::<TypedQueuedNotice>();
        drop(events);
        drop(broadcasts);
        let mut rollback = Db::begin_transaction().await.unwrap();
        rollback
            .scope_boxed(|_| {
                let payload = payload.clone();
                Box::pin(async move {
                    broadcast::public("updates")
                        .send("rolled.back", &payload)
                        .await
                        .unwrap();
                    Ok(())
                })
            })
            .await
            .unwrap();
        rollback.roll_back(None).await.unwrap();
        let mut commit = Db::begin_transaction().await.unwrap();
        commit
            .scope_boxed(|_| {
                let payload = payload.clone();
                Box::pin(async move {
                    broadcast::private("exports.42")
                        .send("export.progress", &payload)
                        .on_queue("named")
                        .await
                        .unwrap();
                    Ok(())
                })
            })
            .await
            .unwrap();
        commit.commit().await.unwrap();
    })
    .await;
    let queue = app
        .make::<QueueManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    assert_eq!(queue.size(Some("default")).await.unwrap(), 0);
    assert_eq!(queue.size(Some("named")).await.unwrap(), 1);
    let payload = db.table("jobs").value_untyped("payload").await.unwrap();
    let DbValue::Text(payload) = payload else {
        panic!("具名队列缺少广播载荷");
    };
    check_broadcast_job(&serde_json::from_str(&payload).unwrap(), "export.progress");
    artisan_work(recorder.clone(), root.path(), "named", 1).await;
    assert_eq!(queue.size(Some("named")).await.unwrap(), 0);
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    let client = reqwest::Client::new();
    for (socket, status) in [("invalid", 400), ("123.456", 204)] {
        let response = client
            .get(format!("http://{address}/broadcast/channel"))
            .header("X-Socket-ID", socket)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), status);
    }
    server.abort();
    let deliveries = recorder.delivered.lock().unwrap();
    assert_eq!(deliveries.len(), 2);
    assert_eq!(deliveries[0].0, ["private-exports.42"]);
    assert_eq!(deliveries[0].1, "export.progress");
    assert_eq!(
        deliveries[1].2,
        BroadcastPayload::from_iter([("percent".into(), json!(75))])
    );
    assert_eq!(deliveries[1].3.as_deref(), Some("123.456"));
}

#[tokio::test]
async fn broadcast_deliveries_respect_transaction_boundaries_and_queue_retry() {
    let recorder = Arc::new(Recorder::default());
    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("broadcast-probe.sqlite")).unwrap();
    let mut app = application_at(recorder.clone(), root.path());
    app.boot().await.unwrap();
    let mysql = std::env::var("BROADCAST_TEST_MYSQL_URL").ok();
    if let Some(url) = &mysql {
        app.config()
            .unwrap()
            .set(
                "database.connections.broadcast",
                json!({"driver":"mysql","url":url}),
            )
            .unwrap();
    }
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    create_jobs(&db).await;
    let manager = app.make::<BroadcastManager>().await.unwrap();
    assert!(Arc::ptr_eq(
        &manager.connection(None).unwrap(),
        &manager.connection(Some("probe")).unwrap()
    ));
    assert!(matches!(
        manager.connection(Some("missing")),
        Err(BroadcastException::UnknownConnection(_))
    ));
    assert!(manager.connection(Some("null")).is_ok());
    assert!(manager.connection(Some("log")).is_ok());

    let dispatcher = app.make::<Dispatcher>().await.unwrap();
    let (parts, body) = axum::http::Request::get("/")
        .header("X-Socket-ID", "123.456")
        .body(openrust::http::Body::empty())
        .unwrap()
        .into_parts();
    let request = Request::from_parts(parts, body);
    dispatcher
        .dispatch(Arc::new(Notice::<1>(false)), &mut EventContext::new())
        .await
        .unwrap();
    assert!(recorder.delivered.lock().unwrap().is_empty());

    let mut transaction = db.begin_transaction().await.unwrap();
    let mut context = EventContext::in_transaction(&mut transaction).to_others(&request);
    assert!(matches!(
        dispatcher
            .dispatch(Arc::new(Notice::<1>(true)), &mut context)
            .await
            .unwrap(),
        DispatchResult::Deferred
    ));
    dispatcher
        .dispatch(Arc::new(Notice::<2>(true)), &mut context)
        .await
        .unwrap();
    transaction.roll_back(None).await.unwrap();
    assert!(recorder.delivered.lock().unwrap().is_empty());

    let queue = app
        .make::<QueueManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 0);
    let mut transaction = db.begin_transaction().await.unwrap();
    let mut context = EventContext::in_transaction(&mut transaction).to_others(&request);
    dispatcher
        .dispatch(Arc::new(Notice::<1>(true)), &mut context)
        .await
        .unwrap();
    dispatcher
        .dispatch(Arc::new(Notice::<2>(true)), &mut context)
        .await
        .unwrap();
    assert!(recorder.delivered.lock().unwrap().is_empty());
    transaction.commit().await.unwrap();
    let channels = vec![
        "news".into(),
        "private-orders.42".into(),
        "presence-rooms.42".into(),
    ];
    let payload = BroadcastPayload::from_iter([("id".into(), json!(42))]);
    assert_eq!(
        *recorder.delivered.lock().unwrap(),
        vec![(
            channels.clone(),
            "notice".into(),
            payload.clone(),
            Some("123.456".into())
        )]
    );
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 1);
    assert_eq!(queue.size(Some("default")).await.unwrap(), 0);
    recorder.fail_once.store(true, Ordering::SeqCst);
    let mut job = queue.pop(Some("broadcasts")).await.unwrap().unwrap();
    assert!(job.fire(&mut JobContext::default()).await.is_err());
    assert_eq!(job.attempts(), 1);
    job.release(Duration::ZERO).await.unwrap();
    let arguments: Vec<_> = ["queue:work", "--queue=broadcasts", "--once", "--tries=2"]
        .into_iter()
        .map(OsString::from)
        .collect();
    assert_eq!(app.handle_command(&arguments).await.unwrap(), 0);
    // 命令退出时会关闭连接池，从另一应用实例验证任务确实已经确认。
    let mut verifier = application_at(recorder.clone(), root.path());
    verifier.boot().await.unwrap();
    if let Some(url) = mysql {
        verifier
            .config()
            .unwrap()
            .set(
                "database.connections.broadcast",
                json!({"driver":"mysql","url":url}),
            )
            .unwrap();
    }
    let queue = verifier
        .make::<QueueManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 0);
    assert_eq!(
        recorder.delivered.lock().unwrap()[1],
        (
            channels,
            "notice.queued".into(),
            payload,
            Some("123.456".into())
        )
    );
}

fn check_broadcast_job(payload: &openrust::queue::Payload, name: &str) {
    assert_eq!(payload.name(), "broadcast.deliver.v1");
    assert_eq!(payload.job_type(), openrust::queue::JobType::Broadcast);
    assert_eq!(payload.display_name(), name);
    assert_eq!(payload.subject_type(), Some(name));
    assert_eq!(payload.options().max_tries, Some(3));
    assert_eq!(
        payload.options().backoff,
        [Duration::from_secs(1), Duration::from_secs(5)]
    );
}

async fn create_jobs(db: &openrust::database::Connection) {
    db.get_schema_builder()
        .create("jobs", |table| {
            table.id();
            table.string("queue", 255).index();
            table.long_text("payload");
            table.unsigned_integer("attempts");
            table.unsigned_big_integer("reserved_at").nullable();
            table.unsigned_big_integer("available_at");
            table.unsigned_big_integer("created_at");
        })
        .await
        .unwrap();
}

async fn artisan_work(recorder: Arc<Recorder>, root: &Path, selected: &str, tries: u8) {
    let arguments = [
        OsString::from("queue:work"),
        OsString::from(format!("--queue={selected}")),
        OsString::from("--once"),
        OsString::from(format!("--tries={tries}")),
    ];
    assert_eq!(
        application_at(recorder, root)
            .handle_command(&arguments)
            .await
            .unwrap(),
        0
    );
}

#[cfg(feature = "inertia")]
#[tokio::test]
async fn inertia_broadcast_props_reach_direct_and_queued_deliveries() {
    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("broadcast-probe.sqlite")).unwrap();
    let recorder = Arc::new(Recorder::default());
    let mut app = application_at(recorder.clone(), root.path());
    app.boot().await.unwrap();
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    create_jobs(&db).await;
    let queue = app
        .make::<QueueManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let dispatcher = app.make::<Dispatcher>().await.unwrap();
    let mut context = EventContext::new();

    dispatcher
        .dispatch(Arc::new(LiveNotice::<1>), &mut context)
        .await
        .unwrap();
    dispatcher
        .dispatch(Arc::new(LiveNotice::<2>), &mut context)
        .await
        .unwrap();
    let failed = dispatcher
        .dispatch(Arc::new(LiveNotice::<3>), &mut context)
        .await;
    assert!(matches!(
        failed,
        Err(openrust::events::EventError::Broadcast(
            BroadcastException::Backend(_)
        ))
    ));
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 1);
    artisan_work(recorder.clone(), root.path(), "broadcasts", 1).await;
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 0);

    let deliveries = recorder.delivered.lock().unwrap();
    assert_eq!(deliveries.len(), 2);
    for (channels, event, payload, _) in deliveries.iter() {
        assert_eq!(channels, &["news"]);
        assert_eq!(event, "live.notice");
        assert_eq!(
            json!(payload),
            json!({"revision":4,"__inertia":{"props":{"account.status":"ready"}}})
        );
    }
}

#[cfg(feature = "inertia")]
#[derive(openrust::event::Event)]
#[event(broadcast(immediately))]
struct TypedLiveNotice {
    pub revision: u64,
}

#[cfg(feature = "inertia")]
impl openrust::broadcast::Broadcast for TypedLiveNotice {
    fn broadcast_on(&self) -> openrust::Result<Vec<openrust::broadcast::Channel>> {
        Ok(vec![openrust::broadcast::Channel::public("news")?])
    }
    fn broadcast_props(&self) -> openrust::Result<Value> {
        Ok(json!({"account.status":"ready"}))
    }
}

#[cfg(feature = "inertia")]
#[derive(openrust::event::Event)]
#[event(broadcast)]
struct TypedQueuedLiveNotice {
    pub revision: u64,
}

#[cfg(feature = "inertia")]
impl openrust::broadcast::Broadcast for TypedQueuedLiveNotice {
    fn broadcast_on(&self) -> openrust::Result<Vec<openrust::broadcast::Channel>> {
        Ok(vec![openrust::broadcast::Channel::public("news")?])
    }
    fn broadcast_props(&self) -> openrust::Result<Value> {
        match self.revision {
            0 => Ok(json!(["invalid"])),
            1 => Err(openrust::fail("live property failure")),
            _ => Ok(json!({"account.status":"ready"})),
        }
    }
}

#[cfg(feature = "inertia")]
#[tokio::test]
async fn typed_inertia_broadcast_props_reach_direct_and_queued_deliveries() {
    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("broadcast-probe.sqlite")).unwrap();
    let recorder = Arc::new(Recorder::default());
    let mut app = application_at(recorder.clone(), root.path());
    app.boot().await.unwrap();
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    create_jobs(&db).await;
    app.scope(async {
        let broadcasts = openrust::broadcast::fake();
        TypedLiveNotice { revision: 4 }.dispatch().await.unwrap();
        TypedQueuedLiveNotice { revision: 4 }
            .dispatch()
            .await
            .unwrap();
        broadcasts.assert_broadcasted_where::<TypedLiveNotice>(|record| {
            !record.queued && record.payload["__inertia"]["props"]["account.status"] == "ready"
        });
        broadcasts.assert_broadcasted_where::<TypedQueuedLiveNotice>(|record| {
            record.queued && record.payload["__inertia"]["props"]["account.status"] == "ready"
        });
        drop(broadcasts);
        TypedLiveNotice { revision: 4 }.dispatch().await.unwrap();
        assert!(
            TypedQueuedLiveNotice { revision: 0 }
                .dispatch()
                .await
                .is_err()
        );
        assert!(
            TypedQueuedLiveNotice { revision: 1 }
                .dispatch()
                .await
                .is_err()
        );
        openrust::broadcast::event(TypedQueuedLiveNotice { revision: 4 })
            .on_queue("broadcasts")
            .await
            .unwrap();
    })
    .await;
    let queue = app
        .make::<QueueManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 1);
    artisan_work(recorder.clone(), root.path(), "broadcasts", 1).await;
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 0);
    let deliveries = recorder.delivered.lock().unwrap();
    assert_eq!(deliveries.len(), 2);
    assert_eq!(deliveries[0].1, "TypedLiveNotice");
    assert_eq!(deliveries[1].1, "TypedQueuedLiveNotice");
    for (channels, _, payload, _) in deliveries.iter() {
        assert_eq!(channels, &["news"]);
        assert_eq!(
            json!(payload),
            json!({"revision":4,"__inertia":{"props":{"account.status":"ready"}}})
        );
    }
}

#[tokio::test]
async fn actual_http_and_artisan_deliver_anonymous_and_unique_broadcasts() {
    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("broadcast-probe.sqlite")).unwrap();
    let recorder = Arc::new(Recorder::default());
    let mut kernel = Kernel::new(application_at(recorder.clone(), root.path()));
    kernel.bootstrap().await.unwrap();
    let app = kernel.get_application();
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    create_jobs(&db).await;
    let queue = app
        .make::<QueueManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let fake = app
        .make::<Dispatcher>()
        .await
        .unwrap()
        .fake(&[UniqueJobSkipped::NAME]);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let get = |path: &str| {
        let request = client
            .get(format!("http://{address}/broadcast/{path}"))
            .header("X-Socket-ID", "123.456");
        async move {
            assert_eq!(
                request.send().await.unwrap().status(),
                StatusCode::NO_CONTENT
            );
        }
    };

    get("anonymous-now").await;
    assert_eq!(
        *recorder.delivered.lock().unwrap(),
        vec![(
            vec!["news".into(), "private-alerts".into()],
            "anonymous.ready".into(),
            BroadcastPayload::from_iter([("ok".into(), json!(true))]),
            Some("123.456".into()),
        )]
    );
    assert_eq!(queue.size(Some("default")).await.unwrap(), 0);
    get("anonymous").await;
    assert_eq!(queue.size(Some("default")).await.unwrap(), 1);
    artisan_work(recorder.clone(), root.path(), "default", 1).await;
    assert_eq!(
        recorder.delivered.lock().unwrap()[1],
        (
            vec!["presence-lobby".into()],
            "AnonymousEvent".into(),
            BroadcastPayload::new(),
            None
        )
    );

    get("rollback/same").await;
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 0);
    get("commit/same").await;
    get("unique/same").await;
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 1);
    let skipped = fake.dispatched(UniqueJobSkipped::NAME);
    let job = &skipped[0]
        .as_ref()
        .downcast_ref::<UniqueJobSkipped>()
        .unwrap()
        .job;
    assert_eq!(job.data()["event"], "unique.notice");
    assert_eq!(job.data()["payload"]["id"], "same");
    assert_eq!(skipped.len(), 1);

    recorder.fail_once.store(true, Ordering::SeqCst);
    artisan_work(recorder.clone(), root.path(), "broadcasts", 2).await;
    get("unique/same").await;
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 1);
    assert_eq!(fake.dispatched(UniqueJobSkipped::NAME).len(), 2);
    artisan_work(recorder.clone(), root.path(), "broadcasts", 2).await;
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 0);

    tokio::join!(get("unique/same"), get("unique/same"));
    assert_eq!(fake.dispatched(UniqueJobSkipped::NAME).len(), 3);
    get("unique-other/same").await;
    get("unique/another").await;
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 3);
    recorder.fail_once.store(true, Ordering::SeqCst);
    artisan_work(recorder.clone(), root.path(), "broadcasts", 1).await;
    get("unique/same").await;
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 3);
    for _ in 0..3 {
        artisan_work(recorder.clone(), root.path(), "broadcasts", 1).await;
    }
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 0);

    get("unique/expiring").await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    get("unique/expiring").await;
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 2);
    artisan_work(recorder.clone(), root.path(), "broadcasts", 1).await;
    get("unique/expiring").await;
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 1);
    artisan_work(recorder.clone(), root.path(), "broadcasts", 1).await;

    get("unique-now/same").await;
    get("unique-now/same").await;
    assert_eq!(queue.size(Some("broadcasts")).await.unwrap(), 0);
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    let delivered = recorder.delivered.lock().unwrap();
    assert_eq!(delivered.len(), 10);
    assert!(
        delivered[8..]
            .iter()
            .all(|delivery| delivery.2["kind"] == 3)
    );
}
