use openrust::{
    auth::Auth,
    broadcasting::PrivateChannel,
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    database::{Row, Value, Values},
    foundation::Application,
    http::{HeaderMap, HttpError, HttpFuture, Request, Response, StatusCode, abort},
    routing::{RedirectOptions, RoutingError, UrlError},
    support::facades::{
        App, Artisan as ArtisanFacade, Broadcast, Config, Date, Db, Redirect, Route, Session, View,
    },
    support::{ProviderResult, ServiceProvider},
    view::ViewData,
};
use serde_json::{Value as Json, json};

mod localization;
use localization::text;

type Reply<'a> = HttpFuture<'a, Result<Response, HttpError>>;

#[path = "../database/migrations/2026_12_21_000001_create_chat_blocks.rs"]
mod blocks;
mod direct;
#[path = "../database/migrations/2026_12_01_000000_create_chat_tables.rs"]
mod migration;
#[path = "../database/migrations/2026_12_21_000002_add_chat_request_id.rs"]
mod request_ids;

/// 注册聊天室的路由、迁移和命令。
pub struct ChatServiceProvider;

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(ChatServiceProvider)]
}

impl ServiceProvider for ChatServiceProvider {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move { boot(self, app).await })
    }
}

async fn boot(provider: &impl ServiceProvider, app: &Application) -> ProviderResult {
    provider
        .load_bundled_translations_from(app, localization::RESOURCES, localization::NAMESPACE)
        .await?;
    use openrust::database::migrations::MigrationEntry;
    const MIGRATIONS: &[MigrationEntry] = &[
        MigrationEntry::new(
            "database/migrations/2026_12_01_000000_create_chat_tables.rs",
            &migration::Definition,
        ),
        MigrationEntry::new(
            "database/migrations/2026_12_21_000001_create_chat_blocks.rs",
            &blocks::Definition,
        ),
        MigrationEntry::new(
            "database/migrations/2026_12_21_000002_add_chat_request_id.rs",
            &request_ids::Definition,
        ),
    ];
    provider.load_migrations_from(app, MIGRATIONS).await?;
    provider.load_routes_from(app, routes)?;
    provider.commands(app, register_command);
    Ok(())
}

fn routes() -> Result<(), RoutingError> {
    Route::get("/chat", page)?
        .middleware_name("web")?
        .name("chat")?;
    Route::get("/chat/client.js", asset)?.name("chat.client")?;
    Route::post("/chat/broadcasting/auth", authorize_channel)?
        .middleware_name("web")?
        .name("chat.broadcasting.auth")?;
    Route::get("/chat/directory", directory)?
        .middleware_name("web")?
        .name("chat.directory")?;
    Route::post("/chat/blocks/{id}", direct::change)?
        .middleware_name("web")?
        .name("chat.blocks")?;
    Route::post("/chat/rooms", create_room)?
        .middleware_name("web")?
        .name("chat.rooms.store")?;
    Route::get("/chat/messages/{kind}/{id}", history)?
        .middleware_name("web")?
        .name("chat.messages.index")?;
    Route::post("/chat/messages/{kind}/{id}", send)?
        .middleware_name("web")?
        .name("chat.messages.store")?;
    Ok(())
}

fn asset(_: &mut Request) -> Reply<'_> {
    Box::pin(async {
        let script = include_str!("../resources/js/vendor/pusher/pusher.min.js");
        Ok(Response::from(script)
            .header(
                "content-type".parse().expect("valid header name"),
                "text/javascript; charset=utf-8".parse()?,
            )
            .header(
                "cache-control".parse().expect("valid header name"),
                "public, max-age=86400".parse()?,
            ))
    })
}

fn authorize_channel(request: &mut Request) -> Reply<'_> {
    Box::pin(async move {
        let user = current_user(request).await?;
        let input = request.get_payload().await?;
        let channel = input["channel_name"]
            .as_str()
            .ok_or(HttpError::InvalidRequest)?;
        let socket = input["socket_id"]
            .as_str()
            .filter(|socket| valid_socket_id(socket))
            .ok_or(HttpError::InvalidRequest)?;

        let allowed = if channel == "private-chat.announcements" {
            true
        } else if let Some(id) = channel.strip_prefix("private-chat.users.") {
            id == user.to_string()
        } else if let Some(id) = channel.strip_prefix("private-chat.rooms.") {
            match parse_id(id).filter(|value| value.to_string() == id) {
                Some(id) => {
                    Db::table("chat_rooms")?
                        .use_write_pdo()
                        .r#where("id", "=", id)
                        .exists()
                        .await?
                }
                None => false,
            }
        } else {
            false
        };
        if !allowed {
            return Err(HttpError::AuthorizationDenied(text("channel_denied", &[])?));
        }

        let key = Config::string("broadcasting.connections.reverb.key")?;
        let secret = Config::string("broadcasting.connections.reverb.secret")?;
        if key.is_empty() || secret.is_empty() {
            return Err(HttpError::Internal {
                source: std::io::Error::other(text("reverb_missing", &[])?).into(),
            });
        }
        let signature = openrust_reverb::protocols::pusher::signatures::sign_channel(
            secret.as_bytes(),
            socket,
            channel,
            None,
        );
        Response::json(
            StatusCode::OK,
            json!({"auth": format!("{key}:{signature}")}),
        )
    })
}

fn valid_socket_id(socket: &str) -> bool {
    socket.split_once('.').is_some_and(|(first, second)| {
        [first, second].iter().all(|part| {
            !part.is_empty() && part.len() <= 20 && part.bytes().all(|byte| byte.is_ascii_digit())
        })
    })
}

fn parse_id(value: &str) -> Option<i64> {
    value.parse::<i64>().ok().filter(|id| *id > 0)
}

async fn current_user(request: &mut Request) -> Result<i64, HttpError> {
    let user = Auth::user(request)
        .await?
        .ok_or(HttpError::Unauthenticated)?;
    parse_id(&user.get_auth_identifier().to_string()).ok_or(HttpError::Unauthenticated)
}

fn field(row: &Row, name: &str) -> Json {
    match row.get(name) {
        Some(Value::Text(value)) => json!(value),
        Some(Value::Integer(value)) => json!(value.to_string()),
        Some(Value::Unsigned(value)) => json!(value.to_string()),
        _ => Json::Null,
    }
}

fn page(request: &mut Request) -> Reply<'_> {
    Box::pin(async move {
        let user = match current_user(request).await {
            Ok(user) => user,
            Err(HttpError::Unauthenticated) => {
                return match Redirect::route("login", &[], RedirectOptions::default()) {
                    Ok(redirect) => Ok(redirect.into()),
                    Err(UrlError::MissingRoute) => Err(HttpError::Unauthenticated),
                    Err(error) => Err(error.into()),
                };
            }
            Err(error) => return Err(error),
        };
        request
            .with_container(async {
                let locale = App::current_locale()?;
                let direction = if locale.split('-').next() == Some("ar") {
                    "rtl"
                } else {
                    "ltr"
                };
                let data = ViewData::from_iter([
                    ("direction".into(), direction.into()),
                    ("user_id".into(), user.to_string().into()),
                    (
                        "csrf_token".into(),
                        Session::token()?.unwrap_or_default().into(),
                    ),
                    (
                        "reverb_key".into(),
                        Config::string_or("broadcasting.connections.reverb.key", "").into(),
                    ),
                    (
                        "reverb_host".into(),
                        Config::string_or("broadcasting.connections.reverb.options.host", "")
                            .into(),
                    ),
                    (
                        "reverb_path".into(),
                        Config::string_or("broadcasting.connections.reverb.options.path", "")
                            .into(),
                    ),
                    (
                        "reverb_port".into(),
                        Config::get("broadcasting.connections.reverb.options.port")?
                            .and_then(|value| value.as_u64())
                            .unwrap_or(443)
                            .to_string()
                            .into(),
                    ),
                ]);
                let html =
                    View::render_inline(include_str!("../resources/views/chat.blade.html"), &data)?;
                Ok(Response::from(html)
                    .with_header("Content-Type", "text/html; charset=utf-8")
                    .with_header("Cache-Control", "no-store"))
            })
            .await
    })
}

fn directory(request: &mut Request) -> Reply<'_> {
    Box::pin(async move {
        let current = current_user(request).await?;
        let search = query_string(request, "q")?;
        let mut users = Db::table("users")?.r#where("id", "!=", current);
        let mut rooms = Db::table("chat_rooms")?;
        if !search.is_empty() {
            let search = format!("%{}%", search.chars().take(80).collect::<String>());
            users = users.where_like("name", &search, false);
            rooms = rooms.where_like("name", &search, false);
        }
        let users = users
            .order_by_column("name", "asc")
            .order_by_column("id", "asc")
            .limit(50)
            .get_rows()
            .await?;
        let rooms = rooms
            .order_by_column("name", "asc")
            .order_by_column("id", "asc")
            .limit(50)
            .get_rows()
            .await?;
        let summarize = |row: &Row| json!({"id": field(row, "id"), "name": field(row, "name")});
        Response::json(
            StatusCode::OK,
            json!({
                "users": users.iter().map(summarize).collect::<Vec<_>>(),
                "rooms": rooms.iter().map(summarize).collect::<Vec<_>>(),
            }),
        )
    })
}

fn query_string(request: &Request, key: &str) -> Result<String, HttpError> {
    Ok(request
        .query(Some(key))?
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default())
}

fn bounded_text(value: &str, limit: usize) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty() && value.chars().count() <= limit).then_some(value)
}

fn request_text(value: &str, limit: usize) -> Result<&str, HttpError> {
    match bounded_text(value, limit) {
        Some(value) => Ok(value),
        None => Err(abort(
            StatusCode::UNPROCESSABLE_ENTITY,
            text("invalid_length", &[("limit", &limit.to_string())])?,
            HeaderMap::new(),
        )),
    }
}

fn create_room(request: &mut Request) -> Reply<'_> {
    Box::pin(async move {
        current_user(request).await?;
        let input = request.get_payload().await?;
        let name = request_text(input["name"].as_str().unwrap_or_default(), 80)?;
        let id = Db::table("chat_rooms")?
            .insert_get_id(Values::new().set("name", Value::from(name)), "id")
            .await?;
        Response::json(
            StatusCode::CREATED,
            json!({"id": id.to_string(), "name": name}),
        )
    })
}

enum Conversation {
    Room(i64),
    Direct(i64, i64),
    Platform(i64),
    Announcement,
}

impl Conversation {
    fn key(&self) -> String {
        match *self {
            Self::Room(id) => format!("room:{id}"),
            Self::Direct(first, second) => {
                format!("direct:{}:{}", first.min(second), first.max(second))
            }
            Self::Platform(id) => format!("platform:{id}"),
            Self::Announcement => "announcement".into(),
        }
    }

    fn channels(&self) -> Vec<PrivateChannel> {
        let channel = |name| PrivateChannel { name };
        match *self {
            Self::Room(id) => vec![channel(format!("chat.rooms.{id}"))],
            Self::Direct(first, second) => vec![
                channel(format!("chat.users.{first}")),
                channel(format!("chat.users.{second}")),
            ],
            Self::Platform(id) => vec![channel(format!("chat.users.{id}"))],
            Self::Announcement => vec![channel("chat.announcements".into())],
        }
    }
}

async fn require_record(table: &str, id: i64) -> Result<(), HttpError> {
    if Db::table(table)?
        .use_write_pdo()
        .r#where("id", "=", id)
        .exists()
        .await?
    {
        return Ok(());
    }
    Err(HttpError::NotFound)
}

async fn conversation(request: &mut Request, current: i64) -> Result<Conversation, HttpError> {
    if request.route("kind") == Some("announcement") && request.route("id") == Some("all") {
        return Ok(Conversation::Announcement);
    }
    let id = request
        .route("id")
        .and_then(parse_id)
        .ok_or(HttpError::NotFound)?;
    match request.route("kind") {
        Some("room") => {
            require_record("chat_rooms", id).await?;
            Ok(Conversation::Room(id))
        }
        Some("direct") if current != id => {
            require_record("users", id).await?;
            Ok(Conversation::Direct(current, id))
        }
        Some("platform") if current == id => Ok(Conversation::Platform(current)),
        _ => Err(HttpError::NotFound),
    }
}

fn history(request: &mut Request) -> Reply<'_> {
    Box::pin(async move {
        let user = current_user(request).await?;
        let conversation = conversation(request, user).await?;
        let blocked = if let Conversation::Direct(_, peer) = &conversation {
            direct::blocked(user, *peer).await?
        } else {
            false
        };
        let before = query_string(request, "before")?;
        let mut query = Db::table("chat_messages")?.use_write_pdo().r#where(
            "conversation",
            "=",
            conversation.key(),
        );
        if !before.is_empty() {
            query = query.r#where(
                "id",
                "<",
                parse_id(&before).ok_or(HttpError::InvalidRequest)?,
            );
        }
        let mut rows = query
            .order_by_column("id", "desc")
            .limit(51)
            .get_rows()
            .await?;
        let more = rows.len() > 50;
        rows.truncate(50);
        let next = rows.last().filter(|_| more).map(|row| field(row, "id"));
        let messages = rows
            .iter()
            .rev()
            .map(|row| {
                json!({
                    "id": field(row, "id"), "sender_id": field(row, "sender_id"),
                    "body": field(row, "body"), "sent_at": field(row, "sent_at"),
                })
            })
            .collect::<Vec<_>>();
        Ok(Response::json(
            StatusCode::OK,
            json!({"messages": messages, "next_before": next,"blocked":blocked}),
        )?
        .header(
            "cache-control".parse().expect("valid header name"),
            "no-store".parse()?,
        ))
    })
}

fn send(request: &mut Request) -> Reply<'_> {
    Box::pin(async move {
        let user = current_user(request).await?;
        let conversation = conversation(request, user).await?;
        if matches!(
            conversation,
            Conversation::Platform(_) | Conversation::Announcement
        ) {
            return Err(HttpError::NotFound);
        }
        let input = request.get_payload().await?;
        let body = request_text(input["body"].as_str().unwrap_or_default(), 2000)?;
        if let Conversation::Direct(_, peer) = &conversation {
            return direct::send(user, *peer, body, &input).await;
        }
        Response::json(
            StatusCode::CREATED,
            store_message(conversation, Some(user), body).await?,
        )
    })
}

async fn store_message(
    conversation: Conversation,
    sender: Option<i64>,
    body: &str,
) -> Result<Json, HttpError> {
    let sent_at = Date::now(None)
        .map_err(|error| HttpError::Internal {
            source: Box::new(error),
        })?
        .as_date_time()
        .timestamp()
        .to_string();
    let id = Db::table("chat_messages")?
        .insert_get_id(
            Values::new()
                .set("conversation", Value::from(conversation.key()))
                .set("sender_id", sender.map_or(Value::Null, Value::from))
                .set("body", Value::from(body))
                .set("sent_at", Value::from(sent_at.clone())),
            "id",
        )
        .await?;
    Ok(announce(conversation, sender, body, sent_at, id.to_string()).await)
}

async fn announce(
    conversation: Conversation,
    sender: Option<i64>,
    body: &str,
    sent_at: String,
    id: String,
) -> Json {
    // 广播失败时保留已经写入的消息，客户端可从历史恢复。
    let realtime = Broadcast::on(conversation.channels())
        .via("reverb")
        .r#as("chat.message.created")
        .with(
            [
                ("id".into(), json!(id)),
                ("conversation".into(), json!(conversation.key())),
            ]
            .into_iter()
            .collect(),
        )
        .send_now()
        .await
        .is_ok();
    json!({"id": id, "sender_id": sender.map(|id| id.to_string()), "body": body, "sent_at": sent_at, "realtime": realtime})
}

fn register_command() -> Result<(), ConsoleError> {
    ArtisanFacade::add(Box::new(PlatformMessage::new(
        clap::Command::new("chat:send").arg(clap::Arg::new("user").required(true)),
        false,
    )))?;
    ArtisanFacade::add(Box::new(PlatformMessage::new(
        clap::Command::new("chat:send-all"),
        true,
    )))
}

struct PlatformMessage {
    definition: CommandDefinition,
    announcement: bool,
}

impl PlatformMessage {
    fn new(command: clap::Command, announcement: bool) -> Self {
        Self {
            definition: CommandDefinition::new(
                command.arg(clap::Arg::new("message").required(true)),
            )
            .with_help_namespace(localization::NAMESPACE),
            announcement,
        }
    }
}

impl Command for PlatformMessage {
    fn definition(&self) -> &CommandDefinition {
        &self.definition
    }

    fn handle<'a>(
        &'a self,
        _: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let conversation = if self.announcement {
                Conversation::Announcement
            } else {
                let user = input
                    .argument("user")
                    .and_then(|id| id.as_str().and_then(parse_id))
                    .ok_or_else(|| console_error("invalid_user"))?;
                require_record("users", user)
                    .await
                    .map_err(|_| console_error("read_user"))?;
                Conversation::Platform(user)
            };
            let message = input.argument("message").unwrap_or_default();
            let Some(body) = bounded_text(message.as_str().unwrap_or_default(), 2000) else {
                let message = text("invalid_length", &[("limit", "2000")])
                    .map_err(ConsoleError::from_source)?;
                return Err(ConsoleError::new(message));
            };
            let message = store_message(conversation, None, body)
                .await
                .map_err(|error| ConsoleError::new(error.to_string()))?;
            let id = message["id"].as_str().unwrap_or_default();
            let realtime = message["realtime"] == true;
            let key = if realtime {
                "saved_broadcast"
            } else {
                "saved_history"
            };
            let message = text(key, &[("id", id)]).map_err(ConsoleError::from_source)?;
            if realtime {
                output.info(&message);
            } else {
                output.comment(&message);
            }
            Ok(0)
        })
    }
}

fn console_error(key: &str) -> ConsoleError {
    text(key, &[]).map_or_else(ConsoleError::from_source, ConsoleError::new)
}
