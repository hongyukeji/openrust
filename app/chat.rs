use openrust::{
    auth::Auth,
    broadcasting::{BroadcastResult, ChannelAuthorization, ChannelParameters, PrivateChannel},
    console::{
        Application as Artisan, Command, CommandDefinition, ConsoleError, ConsoleFuture, Input,
        Output,
    },
    contracts::auth::Authenticatable,
    database::{Row, Value},
    foundation::Application,
    http::{HeaderMap, HttpError, HttpFuture, Request, Response, StatusCode, abort},
    routing::{RedirectOptions, RoutingError},
    support::facades::{Broadcast, Config, Db, Redirect, Route},
    view::view,
};
use serde_json::{Value as Json, json};

type Reply<'a> = HttpFuture<'a, Result<Response, HttpError>>;

pub(crate) fn routes() -> Result<(), RoutingError> {
    Route::get("/chat", page)?.name("chat")?;
    Route::get("/chat/directory", directory)?;
    Route::post("/chat/rooms", create_room)?;
    Route::get("/chat/messages/{kind}/{id}", history)?;
    Route::post("/chat/messages/{kind}/{id}", send)?;
    Ok(())
}

pub(crate) fn channels() -> BroadcastResult<()> {
    Broadcast::channel(
        "chat.users.{id}",
        |user: &dyn Authenticatable, params: &ChannelParameters| {
            Ok(
                if params.get("id") == Some(&user.get_auth_identifier().to_string()) {
                    ChannelAuthorization::Allowed
                } else {
                    ChannelAuthorization::Denied
                },
            )
        },
    )?;
    Broadcast::channel(
        "chat.rooms.{id}",
        |_: &dyn Authenticatable, params: &ChannelParameters| {
            Ok(if params.get("id").and_then(|id| parse_id(id)).is_some() {
                ChannelAuthorization::Allowed
            } else {
                ChannelAuthorization::Denied
            })
        },
    )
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
                return Ok(Redirect::to("/login", RedirectOptions::default())?.into());
            }
            Err(error) => return Err(error),
        };
        let page = view("chat")
            .with("user_id", user.to_string())
            .with(
                "reverb_key",
                Config::string_or("broadcasting.connections.reverb.key", ""),
            )
            .with(
                "reverb_host",
                Config::string_or("broadcasting.connections.reverb.options.host", ""),
            )
            .with(
                "reverb_path",
                Config::string_or("broadcasting.connections.reverb.options.path", ""),
            )
            .with(
                "reverb_port",
                Config::get("broadcasting.connections.reverb.options.port")?
                    .and_then(|value| value.as_u64())
                    .unwrap_or(443)
                    .to_string(),
            );
        let mut headers = HeaderMap::new();
        headers.insert("cache-control", "no-store".parse()?);
        Response::view(StatusCode::OK, page, headers, request).await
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
            .order_by("name", "asc")
            .order_by("id", "asc")
            .limit(50)
            .get()
            .await?;
        let rooms = rooms
            .order_by("name", "asc")
            .order_by("id", "asc")
            .limit(50)
            .get()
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

fn bounded_text(value: &str, limit: usize) -> Result<&str, HttpError> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > limit {
        return Err(abort(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("请输入 1 至 {limit} 个字符"),
            HeaderMap::new(),
        ));
    }
    Ok(value)
}

fn create_room(request: &mut Request) -> Reply<'_> {
    Box::pin(async move {
        current_user(request).await?;
        let input = request.get_payload().await?;
        let name = bounded_text(input["name"].as_str().unwrap_or_default(), 80)?;
        let id = Db::table("chat_rooms")?
            .insert_get_id([("name".into(), Value::from(name))].into())
            .await?;
        Response::json(
            StatusCode::CREATED,
            json!({"id": field_value(&id)?, "name": name}),
        )
    })
}

fn field_value(value: &Value) -> Result<String, HttpError> {
    match value {
        Value::Integer(value) => Ok(value.to_string()),
        Value::Unsigned(value) => Ok(value.to_string()),
        _ => Err(HttpError::Internal {
            source: std::io::Error::other("消息记录标识无效").into(),
        }),
    }
}

enum Conversation {
    Room(i64),
    Direct(i64, i64),
    Platform(i64),
}

impl Conversation {
    fn key(&self) -> String {
        match *self {
            Self::Room(id) => format!("room:{id}"),
            Self::Direct(first, second) => {
                format!("direct:{}:{}", first.min(second), first.max(second))
            }
            Self::Platform(id) => format!("platform:{id}"),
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
        let mut rows = query.order_by("id", "desc").limit(51).get().await?;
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
            json!({"messages": messages, "next_before": next}),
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
        if matches!(conversation, Conversation::Platform(_)) {
            return Err(HttpError::NotFound);
        }
        let input = request.get_payload().await?;
        let body = bounded_text(input["body"].as_str().unwrap_or_default(), 2000)?;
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
    let sent_at = jiff::Timestamp::now().to_string();
    let id = Db::table("chat_messages")?
        .insert_get_id(
            [
                ("conversation".into(), Value::from(conversation.key())),
                ("sender_id".into(), sender.map_or(Value::Null, Value::from)),
                ("body".into(), Value::from(body)),
                ("sent_at".into(), Value::from(sent_at.clone())),
            ]
            .into(),
        )
        .await?;
    let id = field_value(&id)?;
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
    Ok(
        json!({"id": id, "sender_id": sender.map(|id| id.to_string()), "body": body, "sent_at": sent_at, "realtime": realtime}),
    )
}

pub(crate) fn register_command(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    artisan.add_command(Box::new(PlatformMessage(CommandDefinition::new(
        clap::Command::new("chat:send")
            .about("向指定用户发送平台消息")
            .arg(clap::Arg::new("user").required(true))
            .arg(clap::Arg::new("message").required(true)),
    ))))
}

struct PlatformMessage(CommandDefinition);

impl Command for PlatformMessage {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        _: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let user = input
                .argument("user")
                .and_then(|id| id.as_str().and_then(parse_id))
                .ok_or_else(|| ConsoleError::new("请输入有效的用户 ID"))?;
            require_record("users", user)
                .await
                .map_err(|_| ConsoleError::new("无法读取指定用户"))?;
            let message = input.argument("message").unwrap_or_default();
            let body = bounded_text(message.as_str().unwrap_or_default(), 2000)
                .map_err(|_| ConsoleError::new("请输入 1 至 2000 个字符的消息"))?;
            let message = store_message(Conversation::Platform(user), None, body)
                .await
                .map_err(|error| ConsoleError::new(error.to_string()))?;
            let id = message["id"].as_str().unwrap_or_default();
            if message["realtime"] == true {
                output.info(&format!("平台消息 {id} 已保存并广播"));
            } else {
                output.comment(&format!("平台消息 {id} 已保存，可从历史读取"));
            }
            Ok(0)
        })
    }
}
