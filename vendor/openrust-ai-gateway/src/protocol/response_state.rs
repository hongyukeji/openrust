use std::{convert::Infallible, sync::Arc};

use eventsource_stream::Eventsource as _;
use futures_util::StreamExt as _;
use hmac_sha256::HMAC;
use openrust::{
    cache::limiters::ConcurrencyLease, encryption::Encrypter, http::client, log::LogContext,
    support::facades::Crypt,
};
use openrust_ai::TextProvider;
use serde_json::json;

use crate::{
    billing::Amount,
    gateway::Call,
    usage::{Settlement, UsageStore},
};
use serde::{Deserialize, Serialize};
use serde_json::Map;
use subtle::ConstantTimeEq;

use super::{
    Admission, AiError, Facade as _, Gateway, HttpFuture, HttpResult, Key, Protocol, Request,
    Response, StatusCode, StreamFormat, Target, TextEndpoint, Value, account_state_unavailable,
    admit, authorize, compact, downstream_headers, rename_model,
};

const PREFIX: &str = "resp_or_";
const ITEM_PREFIX: &str = "item_or_";
const PROTOCOL: Protocol = Protocol::OpenAi;

#[derive(Serialize, Deserialize)]
struct Binding {
    model: String,
    upstream: String,
    scope: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attempt: Option<String>,
    #[serde(default)]
    streaming: bool,
}

pub(super) struct State {
    pub(super) store: bool,
    pub(super) background: bool,
    completion_window: Option<&'static str>,
    previous: Option<String>,
}

pub(super) struct Context {
    crypt: Arc<Encrypter>,
    model: String,
    scope: String,
    store: bool,
    previous: Option<String>,
    issued: Option<(String, String)>,
    attempt: Option<String>,
    streaming: bool,
}

pub(super) fn prepare(
    data: &Map<String, Value>,
    enabled: bool,
) -> Result<Option<State>, (&'static str, &'static str)> {
    let background = match data.get("background") {
        None | Some(Value::Null | Value::Bool(false)) => false,
        Some(Value::Bool(true)) => true,
        _ => return Err(("response_background_boolean", "background 须为布尔值")),
    };
    let completion_window = match data.get("background_options") {
        None | Some(Value::Null) => None,
        Some(Value::Object(options)) if background => {
            if options
                .keys()
                .any(|key| !matches!(key.as_str(), "completion_window" | "continuation_id"))
            {
                return Err((
                    "response_background_options_unknown",
                    "background_options 包含未知选项",
                ));
            }
            let window = match options.get("completion_window") {
                None | Some(Value::Null) => None,
                Some(Value::String(window)) if window == "soonest" => None,
                Some(Value::String(window)) if window == "2h" => Some("2h"),
                Some(Value::String(window)) if window == "8h" => Some("8h"),
                _ => {
                    return Err((
                        "response_completion_window_invalid",
                        "completion_window 须为 soonest、2h 或 8h",
                    ));
                }
            };
            if options
                .get("continuation_id")
                .is_some_and(|id| !id.is_null() && id.as_str().is_none_or(str::is_empty))
            {
                return Err((
                    "response_continuation_id_invalid",
                    "continuation_id 须为非空字符串",
                ));
            }
            window
        }
        _ => {
            return Err((
                "response_background_options_invalid",
                "background_options 须为对象且要求 background=true",
            ));
        }
    };
    if completion_window.is_some() {
        if data.get("stream") == Some(&Value::Bool(true)) {
            return Err((
                "response_completion_window_stream",
                "2h 和 8h 完成时间窗仅支持非流式请求",
            ));
        }
        if data.get("service_tier").is_some_and(|tier| {
            !tier.is_null() && !matches!(tier.as_str(), Some("default" | "auto"))
        }) {
            return Err((
                "response_completion_window_tier",
                "2h 和 8h 完成时间窗要求标准服务层级",
            ));
        }
    }
    let store = match data.get("store") {
        None | Some(Value::Null) => background,
        Some(Value::Bool(value)) => *value,
        _ => return Err(("response_store_boolean", "store 须为布尔值")),
    };
    let previous = match data.get("previous_response_id") {
        None | Some(Value::Null) => None,
        Some(Value::String(id)) if token(id).is_some() => Some(id.clone()),
        _ => {
            return Err((
                "response_previous_id_invalid",
                "previous_response_id 须使用当前网关签发的标识",
            ));
        }
    };
    if !store && !background && previous.is_none() {
        return Ok(None);
    }
    if !enabled {
        return Err((
            "response_state_disabled",
            "此公开模型未启用 Responses 持久状态",
        ));
    }
    Ok(Some(State {
        store,
        background,
        completion_window,
        previous,
    }))
}

impl State {
    pub(super) fn allows_item_reference(&self, item: &Value) -> bool {
        self.previous.is_some()
            && item["type"] == "item_reference"
            && item.as_object().is_some_and(|fields| fields.len() == 2)
            && item["id"]
                .as_str()
                .is_some_and(|id| id.starts_with(ITEM_PREFIX))
    }

    pub(super) fn bind(
        &self,
        key: &Key,
        model: &str,
        target: &Target,
        payload: &mut Map<String, Value>,
    ) -> Option<Context> {
        let crypt = Crypt::get_facade_root().ok()?;
        let scope = scope(key, model, target)?;
        if let Some(options) = payload
            .get_mut("background_options")
            .and_then(Value::as_object_mut)
            && let Some(id) = options.get_mut("continuation_id")
            && let Some(value) = id.as_str()
        {
            *id = crate::session_affinity::key(&["background-continuation", &scope, value]).into();
        }
        if self.completion_window.is_some() {
            // 固定 Standard，确保预占的时间窗费率适用于本次实际请求。
            payload.insert("service_tier".into(), "default".into());
        }
        if let Some(id) = &self.previous {
            let binding = read(&crypt, id)?;
            if binding.model != model || binding.scope != scope {
                return None;
            }
            if let Some(items) = payload.get_mut("input").and_then(Value::as_array_mut) {
                for item in items
                    .iter_mut()
                    .filter(|item| item["type"] == "item_reference")
                {
                    let raw = open_cursor(&crypt, &binding, item["id"].as_str()?)?;
                    item["id"] = raw.to_owned().into();
                }
            }
            payload.insert("previous_response_id".into(), binding.upstream.into());
        }
        Some(Context {
            crypt,
            model: model.into(),
            scope,
            store: self.store || self.background,
            previous: self.previous.clone(),
            issued: None,
            attempt: None,
            streaming: false,
        })
    }
}

impl Context {
    pub(super) fn rewrite(&mut self, response: &mut Value, complete: bool) -> bool {
        let Some(fields) = response.as_object_mut() else {
            return false;
        };
        if let Some(previous) = fields
            .get_mut("previous_response_id")
            .filter(|value| !value.is_null())
        {
            *previous = self.previous.clone().into();
        }
        if !self.store {
            return true;
        }
        let Some(id) = fields.get("id").and_then(Value::as_str) else {
            return !complete;
        };
        let Some(public) = self.issue(id) else {
            return false;
        };
        fields.insert("id".into(), public.into());
        true
    }

    pub(super) fn rewrite_event(&mut self, event: &mut Value, complete: bool) -> bool {
        if let Some(response) = event.get_mut("response") {
            if !self.rewrite(response, complete) {
                return false;
            }
        } else if complete && self.store {
            return false;
        }
        if self.store
            && let Some(id) = event.get_mut("response_id")
        {
            let Some(public) = id.as_str().and_then(|id| self.issue(id)) else {
                return false;
            };
            *id = public.into();
        }
        true
    }

    fn issue(&mut self, id: &str) -> Option<String> {
        if let Some((original, public)) = &self.issued {
            return (original == id).then(|| public.clone());
        }
        if !valid_upstream(id) {
            return None;
        }
        let binding = Binding {
            model: self.model.clone(),
            upstream: id.into(),
            scope: self.scope.clone(),
            attempt: self.attempt.clone(),
            streaming: self.streaming,
        };
        let raw = self
            .crypt
            .encrypt_string(&serde_json::to_vec(&binding).ok()?)
            .ok()?;
        let public = format!(
            "{PREFIX}{}",
            raw.trim_end_matches('=')
                .replace('+', "-")
                .replace('/', "_")
        );
        token(&public)?;
        self.issued = Some((id.into(), public.clone()));
        Some(public)
    }
}

fn scope(key: &Key, model: &str, target: &Target) -> Option<String> {
    let namespace = target
        .provider
        .step_text_gateway()?
        .approval_replay_scope()
        .ok()??;
    Some(crate::session_affinity::key(&[
        "responses-state",
        &key.relay_scope(model, target),
        &namespace,
    ]))
}

fn token(id: &str) -> Option<&str> {
    let data = id.strip_prefix(PREFIX)?;
    (id.len() <= 4096
        && !data.is_empty()
        && data
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')))
    .then_some(data)
}

pub(super) fn is_public_id(id: &str) -> bool {
    token(id).is_some()
}

fn valid_upstream(id: &str) -> bool {
    (id.starts_with("resp_")
        && id.len() <= 128
        && id.len() > 5
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')))
        || openrust::support::Str::is_uuid(id, None)
}

fn read(crypt: &Encrypter, id: &str) -> Option<Binding> {
    let mut data = token(id)?.replace('-', "+").replace('_', "/");
    let padding = (4 - data.len() % 4) % 4;
    data.extend(std::iter::repeat_n('=', padding));
    let binding: Binding = serde_json::from_slice(&crypt.decrypt_string(&data).ok()?).ok()?;
    valid_upstream(&binding.upstream).then_some(binding)
}

pub(super) fn get(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(resource(request, Resource::Get))
}

pub(super) fn delete(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(resource(request, Resource::Delete))
}

pub(super) fn cancel(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(resource(request, Resource::Cancel))
}

pub(super) fn input_items(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(resource(request, Resource::InputItems))
}

#[derive(Copy, Clone, PartialEq)]
enum Resource {
    Get,
    Delete,
    Cancel,
    InputItems,
}

fn stream_cursor(query: &str) -> Result<Option<Option<u64>>, (&'static str, &'static str)> {
    let mut streaming = None;
    let mut cursor = None;
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "stream" if streaming.is_none() => {
                streaming = Some(match value.as_ref() {
                    "true" => true,
                    "false" => false,
                    _ => return Err(("response_stream_boolean", "stream 须为布尔值")),
                });
            }
            "starting_after" if cursor.is_none() => {
                cursor =
                    Some(value.parse().map_err(|_| {
                        ("response_cursor_nonnegative", "starting_after 须为非负整数")
                    })?);
            }
            _ => return Err(("response_query_invalid", "响应查询参数无效或重复")),
        }
    }
    match (streaming, cursor) {
        (Some(true), cursor) => Ok(Some(cursor)),
        (_, None) => Ok(None),
        _ => Err((
            "response_cursor_requires_stream",
            "starting_after 需要流式续读",
        )),
    }
}

async fn resource(request: &mut Request, resource: Resource) -> HttpResult {
    let gateway = Gateway::get_facade_root()?;
    let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
        Ok(key) => key,
        Err(response) => return response,
    };
    let query_string = request.uri().query().unwrap_or_default();
    let resume = match resource {
        Resource::Get => match stream_cursor(query_string) {
            Ok(resume) => resume,
            Err((key, fallback)) => {
                return PROTOCOL.error(
                    StatusCode::BAD_REQUEST,
                    "unsupported_parameter",
                    &crate::localization::error(key, fallback),
                );
            }
        },
        Resource::InputItems => None,
        _ if query_string.is_empty() => None,
        _ => {
            return PROTOCOL.error(
                StatusCode::BAD_REQUEST,
                "unsupported_parameter",
                &crate::localization::error(
                    "response_operation_query_unsupported",
                    "此响应操作不支持查询参数",
                ),
            );
        }
    };
    let Some((id, binding, crypt)) = request.route("response_id").and_then(|id| {
        let crypt = Crypt::get_facade_root().ok()?;
        Some((id, read(&crypt, id)?, crypt))
    }) else {
        return not_found();
    };
    let Some(model) = gateway
        .models
        .get(&binding.model)
        .filter(|model| model.responses_state && key.allows_model(&binding.model))
    else {
        return not_found();
    };
    let Some((target, _)) =
        model
            .targets_for(TextEndpoint::Responses, &key)
            .find(|(target, endpoint)| {
                *endpoint == TextEndpoint::Responses
                    && target.provider.supports_response_state()
                    && scope(&key, &binding.model, target).as_ref() == Some(&binding.scope)
            })
    else {
        return not_found();
    };
    if resource == Resource::Cancel && binding.attempt.is_none() {
        return PROTOCOL.error(
            StatusCode::BAD_REQUEST,
            "unsupported_state",
            &crate::localization::error(
                "response_cancel_requires_background",
                "只有后台响应可取消",
            ),
        );
    }
    let background_store = if binding.attempt.is_some() {
        let Some(store) = &gateway.usage_store else {
            return storage_error();
        };
        Some(store)
    } else {
        None
    };
    if resume.is_some() && (!binding.streaming || binding.attempt.is_none()) {
        return PROTOCOL.error(
            StatusCode::BAD_REQUEST,
            "unsupported_state",
            &crate::localization::error(
                "response_resume_requires_background_stream",
                "只有流式创建的后台响应可续读",
            ),
        );
    }
    if resource == Resource::Delete
        && let Some((store, attempt)) = background_store.zip(binding.attempt.as_deref())
    {
        match store
            .background_pending(attempt, &background_resource(&binding.upstream))
            .await
        {
            Ok(false) => {}
            Ok(true) => {
                return PROTOCOL.error(
                    StatusCode::CONFLICT,
                    "response_pending",
                    &crate::localization::error(
                        "response_pending",
                        "请先查询后台响应终态或取消响应",
                    ),
                );
            }
            Err(_) => return storage_error(),
        }
    }
    let query = if resource == Resource::InputItems {
        match items_query(request, &crypt, &binding) {
            Ok(query) => query,
            Err((key, fallback)) => {
                return PROTOCOL.error(
                    StatusCode::BAD_REQUEST,
                    "invalid_request",
                    &crate::localization::error(key, fallback),
                );
            }
        }
    } else {
        Vec::new()
    };
    if let Some(response) = admit(&key, PROTOCOL).await? {
        return Ok(response);
    }
    let mut lease = if let Some(account) = &target.account {
        match account
            .acquire(gateway.account_cache_store.as_deref())
            .await
        {
            Ok(Admission::Allowed(lease)) => lease,
            Ok(Admission::Busy) => {
                return PROTOCOL.error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "upstream_busy",
                    &crate::localization::error("upstream_busy", "上游连接并发槽位已满"),
                );
            }
            Err(_) => return account_state_unavailable(PROTOCOL),
        }
    } else {
        None
    };
    let result = match resource {
        Resource::Get if resume.is_some() => {
            target
                .provider
                .stream_response_resource(&binding.upstream, resume.flatten())
                .await
        }
        Resource::Get | Resource::Delete => {
            target
                .provider
                .response_resource(&binding.upstream, resource == Resource::Delete)
                .await
        }
        Resource::Cancel => target.provider.cancel_response(&binding.upstream).await,
        Resource::InputItems => {
            target
                .provider
                .response_input_items(&binding.upstream, &query)
                .await
        }
    };
    if resume.is_none()
        && let Some(lease) = lease.take()
    {
        let _ = lease.release().await;
    }
    let reply = match result {
        Ok(reply) => reply,
        Err(AiError::Timeout) => {
            return PROTOCOL.error(
                StatusCode::GATEWAY_TIMEOUT,
                "upstream_timeout",
                &crate::localization::error("upstream_timeout", "上游请求超时"),
            );
        }
        Err(_) => {
            return PROTOCOL.error(
                StatusCode::BAD_GATEWAY,
                "upstream_error",
                &crate::localization::error("upstream_connection_failed", "上游连接失败"),
            );
        }
    };
    match reply.status() {
        StatusCode::NOT_FOUND => return not_found(),
        StatusCode::GONE if resource == Resource::Get => {
            if let Some((store, attempt)) = background_store.zip(binding.attempt.as_deref())
                && expire_background(store, attempt, &binding.upstream)
                    .await
                    .is_err()
            {
                return storage_error();
            }
            return PROTOCOL.error(
                StatusCode::GONE,
                "response_gone",
                &crate::localization::error("response_gone", "上游响应已不可获取"),
            );
        }
        status if !status.is_success() => {
            return PROTOCOL.error(
                if status.is_client_error() || status.is_server_error() {
                    status
                } else {
                    StatusCode::BAD_GATEWAY
                },
                "upstream_error",
                &crate::localization::error("response_upstream_failed", "上游未能处理持久响应请求"),
            );
        }
        _ => {}
    }
    if let Some(cursor) = resume {
        let context = Context {
            crypt,
            model: binding.model.clone(),
            scope: binding.scope,
            store: true,
            previous: None,
            issued: Some((binding.upstream.clone(), id.into())),
            attempt: binding.attempt,
            streaming: true,
        };
        let compact_context = model
            .supports_for(TextEndpoint::CompactResponses, &key)
            .then(|| compact::Context::new(&key, &context.model, target))
            .flatten();
        return stream_background(
            reply,
            target.provider.clone(),
            context,
            compact_context,
            background_store.expect("后台响应需要用量存储").clone(),
            BackgroundStream::Resume {
                id: binding.upstream,
                cursor,
                lease,
            },
        );
    }
    let mut data = reply.json::<Value>().unwrap_or(Value::Null);
    let mut context = model
        .supports_for(TextEndpoint::CompactResponses, &key)
        .then(|| compact::Context::new(&key, &binding.model, target))
        .flatten();
    if resource == Resource::InputItems {
        if !protect_items(&mut data, &binding, &crypt, context.as_mut()) {
            return malformed();
        }
    } else {
        if data["id"].as_str() != Some(binding.upstream.as_str()) {
            return malformed();
        }
        let settlement = background_store
            .zip(binding.attempt.as_deref())
            .filter(|_| matches!(resource, Resource::Get | Resource::Cancel))
            .map(|(store, attempt)| (store, attempt, data.clone()));
        if !compact::protect_output(&mut data, context.as_mut(), true) {
            return malformed();
        }
        if let Some((store, attempt, original)) = settlement
            && let Err(error) = finish_background(
                store,
                attempt,
                &binding.upstream,
                &original,
                target.provider.as_ref(),
            )
            .await
        {
            return error;
        }
        data["id"] = id.into();
        if let Some(previous) = data.get_mut("previous_response_id") {
            *previous = Value::Null;
        }
        rename_model(&mut data, &binding.model);
    }
    Response::json(reply.status(), data)
        .map(|response| response.with_headers(downstream_headers(reply.headers())))
}

enum BackgroundStream {
    Create(Box<Call>, String),
    Resume {
        id: String,
        cursor: Option<u64>,
        lease: Option<ConcurrencyLease>,
    },
}

pub(super) fn stream_background_create(
    upstream: client::Response,
    target: &Target,
    mut context: Context,
    compact_context: Option<compact::Context>,
    call: Call,
    store: &UsageStore,
) -> HttpResult {
    context.attempt = call.attempt_id().map(str::to_owned);
    context.streaming = true;
    let Some(identity) = background_target(target) else {
        return malformed();
    };
    stream_background(
        upstream,
        target.provider.clone(),
        context,
        compact_context,
        store.clone(),
        BackgroundStream::Create(Box::new(call), identity),
    )
}

fn stream_background(
    upstream: client::Response,
    provider: Arc<dyn TextProvider>,
    mut context: Context,
    mut compact_context: Option<compact::Context>,
    store: UsageStore,
    mode: BackgroundStream,
) -> HttpResult {
    let status = upstream.status();
    let mut headers = downstream_headers(upstream.headers());
    let is_sse = upstream
        .headers()
        .get(http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("text/event-stream"));
    let (true, Ok(body), Some(attempt)) = (is_sse, upstream.into_stream(), context.attempt.clone())
    else {
        return malformed();
    };
    headers.insert(
        http::header::CONTENT_TYPE,
        http::HeaderValue::from_static("text/event-stream"),
    );
    let error = PROTOCOL.stream_error_body();
    let stream = async_stream::stream! {
        let (mut call, mut id, mut cursor, _lease) = match mode {
            BackgroundStream::Create(call, identity) => (Some((call, identity)), None, None, None),
            BackgroundStream::Resume { id, cursor, lease } => (None, Some(id), cursor, lease),
        };
        let mut format = StreamFormat::EventSource;
        let mut events = body.eventsource();
        while let Some(event) = events.next().await {
            let Ok(event) = event else { break };
            let Ok(mut data) = serde_json::from_str::<Value>(&event.data) else { break };
            if data["type"] == "keepalive" {
                yield Ok::<_, Infallible>(format.event(event, &data));
                continue;
            }
            let Some(sequence) = data["sequence_number"].as_u64() else { break };
            if cursor.is_some_and(|cursor| sequence <= cursor) {
                continue;
            }
            cursor = Some(sequence);
            let terminal = match data["type"].as_str() {
                Some("response.completed") => Some("completed"),
                Some("response.failed") => Some("failed"),
                Some("response.incomplete") => Some("incomplete"),
                Some("response.cancelled") => Some("cancelled"),
                Some(kind) if kind.starts_with("response.") && event.event != "error" => None,
                _ => break,
            };
            if id.is_none() {
                if data["type"] != "response.created" || data["response"]["object"] != "response" {
                    break;
                }
                let Some(original) = data["response"]["id"].as_str().filter(|id| valid_upstream(id)) else { break };
                let Some((call, identity)) = call.as_mut() else { break };
                if !call.park_background(&background_resource(original), identity).await {
                    break;
                }
                id = Some(original.to_owned());
            }
            let original = id.as_deref().expect("后台响应已获得上游标识");
            let terminal_response = if let Some(expected) = terminal {
                let response = &data["response"];
                if response["id"] != original || response["status"] != expected {
                    break;
                }
                Some(response.clone())
            } else {
                None
            };
            if !compact::protect_event(&mut data, compact_context.as_mut())
                || !context.rewrite_event(&mut data, terminal.is_some())
            {
                break;
            }
            if let Some(response) = terminal_response
                && finish_background(&store, &attempt, original, &response, provider.as_ref()).await.is_err()
            {
                break;
            }
            if let Some(response) = data.get_mut("response") {
                rename_model(response, &context.model);
            }
            rename_model(&mut data, &context.model);
            yield Ok(format.event(event, &data));
            if terminal.is_some() {
                return;
            }
        }
        // 已登记的后台请求等待续读或 JSON 查询观察其终态。
        if let Some((call, _)) = call.as_mut() && id.is_none() {
            call.outcome("incomplete_stream");
            call.settle().await;
        }
        yield Ok(format.error(&error));
    };
    Ok(Response::stream(status, stream).with_headers(headers))
}

pub(super) async fn respond_background(
    upstream: client::Response,
    target: &Target,
    mut context: Context,
    mut compact_context: Option<compact::Context>,
    mut call: Call,
    store: &UsageStore,
) -> HttpResult {
    let status = upstream.status();
    let headers = downstream_headers(upstream.headers());
    let Some(mut data) = upstream.json::<Value>().ok() else {
        call.outcome("invalid_upstream_response");
        return malformed();
    };
    if data["object"] != "response" {
        call.outcome("invalid_upstream_response");
        return malformed();
    }
    let Some(id) = data["id"]
        .as_str()
        .filter(|id| valid_upstream(id))
        .map(str::to_owned)
    else {
        call.outcome("invalid_upstream_response");
        return malformed();
    };
    let Some(attempt) = call.attempt_id().map(str::to_owned) else {
        return storage_error();
    };
    let Some(identity) = background_target(target) else {
        return malformed();
    };
    if !call
        .park_background(&background_resource(&id), &identity)
        .await
    {
        return storage_error();
    }
    call.release().await;
    context.attempt = Some(attempt.clone());
    let original = data.clone();
    if !compact::protect_output(&mut data, compact_context.as_mut(), true)
        || !context.rewrite(&mut data, true)
    {
        return malformed();
    }
    if let Err(error) =
        finish_background(store, &attempt, &id, &original, target.provider.as_ref()).await
    {
        return error;
    }
    rename_model(&mut data, &context.model);
    Response::json(status, data).map(|response| response.with_headers(headers))
}

fn background_resource(id: &str) -> String {
    format!("openai-response:{id}")
}

fn background_target(target: &Target) -> Option<String> {
    let namespace = target
        .provider
        .step_text_gateway()?
        .approval_replay_scope()
        .ok()??;
    Some(crate::session_affinity::key(&[
        "background-response",
        &target.provider_name,
        &target.upstream_model,
        &namespace,
    ]))
}

pub(crate) async fn recover_background(
    gateway: &Gateway,
    limit: u64,
) -> openrust::database::DatabaseResult<Value> {
    use crate::managed_keys::{integer, now, text};
    use openrust::database::DatabaseError;

    let store = gateway
        .usage_store
        .as_ref()
        .ok_or(DatabaseError::InvalidQuery("未启用网关用量记录"))?;
    let mut settled = 0;
    let mut unavailable = 0;
    let mut missing = 0;
    let mut expired = 0;
    let mut pending = 0;
    for row in store.background_due(now(), limit).await? {
        let attempt = text(&row, "id")?;
        let resource = text(&row, "resource_id")?;
        let identity = text(&row, "background_target")?;
        let due = integer(&row, "background_poll_at")?.ok_or(DatabaseError::InvalidScalar)?;
        if !store
            .claim_background(&attempt, due, now().saturating_add(60))
            .await?
        {
            continue;
        }
        let Some(id) = resource
            .strip_prefix("openai-response:")
            .filter(|id| valid_upstream(id))
        else {
            unavailable += 1;
            continue;
        };
        let Some(target) = gateway
            .models
            .get(&text(&row, "model")?)
            .into_iter()
            .flat_map(|model| model.background_targets())
            .find(|target| background_target(target).as_deref() == Some(identity.as_str()))
        else {
            unavailable += 1;
            continue;
        };
        let lease = if let Some(account) = &target.account {
            match account
                .acquire(gateway.account_cache_store.as_deref())
                .await
            {
                Ok(Admission::Allowed(lease)) => lease,
                _ => {
                    unavailable += 1;
                    continue;
                }
            }
        } else {
            None
        };
        let response = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            target.provider.response_resource(id, false),
        )
        .await;
        if let Some(lease) = lease {
            let _ = lease.release().await;
        }
        let Ok(Ok(response)) = response else {
            unavailable += 1;
            continue;
        };
        match response.status() {
            StatusCode::NOT_FOUND => {
                // 404 可能是暂时缺失，保留轮询及预占。
                missing += 1;
                continue;
            }
            StatusCode::GONE => {
                expire_background(store, &attempt, id).await?;
                expired += 1;
                continue;
            }
            _ => {}
        }
        let Ok(data) = response.json::<Value>() else {
            unavailable += 1;
            continue;
        };
        if !response.status().is_success() || data["id"] != id {
            unavailable += 1;
            continue;
        }
        match finish_background(store, &attempt, id, &data, target.provider.as_ref()).await {
            Ok(true) => settled += 1,
            Ok(false) => pending += 1,
            Err(_) => unavailable += 1,
        }
    }
    Ok(
        json!({"settled": settled, "pending": pending, "missing": missing,
            "expired": expired, "unavailable": unavailable}),
    )
}

async fn expire_background(
    store: &UsageStore,
    attempt: &str,
    id: &str,
) -> openrust::database::DatabaseResult<()> {
    // 410 结束轮询。供应商用量和费用留待账单确认。
    let settlement = Settlement::from_context(
        "background_expired",
        &LogContext::from_iter([("upstream_endpoint".into(), json!("responses"))]),
        true,
    );
    store
        .finish_background(attempt, &background_resource(id), settlement)
        .await
}

async fn finish_background(
    store: &UsageStore,
    attempt: &str,
    id: &str,
    data: &Value,
    provider: &dyn TextProvider,
) -> Result<bool, HttpResult> {
    if data["object"] != "response" {
        return Err(malformed());
    }
    let outcome = match data["status"].as_str() {
        Some("queued" | "in_progress") => return Ok(false),
        Some("completed") => "completed",
        Some("failed") => "background_failed",
        Some("cancelled") => "background_cancelled",
        Some("incomplete") => "background_incomplete",
        _ => return Err(malformed()),
    };
    let mut context = LogContext::new();
    context.insert("upstream_endpoint".into(), json!("responses"));
    if let Some(model) = data["model"]
        .as_str()
        .filter(|model| crate::gateway::valid_reported_identifier(model))
    {
        context.insert("reported_model".into(), json!(model));
    }
    let usage = provider
        .normalize_reported_usage(&data["usage"])
        .unwrap_or_default();
    for (field, count) in [
        ("input_tokens", usage.prompt_tokens),
        ("output_tokens", usage.completion_tokens),
        ("cached_input_tokens", usage.cache_read_input_tokens),
        ("cache_write_input_tokens", usage.cache_write_input_tokens),
        ("reasoning_tokens", usage.reasoning_tokens),
    ] {
        if let Some(count) = count.and_then(|count| i64::try_from(count).ok()) {
            context.insert(field.into(), json!(count));
        }
    }
    // 终态的上游用量可确认为成本。失败、取消和不完整响应不产生下游应收。
    context.insert("confirmed_error_usage".into(), json!(true));
    let mut settlement = Settlement::from_context(outcome, &context, true);
    settlement.reported_cost_usd = usage.cost_in_usd_ticks.map(Amount::from_usd_ticks);
    if (outcome == "completed" && settlement.state != "final")
        || (settlement.state == "partial" && settlement.reported_cost_usd.is_none())
    {
        // 已返回的部分计数还不足以核算费用，继续等待上游补报用量。
        return Ok(false);
    }
    store
        .finish_background(attempt, &background_resource(id), settlement)
        .await
        .map(|()| true)
        .map_err(|_| storage_error())
}

fn storage_error() -> HttpResult {
    PROTOCOL.error(
        StatusCode::SERVICE_UNAVAILABLE,
        "usage_unavailable",
        &crate::localization::error("response_usage_storage_failed", "后台响应用量暂无法持久化"),
    )
}

fn item_signature(key: &[u8], binding: &Binding, item: &str) -> String {
    let message = crate::session_affinity::key(&[
        "responses-input-item",
        &binding.scope,
        &binding.upstream,
        item,
    ]);
    let signature: sha2::digest::Output<sha2::Sha256> = HMAC::mac(message, key).into();
    format!("{signature:x}")
}

fn open_cursor<'a>(crypt: &Encrypter, binding: &Binding, cursor: &'a str) -> Option<&'a str> {
    let (item, signature) = cursor.strip_prefix(ITEM_PREFIX)?.split_once('.')?;
    if !valid_item_id(item) || signature.len() != 64 {
        return None;
    }
    crypt
        .get_all_keys()
        .into_iter()
        .any(|key| {
            bool::from(
                signature
                    .as_bytes()
                    .ct_eq(item_signature(key, binding, item).as_bytes()),
            )
        })
        .then_some(item)
}

fn items_query(
    request: &Request,
    crypt: &Encrypter,
    binding: &Binding,
) -> Result<Vec<(String, String)>, (&'static str, &'static str)> {
    let mut query = Vec::<(String, String)>::new();
    let mut includes = 0;
    for (name, value) in
        url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
    {
        let name = name.as_ref();
        if name != "include" && name != "include[]" && query.iter().any(|(key, _)| key == name) {
            return Err(("response_items_query_duplicate", "输入条目查询参数重复"));
        }
        match name {
            "after" => {
                let item = open_cursor(crypt, binding, &value).ok_or((
                    "response_items_cursor_invalid",
                    "after 须使用此响应的输入条目标识",
                ))?;
                query.push((name.into(), item.into()));
            }
            "limit"
                if value
                    .parse::<u8>()
                    .is_ok_and(|limit| (1..=100).contains(&limit)) =>
            {
                query.push((name.into(), value.into_owned()));
            }
            "order" if matches!(value.as_ref(), "asc" | "desc") => {
                query.push((name.into(), value.into_owned()));
            }
            "include" | "include[]"
                if matches!(
                    value.as_ref(),
                    "file_search_call.results"
                        | "web_search_call.results"
                        | "web_search_call.action.sources"
                        | "message.input_image.image_url"
                        | "computer_call_output.output.image_url"
                        | "code_interpreter_call.outputs"
                        | "reasoning.encrypted_content"
                        | "message.output_text.logprobs"
                ) =>
            {
                includes += 1;
                if includes > 8 {
                    return Err(("response_items_includes_exceeded", "include 字段过多"));
                }
                query.push(("include".into(), value.into_owned()));
            }
            _ => return Err(("response_items_query_invalid", "输入条目查询参数无效")),
        }
    }
    Ok(query)
}

fn valid_item_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn protect_items(
    data: &mut Value,
    binding: &Binding,
    crypt: &Encrypter,
    mut compact: Option<&mut compact::Context>,
) -> bool {
    if data["object"] != "list" || !data["has_more"].is_boolean() {
        return false;
    }
    let first = data["first_id"].clone();
    let last = data["last_id"].clone();
    let Some(items) = data["data"].as_array_mut() else {
        return false;
    };
    if items.is_empty() {
        return first.is_null() && last.is_null() && data["has_more"] == false;
    }
    if items.len() > 100 || items[0]["id"] != first || items[items.len() - 1]["id"] != last {
        return false;
    }
    for item in items.iter_mut() {
        let Some(raw) = item["id"].as_str().filter(|id| valid_item_id(id)) else {
            return false;
        };
        let public = format!(
            "{ITEM_PREFIX}{raw}.{}",
            item_signature(crypt.get_key(), binding, raw)
        );
        let upstream_id = item["id"].clone();
        item["id"] = public.into();
        if !compact::protect_list_item(item, compact.as_deref_mut(), upstream_id) {
            return false;
        }
    }
    let first = items[0]["id"].clone();
    let last = items[items.len() - 1]["id"].clone();
    data["first_id"] = first;
    data["last_id"] = last;
    true
}

fn malformed() -> HttpResult {
    PROTOCOL.error(
        StatusCode::BAD_GATEWAY,
        "invalid_upstream_response",
        &crate::localization::error("response_upstream_invalid", "上游未返回有效的持久响应资源"),
    )
}

fn not_found() -> HttpResult {
    PROTOCOL.error(
        StatusCode::NOT_FOUND,
        "response_not_found",
        &crate::localization::error("response_not_found", "响应不可用"),
    )
}
