use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{FromRequest, FromRequestParts, Path, Request},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Map, Value, json};

use super::{App, ServerState, debug_channel, signatures};
use crate::protocols::pusher::{
    Delivery,
    channels::{ChannelMetrics, Metrics, valid_delivery_channel},
};

pub(super) fn routes(prefix: &str) -> Router<Arc<ServerState>> {
    let app = format!("{prefix}/apps/{{id}}");
    Router::new()
        .route(
            &format!("{prefix}/up"),
            get(|| async { Json(json!({"health":"OK"})) }),
        )
        .route(&format!("{app}/events"), post(event))
        .route(&format!("{app}/batch_events"), post(batch))
        .route(&format!("{app}/connections"), get(connections))
        .route(
            &format!("{app}/users/{{user}}/terminate_connections"),
            post(terminate_user),
        )
        .route(&format!("{app}/channels"), get(channels))
        .route(&format!("{app}/channels/{{channel}}"), get(channel))
        .route(&format!("{app}/channels/{{channel}}/users"), get(users))
}

struct SignedRequest {
    state: Arc<ServerState>,
    app: Arc<App>,
    channel: Option<String>,
    user: Option<String>,
    query: BTreeMap<String, String>,
    body: Bytes,
}

impl FromRequest<Arc<ServerState>> for SignedRequest {
    type Rejection = Response;

    async fn from_request(request: Request, state: &Arc<ServerState>) -> Result<Self, Response> {
        let (mut parts, body) = request.into_parts();
        let Path(mut parameters) =
            Path::<HashMap<String, String>>::from_request_parts(&mut parts, state)
                .await
                .map_err(IntoResponse::into_response)?;
        let app = parameters
            .remove("id")
            .and_then(|id| state.ids.get(&id))
            .cloned()
            .ok_or_else(|| StatusCode::NOT_FOUND.into_response())?;
        let method = parts.method.clone();
        let uri = parts.uri.clone();
        let body = Bytes::from_request(Request::from_parts(parts, body), state)
            .await
            .map_err(IntoResponse::into_response)?;
        let mut query = BTreeMap::new();
        for (key, value) in url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes())
        {
            if query.insert(key.into_owned(), value.into_owned()).is_some() {
                return Err(StatusCode::BAD_REQUEST.into_response());
            }
        }
        let path = uri.path().strip_prefix(&state.prefix).unwrap_or(uri.path());
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())?
            .as_secs();
        let recent = query
            .get("auth_timestamp")
            .and_then(|value| value.parse::<u64>().ok())
            .is_some_and(|timestamp| now.abs_diff(timestamp) <= 600);
        if !recent
            || query.get("auth_key") != Some(&app.configuration.key)
            || !signatures::verify_request(
                app.configuration.secret.as_bytes(),
                method.as_str(),
                path,
                &query,
                &body,
            )
        {
            return Err(StatusCode::UNAUTHORIZED.into_response());
        }
        Ok(Self {
            state: state.clone(),
            app,
            channel: parameters.remove("channel"),
            user: parameters.remove("user"),
            query,
            body,
        })
    }
}

impl SignedRequest {
    async fn metrics(
        &self,
        selected: &[String],
        prefix: Option<&str>,
    ) -> Result<Metrics, StatusCode> {
        #[cfg(feature = "redis")]
        if let Some(publisher) = &self.state.publisher {
            return publisher
                .metrics(&self.app.configuration.id, selected, prefix)
                .await
                .map_err(|_| StatusCode::SERVICE_UNAVAILABLE);
        }
        Ok(self.app.broker.metrics(selected, prefix))
    }

    async fn dispatch(&self, deliveries: Vec<Delivery>) -> Result<(), StatusCode> {
        for delivery in deliveries {
            self.state.debug.record(|| {
                let channels: Vec<_> = delivery
                    .channels
                    .iter()
                    .map(|channel| debug_channel(channel))
                    .collect();
                format!(
                    "publishing app={:?} event={:?} channels={:?}",
                    delivery.app_id, delivery.event, channels
                )
            });
            #[cfg(feature = "redis")]
            if let Some(publisher) = &self.state.publisher {
                publisher
                    .publish(&delivery)
                    .await
                    .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
                continue;
            }
            self.state.deliver(delivery);
        }
        Ok(())
    }

    fn info(&self) -> &str {
        self.query.get("info").map_or("", String::as_str)
    }
}

enum Refusal {
    NotAnObject,
    Invalid(BTreeMap<String, Vec<String>>),
    Transport(StatusCode),
}

impl From<StatusCode> for Refusal {
    fn from(status: StatusCode) -> Self {
        Self::Transport(status)
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        match self {
            Self::NotAnObject => (
                StatusCode::BAD_REQUEST,
                "The request body must be a JSON object.",
            )
                .into_response(),
            Self::Invalid(errors) => {
                (StatusCode::UNPROCESSABLE_ENTITY, Json(errors)).into_response()
            }
            Self::Transport(status) => status.into_response(),
        }
    }
}

#[derive(Default)]
struct Errors(BTreeMap<String, Vec<String>>);

impl Errors {
    fn add(&mut self, field: &str, reason: &str) {
        let label = field.replace('_', " ");
        self.0
            .entry(field.into())
            .or_default()
            .push(format!("The {label} field {reason}."));
    }

    fn check(self) -> Result<(), Refusal> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(Refusal::Invalid(self.0))
        }
    }

    fn channel(&mut self, field: &str, value: &Value) -> Option<String> {
        match value.as_str() {
            Some(name) if valid_delivery_channel(name) => return Some(name.to_owned()),
            Some(_) => self.add(field, "is invalid"),
            None => self.add(field, "must be a string"),
        }
        None
    }

    fn channels(&mut self, body: &Value) -> Vec<String> {
        match body.get("channels") {
            Some(Value::Array(names)) => names
                .iter()
                .enumerate()
                .filter_map(|(index, name)| self.channel(&format!("channels.{index}"), name))
                .collect(),
            Some(_) => {
                self.add("channels", "must be an array");
                Vec::new()
            }
            None => match body.get("channel") {
                Some(name) => self.channel("channel", name).into_iter().collect(),
                None => {
                    self.add("channels", "is required when channel is not present");
                    self.add("channel", "is required when channels is not present");
                    Vec::new()
                }
            },
        }
    }

    fn delivery(
        &mut self,
        app: &App,
        body: &Value,
        index: Option<usize>,
    ) -> (Delivery, Option<String>) {
        let prefix = index.map_or_else(String::new, |i| format!("batch.{i}."));
        let mut field = |key: &str, required: bool| {
            match body.get(key) {
                None if !required => return None,
                Some(Value::String(text)) if !required || !text.is_empty() => {
                    return Some(text.clone());
                }
                None | Some(Value::Null | Value::String(_)) if required => {
                    self.add(&format!("{prefix}{key}"), "is required")
                }
                _ => self.add(&format!("{prefix}{key}"), "must be a string"),
            }
            None
        };
        let event = field("name", true).unwrap_or_default();
        let data = field("data", true).unwrap_or_default();
        let excluded = field("socket_id", false);
        let info = field("info", false);
        let mut channels = if index.is_some() {
            let key = format!("{prefix}channel");
            match body.get("channel") {
                None | Some(Value::Null) => {
                    self.add(&key, "is required when channels is not present");
                    Vec::new()
                }
                Some(name) => self.channel(&key, name).into_iter().collect(),
            }
        } else {
            self.channels(body)
        };
        channels.sort_unstable();
        channels.dedup();
        (
            Delivery {
                app_id: app.configuration.id.clone(),
                channels,
                event,
                data: Value::String(data),
                excluded,
                user_id: None,
            },
            info,
        )
    }
}

fn json_body(body: &[u8]) -> Result<Value, Refusal> {
    match serde_json::from_slice(body) {
        Ok(value @ Value::Object(_)) => Ok(value),
        _ => Err(Refusal::NotAnObject),
    }
}

async fn event(request: SignedRequest) -> Result<Json<Value>, Refusal> {
    let body = json_body(&request.body)?;
    let mut errors = Errors::default();
    let (delivery, info) = errors.delivery(&request.app, &body, None);
    errors.check()?;
    if delivery.channels.is_empty() {
        return Ok(Json(if info.is_some() {
            json!({"channels": {}})
        } else {
            json!({})
        }));
    }
    let channels = delivery.channels.clone();
    request.dispatch(vec![delivery]).await?;
    let Some(info) = info else {
        return Ok(Json(json!({})));
    };
    let metrics = request.metrics(&channels, None).await?;
    let info = channels
        .into_iter()
        .map(|name| {
            let fields = channel_info(&name, metrics.channels.get(&name), &info, false);
            (name, fields)
        })
        .collect::<Map<_, _>>();
    Ok(Json(json!({"channels": info})))
}

async fn batch(request: SignedRequest) -> Result<Json<Value>, Refusal> {
    let body = json_body(&request.body)?;
    let mut errors = Errors::default();
    let items = match body.get("batch") {
        Some(Value::Array(items)) => items.as_slice(),
        other => {
            errors.add(
                "batch",
                if other.is_none() {
                    "is required"
                } else {
                    "must be an array"
                },
            );
            &[]
        }
    };
    let mut deliveries = Vec::with_capacity(items.len());
    let mut fields = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let (delivery, info) = errors.delivery(&request.app, item, Some(index));
        if let Some(channel) = delivery.channels.first() {
            fields.push((channel.clone(), info));
            deliveries.push(delivery);
        }
    }
    errors.check()?;
    request.dispatch(deliveries).await?;
    let selected: Vec<_> = fields
        .iter()
        .filter(|(_, info)| info.is_some())
        .map(|(name, _)| name.clone())
        .collect();
    if selected.is_empty() {
        return Ok(Json(json!({"batch": {}})));
    }
    let metrics = request.metrics(&selected, None).await?;
    let batch: Vec<_> = fields
        .into_iter()
        .map(|(name, info)| {
            info.map_or_else(
                || json!({}),
                |info| channel_info(&name, metrics.channels.get(&name), &info, false),
            )
        })
        .collect();
    Ok(Json(json!({"batch": batch})))
}

async fn terminate_user(request: SignedRequest) -> Result<Json<Value>, StatusCode> {
    let user = request.user.ok_or(StatusCode::BAD_REQUEST)?;
    #[cfg(feature = "redis")]
    if let Some(publisher) = &request.state.publisher {
        publisher
            .terminate_user(&request.app.configuration.id, &user)
            .await
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        return Ok(Json(json!({})));
    }
    request.app.broker.terminate_user(&user);
    Ok(Json(json!({})))
}

async fn connections(request: SignedRequest) -> Result<Json<Value>, StatusCode> {
    Ok(Json(
        json!({"connections": request.metrics(&[], None).await?.connections}),
    ))
}

async fn channels(request: SignedRequest) -> Result<Json<Value>, StatusCode> {
    let prefix = request.query.get("filter_by_prefix").map(String::as_str);
    let metrics = request.metrics(&[], prefix).await?;
    let info = metrics
        .channels
        .iter()
        .map(|(name, snapshot)| {
            (
                name.clone(),
                channel_info(name, Some(snapshot), request.info(), false),
            )
        })
        .collect::<Map<_, _>>();
    Ok(Json(json!({"channels": info})))
}

async fn channel(request: SignedRequest) -> Result<Json<Value>, StatusCode> {
    let name = request.channel.clone().ok_or(StatusCode::BAD_REQUEST)?;
    let metrics = request.metrics(std::slice::from_ref(&name), None).await?;
    Ok(Json(channel_info(
        &name,
        metrics.channels.get(&name),
        request.info(),
        true,
    )))
}

async fn users(request: SignedRequest) -> Result<(StatusCode, Json<Value>), StatusCode> {
    let name = request.channel.clone().ok_or(StatusCode::BAD_REQUEST)?;
    let metrics = request.metrics(std::slice::from_ref(&name), None).await?;
    let Some(channel) = metrics.channels.get(&name) else {
        return Ok((StatusCode::NOT_FOUND, Json(json!({}))));
    };
    if !name.starts_with("presence-") {
        return Ok((StatusCode::BAD_REQUEST, Json(json!({}))));
    }
    let users: Vec<_> = channel.users.iter().map(|id| json!({"id": id})).collect();
    Ok((StatusCode::OK, Json(json!({"users": users}))))
}

fn channel_info(
    name: &str,
    snapshot: Option<&ChannelMetrics>,
    info: &str,
    occupied: bool,
) -> Value {
    let requested = |field| info.split(',').any(|name| name.trim() == field);
    let mut result = Map::new();
    if occupied || requested("occupied") {
        result.insert("occupied".into(), json!(snapshot.is_some()));
    }
    if let Some(snapshot) = snapshot {
        if name.starts_with("presence-") {
            if requested("user_count") {
                result.insert("user_count".into(), json!(snapshot.users.len()));
            }
        } else if requested("subscription_count") {
            result.insert("subscription_count".into(), json!(snapshot.subscriptions));
        }
        if let Some(cache) = &snapshot.cache
            && requested("cache")
        {
            result.insert("cache".into(), json!(cache));
        }
    }
    Value::Object(result)
}
