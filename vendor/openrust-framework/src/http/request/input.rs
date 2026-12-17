use std::{
    borrow::Cow,
    collections::BTreeMap,
    io,
    sync::{Arc, OnceLock},
};

use axum::body::Bytes;
use futures_util::{StreamExt as _, stream};
use serde_json::{Map, Value};
use tokio::io::AsyncWriteExt as _;

use crate::http::{
    Body, HttpError, Method, Request, UploadedFile, UploadedFileValue, body::StreamedForm,
    is_body_timeout, is_length_limit_error, middleware::BodyLimits,
};
use crate::support::{
    Arr, ArrayKey, BackedEnum, Collection, EnumBacking as _, Fluent, InputDate, Stringable,
    calendar, data_get, facades::Config, frozen_utc_now, input_scalars,
};
use crate::validation::{InputNumber, request_input_numbers};

use super::{query, variables::VariableBag};

mod multipart_preview;
mod mutation;

const DEFAULT_BODY_BYTES: usize = 2 * 1024 * 1024;
const MAX_MULTIPART_HEADER_BYTES: u64 = 16 * 1024;
const DEFAULT_UPLOAD_BYTES: usize = 16 * 1024 * 1024;
const DEFAULT_FORM_FIELDS: usize = 1000;
const DEFAULT_MULTIPART_FILES: usize = 20;

type InputTransform = dyn Fn(&mut Value) -> Result<(), HttpError> + Send + Sync;

#[derive(Clone, Default)]
struct InputTransforms(Vec<Arc<InputTransform>>);

#[derive(Clone)]
pub(super) enum InputFailure {
    Invalid,
    Limit,
    TimedOut,
    UploadIo(Arc<io::Error>),
}

impl From<io::Error> for InputFailure {
    fn from(error: io::Error) -> Self {
        Self::UploadIo(Arc::new(error))
    }
}

impl From<axum::Error> for InputFailure {
    fn from(error: axum::Error) -> Self {
        Self::from_body_error(&error)
    }
}

impl InputFailure {
    fn from_body_error(error: &(dyn std::error::Error + 'static)) -> Self {
        if is_length_limit_error(error) {
            Self::Limit
        } else if is_body_timeout(error) {
            Self::TimedOut
        } else {
            Self::Invalid
        }
    }
}

impl From<InputFailure> for HttpError {
    fn from(error: InputFailure) -> Self {
        match error {
            InputFailure::Invalid => Self::InvalidRequest,
            InputFailure::Limit => Self::PayloadTooLarge,
            InputFailure::TimedOut => Self::BodyTimedOut,
            InputFailure::UploadIo(source) => Self::Internal {
                source: Box::new(source),
            },
        }
    }
}

impl From<HttpError> for InputFailure {
    fn from(error: HttpError) -> Self {
        match error {
            HttpError::PayloadTooLarge => Self::Limit,
            HttpError::BodyTimedOut => Self::TimedOut,
            _ => Self::Invalid,
        }
    }
}

#[derive(Clone, Default)]
pub(super) enum RawBody {
    #[default]
    Unread,
    Ready(Bytes),
    Multipart(Bytes),
    StreamedMultipart(usize),
    Failed(InputFailure),
}

#[derive(Clone, Copy)]
pub(super) enum LoadedBodyInput {
    Bytes,
    Form,
}

#[derive(Clone)]
pub(super) enum JsonDocument {
    Empty,
    Value(Value, Option<Vec<Vec<String>>>),
}

impl JsonDocument {
    pub(super) fn replacement(value: Value) -> Self {
        Self::Value(value, None)
    }

    fn input_value(&self) -> Result<&Value, HttpError> {
        static EMPTY: Value = Value::Array(Vec::new());
        match self {
            Self::Empty | Self::Value(Value::Null, _) => Ok(&EMPTY),
            Self::Value(value, _) if value.is_object() || value.is_array() => Ok(value),
            Self::Value(..) => Err(HttpError::InvalidRequest),
        }
    }
}

pub(crate) struct JsonDecodeInput<'a> {
    pub(crate) value: Cow<'a, Value>,
    pub(crate) original: Option<(&'a [u8], &'a [Vec<String>])>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct FormLimits {
    pub(super) parts: usize,
    fields: usize,
    files: usize,
    text_bytes_per_part: usize,
}

impl Default for FormLimits {
    fn default() -> Self {
        Self {
            parts: query::DEFAULT_FIELD_LIMIT,
            fields: DEFAULT_FORM_FIELDS,
            files: DEFAULT_MULTIPART_FILES,
            text_bytes_per_part: usize::MAX,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct FormCounts {
    parts: usize,
    fields: usize,
    largest_text_part: usize,
    text_bytes: usize,
}

#[derive(Clone)]
pub(super) struct Payload {
    fields: Value,
    file_indices: Value,
    files: Vec<UploadedFile>,
    counts: FormCounts,
    pub(super) multipart: bool,
}

#[derive(Clone, Copy)]
enum InputSource {
    Json,
    Query,
    Form,
}

impl Payload {
    fn fields(fields: Value, count: usize) -> Self {
        Self {
            fields,
            file_indices: Value::Array(Vec::new()),
            files: Vec::new(),
            counts: FormCounts {
                fields: count,
                parts: count,
                ..FormCounts::default()
            },
            multipart: false,
        }
    }

    fn fits(&self, limits: FormLimits) -> bool {
        self.counts.fields <= limits.fields
            && self.counts.parts <= limits.parts
            && self.files.len() <= limits.files
            && self.counts.largest_text_part <= limits.text_bytes_per_part
    }
}

impl Request {
    /// 原始载荷不合并 URL 查询参数；空表单回退到 JSON 请求体。
    pub async fn get_payload(&mut self) -> Result<Value, HttpError> {
        if let Some(fields) = &self.form_input
            && (fields.as_object().is_some_and(|fields| !fields.is_empty())
                || fields.as_array().is_some_and(|fields| !fields.is_empty()))
        {
            return Ok(fields.clone());
        }
        let media = self
            .headers()
            .get(::http::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .split(';')
            .next()
            .unwrap_or_default();
        let multipart = media == "multipart/form-data";
        if matches!(
            media,
            "application/x-www-form-urlencoded" | "multipart/form-data"
        ) {
            let fields = self.form_values().await?;
            if multipart
                || fields.as_object().is_some_and(|fields| !fields.is_empty())
                || fields.as_array().is_some_and(|fields| !fields.is_empty())
            {
                return Ok(fields.clone());
            }
        }
        let bytes = self.body_bytes().await?;
        if bytes.is_empty() {
            return Ok(Value::Array(Vec::new()));
        }
        enforce_json_key_budget(&bytes, self.json_key_limit())?;
        let value = crate::http::parse_json_value(&bytes).map_err(|_| HttpError::InvalidRequest)?;
        if !value.is_object() && !value.is_array() {
            return Err(HttpError::InvalidRequest);
        }
        Ok(value)
    }

    /// 读取原始表单字段，保留正文的值，供需要转发协议内容的端点使用。
    pub async fn raw_form_fields(&mut self) -> Result<&Value, HttpError> {
        Ok(&self.payload().await?.fields)
    }

    /// Returns already-decoded input for diagnostics without polling the request body.
    pub fn input_snapshot(&self) -> Option<Value> {
        self.snapshot_with(Value::clone)
    }

    pub(super) fn snapshot_with(&self, mut copy: impl FnMut(&Value) -> Value) -> Option<Value> {
        let fields = match self.input_source().ok()? {
            InputSource::Query => {
                return Some(self.query_values().ok().map(copy).unwrap_or_else(empty));
            }
            InputSource::Json => self
                .json_input
                .as_ref()?
                .as_ref()
                .ok()?
                .input_value()
                .ok()?,
            InputSource::Form => match self.form_input.as_ref() {
                Some(fields) => fields,
                None => &self.payload_input.as_ref()?.as_ref().ok()?.fields,
            },
        };
        let mut body = copy(fields);
        let query = self.query_values().ok().map(copy).unwrap_or_else(empty);
        // 正文中因回填额度被省略的字段也不能被同名查询参数替换。
        if let (Value::Array(original), Value::Array(selected), Value::Array(extra)) =
            (fields, &mut body, &query)
        {
            if selected.len() < original.len() || extra.is_empty() {
                return Some(body);
            }
            return Some(union(body, query));
        }
        let mut selected = as_fields(body);
        for (key, value) in as_fields(query) {
            if child(fields, &key).is_none() {
                selected.insert(key, value);
            }
        }
        Some(Value::Object(selected))
    }

    pub(crate) async fn old_input(&mut self) -> Result<Value, HttpError> {
        self.source_values(self.input_source()?).await?;
        self.query_values()?;
        Ok(self.bounded_snapshot().unwrap_or_else(empty))
    }
    /// 仅使用已读取的正文和已解析的上传文件构造诊断快照。
    pub(crate) fn observed_input_snapshot(&self) -> Option<Value> {
        let plain_text = self
            .headers()
            .get(::http::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.to_ascii_lowercase().starts_with("text/plain"));
        if plain_text {
            let (RawBody::Ready(bytes) | RawBody::Multipart(bytes)) = &self.raw_input else {
                return None;
            };
            return std::str::from_utf8(bytes)
                .ok()
                .map(|text| Value::String(text.to_owned()));
        }

        let input = self.input_snapshot()?;
        let Some(payload) = self
            .payload_input
            .as_ref()
            .and_then(|payload| payload.as_ref().ok())
            .filter(|payload| !payload.files.is_empty())
        else {
            return Some(input);
        };
        let files = Collection::from_value(payload.upload_metadata(&payload.file_indices));
        let merged = Collection::from_value(input.clone())
            .replace_recursive(files)
            .and_then(|fields| fields.to_array())
            .unwrap_or(input);
        Some(merged)
    }

    pub(crate) async fn apply_method_override(&mut self) -> Result<(), HttpError> {
        let policy = self
            .extensions()
            .get::<crate::http::MethodOverride>()
            .cloned()
            .unwrap_or_default();
        if self.method() != Method::POST
            || (!policy.uses_native_rules() && self.streaming_body_limit.is_some())
            || policy.allowed().is_some_and(|methods| methods.is_empty())
        {
            return Ok(());
        }

        let header = match self.headers().get("x-http-method-override") {
            Some(header) => match header.to_str() {
                Ok(value) => Some(value),
                Err(_) if policy.uses_native_rules() => None,
                Err(_) => return Err(HttpError::InvalidRequest),
            },
            None => None,
        }
        .filter(|method| policy.uses_native_rules() || !matches!(*method, "" | "0"));
        let method = match header {
            Some(header) => Some(header.to_ascii_uppercase()),
            None if policy.parameter => {
                self.method_override_field(policy.uses_native_rules())
                    .await?
            }
            None => None,
        };
        let Some(method) = method else { return Ok(()) };

        if matches!(
            method.as_str(),
            "GET" | "HEAD" | "CONNECT" | "TRACE" | "POST"
        ) {
            return Ok(());
        }
        if policy
            .allowed()
            .is_some_and(|methods| !methods.iter().any(|allowed| allowed.as_str() == method))
        {
            return Ok(());
        }
        if method.is_empty() || !method.bytes().all(|byte| byte.is_ascii_uppercase()) {
            return Err(HttpError::InvalidRequest);
        }
        let method =
            Method::from_bytes(method.as_bytes()).map_err(|_| HttpError::InvalidRequest)?;
        self.real_method = Some(std::mem::replace(&mut self.parts.method, method));
        Ok(())
    }

    async fn method_override_field(&mut self, native: bool) -> Result<Option<String>, HttpError> {
        let field = if self.streaming_body_limit.is_some() {
            None
        } else {
            self.body_method_override_field(native).await?
        };
        let field = if native {
            field.filter(Value::is_string)
        } else {
            field
        };
        let value = match field {
            Some(value) => Some(value),
            None => self.query(Some("_method"))?,
        };
        match value.as_ref().and_then(Value::as_str) {
            Some(method) => Ok(Some(method.to_ascii_uppercase())),
            None if value.is_none() || native => Ok(None),
            None => Err(HttpError::InvalidRequest),
        }
    }

    async fn body_method_override_field(
        &mut self,
        native: bool,
    ) -> Result<Option<Value>, HttpError> {
        let content_type = self
            .headers()
            .get(::http::header::CONTENT_TYPE)
            .and_then(|header| header.to_str().ok())
            .unwrap_or_default();
        let media = content_type.split(';').next().unwrap_or_default().trim();
        let multipart = media.eq_ignore_ascii_case("multipart/form-data");
        if multipart && matches!(self.raw_input, RawBody::Unread) {
            return self.peek_multipart_field("_method").await;
        }

        let inspectable = !native
            || matches!(self.raw_input, RawBody::Ready(_) | RawBody::Multipart(_))
            || self.declared_content_length().is_some()
            || self.buffer_limit() == usize::MAX;
        let form = multipart || media.eq_ignore_ascii_case("application/x-www-form-urlencoded");
        if inspectable && form && !self.declared_body_exceeds(self.buffer_limit()) {
            return Ok(self.payload().await?.fields.get("_method").cloned());
        }
        Ok(None)
    }

    pub(crate) async fn forgery_token_input(&mut self) -> Result<Option<Value>, HttpError> {
        if matches!(self.raw_input, RawBody::Unread) && self.is_multipart_content_type() {
            return match self.peek_multipart_field("_token").await? {
                Some(value) => Ok(Some(value)),
                None => self.query(Some("_token")),
            };
        }
        self.input(Some("_token")).await
    }

    async fn peek_multipart_field(&mut self, name: &str) -> Result<Option<Value>, HttpError> {
        let content_type = self.header("content-type").unwrap_or_default().to_owned();
        self.raw_input = RawBody::Failed(InputFailure::Invalid);
        let peeked = multipart_preview::peek_field(self.take_raw_body(), &content_type, name).await;
        match peeked {
            Ok((field, body)) => {
                *self.body_mut() = body;
                self.raw_input = RawBody::Unread;
                Ok(field.map(Value::String))
            }
            Err(error) => {
                self.raw_input = RawBody::Failed(error.clone());
                Err(error.into())
            }
        }
    }

    /// Reads the input source and adds query keys that the source does not supply.
    /// A dotted key can select nested objects or arrays.
    pub async fn input<'a>(
        &mut self,
        key: impl Into<Option<&'a str>>,
    ) -> Result<Option<Value>, HttpError> {
        let key = key.into();
        let source = self.input_source()?;
        if matches!(source, InputSource::Query) {
            let query = self.query_values()?;
            return Ok(match key {
                Some(key) => lookup(query, &key.split('.').collect::<Vec<_>>()),
                None => Some(query.clone()),
            });
        }
        let query = self.query(None)?.unwrap_or_else(empty);
        let fields = self.source_values(source).await?;
        let Some(key) = key else {
            return Ok(Some(union(fields.clone(), query)));
        };
        let segments: Vec<_> = key.split('.').collect();
        if segments[0] == "*" {
            return Ok(lookup(&union(fields.clone(), query), &segments));
        }
        if child(fields, segments[0]).is_some() {
            Ok(lookup(fields, &segments))
        } else {
            Ok(lookup(&query, &segments))
        }
    }

    pub(crate) async fn values_for_input_tree(
        &mut self,
    ) -> Result<(Value, Option<BTreeMap<Vec<String>, InputNumber>>), HttpError> {
        if !matches!(self.input_source()?, InputSource::Json) {
            return Ok((self.input(None).await?.unwrap_or_else(empty), None));
        }

        let query = self.query(None)?.unwrap_or_else(empty);
        let (body, numbers) = match self.json_document().await {
            Ok(document) => {
                let body = document.input_value()?.clone();
                let numbers = request_input_numbers(&body, self.original_json());
                (body, numbers)
            }
            Err(HttpError::InvalidRequest) => {
                // 宽数字在普通 JSON 值中以字符串占位，输入树恢复其数字类型。
                let input = self.json_decode_input().await?;
                if !input.value.is_object() && !input.value.is_array() {
                    return Err(HttpError::InvalidRequest);
                }
                let numbers = request_input_numbers(&input.value, input.original);
                (input.value.into_owned(), numbers)
            }
            Err(error) => return Err(error),
        };
        Ok((union(body, query), Some(numbers)))
    }

    /// Reads the body parameter bag or an exact top-level key without query fallback.
    pub async fn post<'a>(
        &mut self,
        key: impl Into<Option<&'a str>>,
    ) -> Result<Option<Value>, HttpError> {
        let key = key.into();
        let source = match self.input_source()? {
            InputSource::Json => InputSource::Json,
            _ => InputSource::Form,
        };
        let body = self.source_values(source).await?;
        Ok(match key {
            None => Some(body),
            Some(key) => child(body, key).filter(|value| !value.is_null()),
        }
        .cloned())
    }

    /// 读取合并输入，只有路径缺失时使用默认值；显式 null 原样保留。
    pub async fn input_or(
        &mut self,
        key: &str,
        default: impl Into<Value>,
    ) -> Result<Value, HttpError> {
        Ok(self.input(key).await?.unwrap_or_else(|| default.into()))
    }

    /// 读取正文顶层键；与 post 一致，缺失或 null 时使用默认值。
    pub async fn post_or(
        &mut self,
        key: &str,
        default: impl Into<Value>,
    ) -> Result<Value, HttpError> {
        Ok(self.post(key).await?.unwrap_or_else(|| default.into()))
    }

    /// Wraps ordinary input or one nested group in an independent Fluent bag.
    pub async fn fluent(&mut self, key: Option<&str>) -> Result<Fluent, HttpError> {
        self.fluent_value(key, None).await
    }

    /// Uses default attributes for an absent or null input value.
    pub async fn fluent_or(&mut self, key: &str, default: Value) -> Result<Fluent, HttpError> {
        self.fluent_value(Some(key), Some(default)).await
    }

    async fn fluent_value(
        &mut self,
        key: Option<&str>,
        default: Option<Value>,
    ) -> Result<Fluent, HttpError> {
        match self
            .input(key)
            .await?
            .filter(|value| !value.is_null())
            .or(default)
        {
            Some(value) => Fluent::make(value).map_err(|_| HttpError::InvalidRequest),
            None => Ok(Fluent::default()),
        }
    }

    /// Returns top-level input keys followed by file keys, including collisions.
    pub async fn keys(&mut self) -> Result<Vec<ArrayKey>, HttpError> {
        let input = self.input(None).await?.unwrap_or_else(empty);
        let payload = self.payload().await?;
        Ok(field_keys(&input)
            .chain(field_keys(&payload.file_indices))
            .collect())
    }

    /// 读取整数，缺失时使用 0；转换规则与普通输入一致。
    pub async fn integer(&mut self, key: &str) -> Result<i64, HttpError> {
        self.integer_or(key, 0).await
    }

    /// 读取整数并指定缺失时的默认值，不吞掉请求解析错误。
    pub async fn integer_or(&mut self, key: &str, default: i64) -> Result<i64, HttpError> {
        self.integer_value(key, default, false).await
    }

    /// 严格转换整数，缺失或类型无效时使用默认值；不是表单验证。
    pub async fn integer_strict(&mut self, key: &str, default: i64) -> Result<i64, HttpError> {
        self.integer_value(key, default, true).await
    }

    /// 读取浮点数，缺失时使用 0.0；转换规则与普通输入一致。
    pub async fn float(&mut self, key: &str) -> Result<f64, HttpError> {
        self.float_or(key, 0.0).await
    }

    /// 读取浮点数并指定缺失时的默认值，不吞掉请求解析错误。
    pub async fn float_or(&mut self, key: &str, default: f64) -> Result<f64, HttpError> {
        self.float_value(key, default, false).await
    }

    /// 严格转换浮点数，缺失或类型无效时使用默认值；不是表单验证。
    pub async fn float_strict(&mut self, key: &str, default: f64) -> Result<f64, HttpError> {
        self.float_value(key, default, true).await
    }

    /// 读取布尔值，缺失时使用 false；转换规则与普通输入一致。
    pub async fn boolean(&mut self, key: &str) -> Result<bool, HttpError> {
        self.boolean_or(key, false).await
    }

    /// 读取布尔值并指定缺失时的默认值，不吞掉请求解析错误。
    pub async fn boolean_or(&mut self, key: &str, default: bool) -> Result<bool, HttpError> {
        self.boolean_value(key, default, false).await
    }

    /// 严格转换布尔值，缺失或类型无效时使用默认值；不是表单验证。
    pub async fn boolean_strict(&mut self, key: &str, default: bool) -> Result<bool, HttpError> {
        self.boolean_value(key, default, true).await
    }

    /// 读取字符串，缺失时使用 ""；转换规则与普通输入一致。
    pub async fn string(&mut self, key: &str) -> Result<Stringable, HttpError> {
        self.string_or(key, "").await
    }

    /// 读取字符串并指定缺失时的默认值，不吞掉请求解析错误。
    pub async fn string_or(&mut self, key: &str, default: &str) -> Result<Stringable, HttpError> {
        self.string_value(key, default, false).await
    }

    /// 严格转换字符串，缺失或类型无效时使用默认值；不是表单验证。
    pub async fn string_strict(
        &mut self,
        key: &str,
        default: &str,
    ) -> Result<Stringable, HttpError> {
        self.string_value(key, default, true).await
    }

    /// [`Self::string`] 的同义入口。
    pub async fn str(&mut self, key: &str) -> Result<Stringable, HttpError> {
        self.string(key).await
    }

    /// [`Self::string_or`] 的同义入口。
    pub async fn str_or(&mut self, key: &str, default: &str) -> Result<Stringable, HttpError> {
        self.string_or(key, default).await
    }

    /// [`Self::string_strict`] 的同义入口。
    pub async fn str_strict(&mut self, key: &str, default: &str) -> Result<Stringable, HttpError> {
        self.string_strict(key, default).await
    }

    /// Reads a signed 64-bit input, using `default` for missing or invalid strict values.
    async fn integer_value(
        &mut self,
        key: &str,
        default: i64,
        strict: bool,
    ) -> Result<i64, HttpError> {
        match self.input(Some(key)).await? {
            Some(value) if !strict || input_scalars::valid_integer(&value) => {
                Ok(input_scalars::integer(&value))
            }
            _ => Ok(default),
        }
    }

    /// Reads a floating-point input, using `default` for missing or invalid strict values.
    async fn float_value(
        &mut self,
        key: &str,
        default: f64,
        strict: bool,
    ) -> Result<f64, HttpError> {
        match self.input(Some(key)).await? {
            Some(value) if !strict || input_scalars::valid_float(&value) => {
                Ok(input_scalars::float(&value))
            }
            _ => Ok(default),
        }
    }

    /// Reads boolean tokens, with a fallback for invalid strict values.
    async fn boolean_value(
        &mut self,
        key: &str,
        default: bool,
        strict: bool,
    ) -> Result<bool, HttpError> {
        match self.input(Some(key)).await? {
            Some(value) => Ok(input_scalars::boolean(&value, default, strict)),
            None => Ok(default),
        }
    }

    /// Reads input as a fluent string.
    async fn string_value(
        &mut self,
        key: &str,
        default: &str,
        strict: bool,
    ) -> Result<Stringable, HttpError> {
        let value = self.input(Some(key)).await?;
        Ok(Stringable::from(match value {
            Some(value) if !strict || value.is_string() || value.is_number() => {
                input_scalars::string(value)
            }
            _ => default.to_owned(),
        }))
    }

    /// Reads a keyed input as a PHP-style array, or the entire input bag when omitted.
    pub async fn array(&mut self, key: Option<&str>) -> Result<Value, HttpError> {
        Ok(match self.input(key).await? {
            None | Some(Value::Null) => Value::Array(Vec::new()),
            Some(value @ (Value::Array(_) | Value::Object(_))) => value,
            Some(value) => Value::Array(vec![value]),
        })
    }

    /// Wraps array input in a keyed collection.
    pub async fn collect(&mut self, key: Option<&str>) -> Result<Collection, HttpError> {
        Ok(input_collection(self.array(key).await?))
    }

    /// Reads a backed enum, returning `default` for empty or unrecognized values.
    pub async fn r#enum<E: BackedEnum>(
        &mut self,
        key: &str,
        default: Option<E>,
    ) -> Result<Option<E>, HttpError> {
        let Some(value) = self
            .input(Some(key))
            .await?
            .filter(|value| !input_is_empty(value))
        else {
            return Ok(default);
        };
        Ok(E::try_from_backing(E::Backing::from_input(&value)?).or(default))
    }

    /// Reads backed enum cases while preserving their original collection keys.
    pub async fn enums<E: BackedEnum>(&mut self, key: &str) -> Result<Collection<E>, HttpError> {
        let Some(value) = self
            .input(Some(key))
            .await?
            .filter(|value| !input_is_empty(value))
        else {
            return Ok(Collection::new());
        };
        let mut cases = Collection::new();
        for (key, value) in input_collection(value).iter() {
            if let Some(case) = E::try_from_backing(E::Backing::from_input(value)?) {
                cases.put(key.clone(), case);
            }
        }
        Ok(cases)
    }

    /// Parses an absolute or relative date, optionally using a PHP format and explicit time zone.
    pub async fn date(
        &mut self,
        key: &str,
        format: Option<&str>,
        timezone: Option<&str>,
    ) -> Result<Option<InputDate>, HttpError> {
        let Some(value) = self
            .input(Some(key))
            .await?
            .filter(|value| !input_is_empty(value))
        else {
            return Ok(None);
        };
        let explicit_timezone = timezone.is_some();
        let configured;
        let timezone = match timezone {
            Some(timezone) => timezone,
            None => {
                configured = Config::get("app.timezone")?;
                match &configured {
                    None => "UTC",
                    Some(value) => value.as_str().ok_or_else(|| HttpError::Internal {
                        source: Box::new(crate::support::DateError::InvalidTimezone),
                    })?,
                }
            }
        };
        if let Some(format) = format {
            return crate::support::facades::Date::input_from_format(
                format,
                &input_scalars::string(value),
                timezone,
                explicit_timezone,
            )
            .map_err(|error| match error {
                crate::support::DateError::InputTooLarge => HttpError::PayloadTooLarge,
                crate::support::DateError::Configuration => HttpError::Internal {
                    source: Box::new(error),
                },
                _ => HttpError::InvalidRequest,
            });
        }
        let reference = frozen_utc_now().map_or_else(
            || calendar::DateReference::Wall(jiff::Timestamp::now()),
            calendar::DateReference::Frozen,
        );
        calendar::parse_input_date(value, format, timezone, reference)
            .map(Some)
            .map_err(|error| match error {
                calendar::CalendarError::LimitExceeded => HttpError::PayloadTooLarge,
                _ => HttpError::InvalidRequest,
            })
    }

    /// Reads a calendar interval from an ISO or human expression, or a value in the selected unit.
    pub async fn interval(
        &mut self,
        key: &str,
        unit: Option<&str>,
    ) -> Result<Option<crate::support::InputInterval>, HttpError> {
        let value = self.input(Some(key)).await?;
        crate::support::InputInterval::parse(value.as_ref(), unit).map_err(|error| match error {
            crate::support::IntervalError::Limit => HttpError::PayloadTooLarge,
            _ => HttpError::InvalidRequest,
        })
    }

    /// Selects named input paths, omitting missing keys and preserving explicit null.
    pub(super) async fn only_input(&mut self, keys: &[&str]) -> Result<Value, HttpError> {
        let input = self.old_input().await?;
        let mut selected = Value::Array(Vec::new());
        for key in keys {
            if let Some(value) = data_get(&input, Some(key)) {
                Arr::set(&mut selected, key, value).map_err(|_| HttpError::InvalidRequest)?;
            }
        }
        Ok(selected)
    }

    /// Removes named paths from a copy of the input bag.
    pub(super) async fn except_input(&mut self, keys: &[&str]) -> Result<Value, HttpError> {
        let input = self.old_input().await?;
        Arr::except(&input, keys).map_err(|_| HttpError::InvalidRequest)
    }

    /// 按点路径读取 JSON 输入字段，传入 `None` 时返回整个输入对象或数组。
    pub async fn json_field(&mut self, key: Option<&str>) -> Result<Option<Value>, HttpError> {
        let value = self.json_values().await?;
        Ok(match key {
            Some(key) => lookup(value, &key.split('.').collect::<Vec<_>>()),
            None => Some(value.clone()),
        })
    }

    async fn json_values(&mut self) -> Result<&Value, HttpError> {
        self.json_document().await?.input_value()
    }

    async fn json_document(&mut self) -> Result<&JsonDocument, HttpError> {
        if self.json_input.is_none() {
            let bytes = self.body_bytes().await?;
            self.json_input = Some(parse_json(&bytes, self.json_key_limit()).and_then(
                |mut document| {
                    if let JsonDocument::Value(value, _) = &mut document {
                        self.apply_input_transforms(value)?;
                    }
                    Ok(document)
                },
            ));
            super::context::refresh_page_form(self);
        }
        let value = self.json_input.as_ref().expect("JSON input initialized");
        value
            .as_ref()
            .map_err(|error| HttpError::from(error.clone()))
    }

    pub(crate) async fn prepare_json_input(
        &mut self,
        project: impl FnOnce(&[u8]) -> Option<Value>,
    ) -> Result<(), HttpError> {
        match self.json_document().await {
            Ok(_) => Ok(()),
            Err(HttpError::InvalidRequest) => {
                let bytes = self.body_bytes().await?;
                let mut input = project(&bytes).ok_or(HttpError::InvalidRequest)?;
                self.apply_input_transforms(&mut input)?;
                self.json_input = Some(Ok(JsonDocument::Value(input, Some(Vec::new()))));
                super::context::refresh_page_form(self);
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    pub(crate) async fn json_decode_input(&mut self) -> Result<JsonDecodeInput<'_>, HttpError> {
        match self.json_document().await {
            Ok(JsonDocument::Value(..)) => {
                let Some(Ok(JsonDocument::Value(value, _))) = &self.json_input else {
                    unreachable!("已读取 JSON 缓存");
                };
                Ok(JsonDecodeInput {
                    value: Cow::Borrowed(value),
                    original: self.original_json(),
                })
            }
            Ok(JsonDocument::Empty) => Err(HttpError::InvalidRequest),
            Err(HttpError::InvalidRequest) => {
                let bytes = self.body_bytes().await?;
                let mut value = crate::validation::project_wide_json_numbers(&bytes)
                    .ok_or(HttpError::InvalidRequest)?;
                self.apply_input_transforms(&mut value)?;
                let (RawBody::Ready(raw) | RawBody::Multipart(raw)) = &self.raw_input else {
                    unreachable!("已读取原始正文");
                };
                Ok(JsonDecodeInput {
                    value: Cow::Owned(value),
                    original: Some((raw, &[])),
                })
            }
            Err(error) => Err(error),
        }
    }

    pub(crate) fn buffered_json_decode_input(&self) -> Result<JsonDecodeInput<'_>, HttpError> {
        let raw = match &self.raw_input {
            RawBody::Ready(raw) | RawBody::Multipart(raw) => raw,
            RawBody::StreamedMultipart(_) => return Err(HttpError::InvalidRequest),
            RawBody::Failed(error) => return Err(error.clone().into()),
            RawBody::Unread => {
                return Err(crate::error::fail("读取 JSON 前请先调用 load_input").into());
            }
        };
        if self.media_type()? == "multipart/form-data" {
            return Err(HttpError::InvalidRequest);
        }
        let mut value = match parse_json(raw, self.json_key_limit()) {
            Ok(JsonDocument::Value(value, _)) => value,
            Ok(JsonDocument::Empty) => return Err(HttpError::InvalidRequest),
            Err(InputFailure::Invalid) => crate::validation::project_wide_json_numbers(raw)
                .ok_or(HttpError::InvalidRequest)?,
            Err(error) => return Err(error.into()),
        };
        self.apply_input_transforms(&mut value)?;
        Ok(JsonDecodeInput {
            value: Cow::Owned(value),
            original: Some((raw, &[])),
        })
    }

    /// 已缓存的原始 JSON 与被应用显式改写的路径。
    pub(crate) fn original_json(&self) -> Option<(&[u8], &[Vec<String>])> {
        let Some(Ok(JsonDocument::Value(_, Some(updated)))) = &self.json_input else {
            return None;
        };
        let (RawBody::Ready(raw) | RawBody::Multipart(raw)) = &self.raw_input else {
            return None;
        };
        Some((raw.as_ref(), updated.as_slice()))
    }

    pub(crate) fn has_json_content_type(&self) -> bool {
        self.media_type()
            .is_ok_and(|media| media == "application/json" || media.ends_with("+json"))
    }

    /// 从正文缓存收集验证字段，不复制字段值或把查询参数并入正文。
    pub(crate) async fn validation_body_fields(
        &mut self,
    ) -> Result<Vec<crate::validation::unknown_fields::InputField>, HttpError> {
        let source = match self.input_source()? {
            InputSource::Json => InputSource::Json,
            _ => InputSource::Form,
        };
        let body = self.source_values(source).await?;
        Ok(crate::validation::unknown_fields::input_fields(body))
    }

    pub(crate) async fn validation_uploads(
        &mut self,
    ) -> Result<(&Value, &[UploadedFile]), HttpError> {
        let payload = self.payload().await?;
        Ok((&payload.file_indices, &payload.files))
    }

    /// Returns a multipart upload by field name or dotted array index.
    pub async fn file(&mut self, key: &str) -> Result<Option<UploadedFile>, HttpError> {
        let payload = self.payload().await?;
        Ok(data_get(&payload.file_indices, Some(key))
            .as_ref()
            .and_then(|value| payload.upload(value))
            .cloned())
    }

    /// Returns all uploads with their original field keys and groups.
    pub async fn all_files(&mut self) -> Result<UploadedFileValue, HttpError> {
        let payload = self.payload().await?;
        Ok(payload.upload_value(&payload.file_indices))
    }

    /// Resolves a file or group by dotted path, including wildcard selections.
    pub async fn file_value(&mut self, key: &str) -> Result<Option<UploadedFileValue>, HttpError> {
        let payload = self.payload().await?;
        Ok(data_get(&payload.file_indices, Some(key)).map(|value| payload.upload_value(&value)))
    }

    /// Creates a lazy image from the multipart field, if present.
    #[cfg(feature = "image")]
    pub async fn image(&mut self, key: &str) -> Result<Option<crate::image::Image>, HttpError> {
        self.file(key)
            .await?
            .map(|file| crate::image::ImageFacade::from_upload(&file).map_err(Into::into))
            .transpose()
    }

    pub async fn has_file(&mut self, key: &str) -> Result<bool, HttpError> {
        let payload = self.payload().await?;
        let Some(value) = data_get(&payload.file_indices, Some(key)) else {
            return Ok(false);
        };
        let is_file = |value| payload.upload(value).is_some();
        Ok(match &value {
            Value::Array(fields) => fields.iter().any(is_file),
            Value::Object(fields) => fields.values().any(is_file),
            _ => is_file(&value),
        })
    }

    pub(super) async fn body_for_owned_handler(&mut self) -> Result<(Body, RawBody), HttpError> {
        if self.streaming_body_limit.is_some() && matches!(self.raw_input, RawBody::Unread) {
            if self.declared_body_exceeds_limit() {
                return Err(HttpError::PayloadTooLarge);
            }
            self.raw_input = RawBody::Failed(InputFailure::Invalid);
            return Ok((self.take_raw_body(), RawBody::Unread));
        }
        let body = self
            .load_body_input(true)
            .await?
            .map_or_else(Body::empty, Body::from);
        Ok((body, self.raw_input.clone()))
    }

    /// 在请求正文限额内读取并解析输入。重复调用时复用现有缓存。
    pub async fn load_input(&mut self) -> Result<(), HttpError> {
        self.load_body_input(false).await.map(|_| ())
    }

    async fn load_body_input(
        &mut self,
        allow_typed_decimal: bool,
    ) -> Result<Option<Bytes>, HttpError> {
        if let Some(loaded) = self.loaded_body_input {
            if matches!(loaded, LoadedBodyInput::Form) {
                return self.load_form_body().await;
            }
            return self.body_bytes().await.map(Some);
        }

        let media = self.media_type()?;
        if matches!(
            media.as_str(),
            "multipart/form-data" | "application/x-www-form-urlencoded"
        ) {
            let bytes = self.load_form_body().await?;
            self.loaded_body_input = Some(LoadedBodyInput::Form);
            return Ok(bytes);
        }
        let bytes = self.body_bytes().await?;
        if is_json_media(&media) {
            match self.json_document().await {
                Ok(_) => {}
                // 仍由 Request::parse 按 DTO 的字段类型决定哪些数字可以解码。
                Err(HttpError::InvalidRequest)
                    if allow_typed_decimal && crate::validation::has_wide_json_numbers(&bytes) =>
                {
                    return Ok(Some(bytes));
                }
                Err(error) => return Err(error),
            }
        }
        self.loaded_body_input = Some(LoadedBodyInput::Bytes);
        Ok(Some(bytes))
    }

    async fn load_form_body(&mut self) -> Result<Option<Bytes>, HttpError> {
        self.form_values().await?;
        match &self.raw_input {
            RawBody::StreamedMultipart(_) => Ok(None),
            RawBody::Multipart(raw) if raw.len() > self.buffer_limit() => Ok(None),
            _ => self.body_bytes().await.map(Some),
        }
    }

    /// Returns a bounded copy-on-write view of the original body bytes.
    pub async fn body_bytes(&mut self) -> Result<Bytes, HttpError> {
        let limit = self.buffer_limit();
        if let Some(bytes) = self.prepare_body_read(limit)? {
            return Ok(bytes);
        }
        let result = collect(self.take_raw_body(), limit).await;
        self.finish_body_read(result, self.is_multipart_content_type())
    }

    /// 有界读取原始正文并复用缓存；较小限制同样适用于已读取的正文。
    /// 不提高框架的全局上限；流读取失败后原始正文不可重试。
    pub async fn body_bytes_with_limit(&mut self, limit: usize) -> Result<Bytes, HttpError> {
        let limit = limit.min(self.buffer_limit());
        if let Some(bytes) = self.prepare_body_read(limit)? {
            return Ok(bytes);
        }
        let result = collect(self.take_raw_body(), limit).await;
        self.finish_body_read(result, self.is_multipart_content_type())
    }

    // 共享同步检查及写回，保留两个 async 入口而不增加 Future 嵌套或装箱。
    fn prepare_body_read(&mut self, limit: usize) -> Result<Option<Bytes>, HttpError> {
        match &self.raw_input {
            RawBody::Ready(bytes) | RawBody::Multipart(bytes) => {
                return if bytes.len() <= limit {
                    Ok(Some(bytes.clone()))
                } else {
                    Err(HttpError::PayloadTooLarge)
                };
            }
            RawBody::Failed(error) => return Err(error.clone().into()),
            RawBody::StreamedMultipart(_) => return Err(HttpError::PayloadTooLarge),
            RawBody::Unread => {}
        }
        if self.declared_body_exceeds(limit) {
            self.raw_input = RawBody::Failed(InputFailure::Limit);
            return Err(HttpError::PayloadTooLarge);
        }
        // 取消读取后明确失败，不能把已消费的流当作完整正文重新读取。
        self.raw_input = RawBody::Failed(InputFailure::Invalid);
        Ok(None)
    }
    fn finish_body_read(
        &mut self,
        result: Result<Bytes, InputFailure>,
        multipart: bool,
    ) -> Result<Bytes, HttpError> {
        match result {
            Ok(bytes) => {
                *self.body_mut() = Body::from(bytes.clone());
                self.raw_input = if multipart {
                    RawBody::Multipart(bytes.clone())
                } else {
                    RawBody::Ready(bytes.clone())
                };
                Ok(bytes)
            }
            Err(error) => {
                self.raw_input = RawBody::Failed(error.clone());
                Err(error.into())
            }
        }
    }

    pub(crate) fn declared_body_exceeds_limit(&self) -> bool {
        self.declared_body_exceeds(self.declared_body_limit())
    }

    pub(crate) fn configure_global_body_limits(&mut self, global: BodyLimits) {
        self.global_body_limits = global;
        self.clear_route_body_limits();
    }

    pub(crate) fn clear_route_body_limits(&mut self) {
        self.route_body_limits = BodyLimits::default();
        self.storage_upload = false;
    }

    pub(in crate::http) fn overlay_body_limits(
        &mut self,
        limits: BodyLimits,
    ) -> Result<(), HttpError> {
        self.apply_route_body_limits(
            limits.or(self.route_body_limits),
            self.streaming_body_limit,
            self.storage_upload,
        )
    }

    pub(crate) fn apply_route_body_limits(
        &mut self,
        route: BodyLimits,
        streaming: Option<usize>,
        storage_upload: bool,
    ) -> Result<(), HttpError> {
        let previous_key_limit = self.json_key_limit();
        self.route_body_limits = route;
        self.streaming_body_limit = streaming;
        self.storage_upload = storage_upload;
        let bytes = self.declared_body_limit();
        let text_limit = self.multipart_text_limit();
        let text_exceeds = self
            .payload_input
            .as_ref()
            .and_then(|input| input.as_ref().ok())
            .zip(text_limit)
            .is_some_and(|(input, limit)| input.counts.text_bytes > limit);
        if self.declared_body_exceeds(bytes)
            || matches!(&self.raw_input, RawBody::Ready(body) | RawBody::Multipart(body) if body.len() > bytes)
            || matches!(&self.raw_input, RawBody::StreamedMultipart(size) if *size > self.upload_limit())
            || text_exceeds
        {
            return Err(crate::http::abort(
                crate::http::StatusCode::PAYLOAD_TOO_LARGE,
                "The POST data is too large.",
                Default::default(),
            ));
        }
        let key_limit = self.json_key_limit();
        if self.json_input.is_some()
            && key_limit
                .is_some_and(|limit| previous_key_limit.is_none_or(|previous| limit < previous))
            && let RawBody::Ready(raw) = &self.raw_input
        {
            enforce_json_key_budget(raw, key_limit)?;
        }
        Ok(())
    }

    fn resolved_body_limits(&self) -> BodyLimits {
        self.route_body_limits.or(self.global_body_limits)
    }

    pub(super) fn is_multipart_body(&self) -> bool {
        self.headers()
            .get(::http::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .is_some_and(|media| media.trim().eq_ignore_ascii_case("multipart/form-data"))
    }

    fn explicit_body_limit(&self, multipart: bool) -> Option<Option<usize>> {
        let limits = self.resolved_body_limits();
        if multipart {
            limits.upload()
        } else {
            limits.body()
        }
    }

    pub(super) fn effective_body_limit(&self) -> Option<usize> {
        self.configured_limit(self.storage_upload)
    }

    fn configured_limit(&self, upload: bool) -> Option<usize> {
        let default = if upload {
            DEFAULT_UPLOAD_BYTES
        } else {
            DEFAULT_BODY_BYTES
        };
        self.explicit_body_limit(upload)
            .unwrap_or(Some(self.body_limit.unwrap_or(default)))
    }

    fn buffer_limit(&self) -> usize {
        self.effective_body_limit().unwrap_or(usize::MAX)
    }

    fn upload_limit(&self) -> usize {
        self.configured_limit(true).unwrap_or(usize::MAX)
    }

    fn declared_body_limit(&self) -> usize {
        if let Some(streaming) = self.streaming_limit() {
            streaming
        } else if self.is_multipart_body() {
            self.buffer_limit().max(self.upload_limit())
        } else {
            self.buffer_limit()
        }
    }

    fn multipart_text_limit(&self) -> Option<usize> {
        self.resolved_body_limits()
            .body()
            .unwrap_or(Some(self.body_limit.unwrap_or(DEFAULT_BODY_BYTES)))
    }

    fn json_key_limit(&self) -> Option<usize> {
        self.multipart_text_limit()
            .map(|limit| limit.saturating_mul(10).max(4 * 1024))
    }

    pub(super) fn streaming_limit(&self) -> Option<usize> {
        self.streaming_body_limit.map(|explicit| {
            self.explicit_body_limit(self.storage_upload || self.is_multipart_body())
                .flatten()
                .map_or(explicit, |limit| explicit.min(limit))
        })
    }

    pub(crate) fn configure_input_limits(&mut self, config: Option<Value>, server: Option<Value>) {
        let limit = |section: Option<&Value>, name| {
            section
                .and_then(|section| section.get(name))
                .and_then(Value::as_u64)
                .and_then(|value| usize::try_from(value).ok())
        };
        let config = config.as_ref();
        let server = server.as_ref();
        self.body_limit = limit(config, "request_body_limit");
        let limits = FormLimits {
            parts: limit(config, "request_field_limit").unwrap_or(query::DEFAULT_FIELD_LIMIT),
            fields: limit(server, "max_input_vars").unwrap_or(DEFAULT_FORM_FIELDS),
            files: limit(server, "max_file_uploads").unwrap_or(DEFAULT_MULTIPART_FILES),
            text_bytes_per_part: limit(config, "request_multipart_text_limit")
                .unwrap_or(usize::MAX),
        };
        if limits.parts != self.form_limits.parts {
            self.query_cache.take();
        }
        if limits != self.form_limits {
            self.form_limits = limits;
            match self.payload_input.as_ref() {
                Some(Ok(payload)) if payload.fits(limits) => {}
                Some(Ok(_)) => {
                    self.payload_input = Some(Err(InputFailure::Limit));
                    self.form_input.take();
                }
                _ => {
                    self.payload_input.take();
                    self.form_input.take();
                }
            }
        }
    }

    /// 读取路由已显式启用的一次性字节流，并对实际读取字节执行上限。
    pub fn take_streaming_body(
        &mut self,
    ) -> Result<impl futures_util::Stream<Item = Result<Bytes, HttpError>> + Send + use<>, HttpError>
    {
        let limit = self.streaming_limit().ok_or(HttpError::InvalidRequest)?;
        if self.declared_body_exceeds(limit) {
            return Err(HttpError::PayloadTooLarge);
        }
        if !matches!(self.raw_input, RawBody::Unread) {
            return Err(HttpError::InvalidRequest);
        }
        self.raw_input = RawBody::Failed(InputFailure::Invalid);
        let mut body = self.take_raw_body().into_data_stream();
        Ok(async_stream::try_stream! {
            let mut remaining = limit;
            while let Some(chunk) = futures_util::StreamExt::next(&mut body).await {
                let chunk = chunk.map_err(InputFailure::from)?;
                remaining = remaining.checked_sub(chunk.len()).ok_or(HttpError::PayloadTooLarge)?;
                yield chunk;
            }
        })
    }
    fn declared_content_length(&self) -> Option<u64> {
        self.headers()
            .get(::http::header::CONTENT_LENGTH)
            .and_then(|header| header.to_str().ok())
            .and_then(|header| header.parse::<u64>().ok())
    }

    fn declared_body_exceeds(&self, limit: usize) -> bool {
        self.declared_content_length()
            .is_some_and(|size| size > limit as u64)
    }

    async fn payload(&mut self) -> Result<&Payload, HttpError> {
        if self.payload_input.is_none() {
            let parsed = self.parse_payload().await;
            self.payload_input = Some(parsed);
            super::context::refresh_page_form(self);
        }
        self.payload_input
            .as_ref()
            .expect("payload initialized")
            .as_ref()
            .map_err(|error| error.clone().into())
    }

    // 同步视图只使用已经解析的字段，不读取正文流，也不复制整个请求。
    pub(super) fn cached_page_form(&self) -> Option<&str> {
        let query = self
            .query_input
            .as_ref()
            .or_else(|| self.query_cache.get()?.as_ref().ok());
        let fields = match self.input_source().ok()? {
            InputSource::Json => self
                .json_input
                .as_ref()
                .and_then(|json| json.as_ref().ok()?.input_value().ok()),
            InputSource::Form => self
                .form_input
                .as_ref()
                .or_else(|| Some(&self.payload_input.as_ref()?.as_ref().ok()?.fields)),
            InputSource::Query => query,
        };
        fields
            .and_then(|value| value.get("_form"))
            .or_else(|| query?.get("_form"))
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .or_else(|| self.validated_form())
    }

    fn input_source(&self) -> Result<InputSource, HttpError> {
        let media = self.media_type()?;
        Ok(if is_json_media(&media) {
            InputSource::Json
        } else if matches!(*self.get_real_method(), Method::GET | Method::HEAD) {
            InputSource::Query
        } else {
            InputSource::Form
        })
    }

    async fn source_values(&mut self, source: InputSource) -> Result<&Value, HttpError> {
        match source {
            InputSource::Json => self.json_values().await,
            InputSource::Query => self.query_values(),
            InputSource::Form => self.form_values().await,
        }
    }

    async fn form_values(&mut self) -> Result<&Value, HttpError> {
        if self.form_input.is_none() {
            if self.extensions().get::<InputTransforms>().is_none() {
                return Ok(&self.payload().await?.fields);
            }
            let mut form = self.payload().await?.fields.clone();
            self.apply_parameter_transforms(&mut form)?;
            self.form_input = Some(form);
            super::context::refresh_page_form(self);
        }
        Ok(self.form_input.as_ref().expect("已装配表单输入"))
    }

    /// 按注册顺序转换输入对象。已读取的字段立即更新，未读取的正文保持原状直到实际访问。
    pub fn transform_input(
        &mut self,
        transform: impl Fn(&mut Map<String, Value>) + Send + Sync + 'static,
    ) {
        self.try_transform_input(move |value| {
            if let Value::Object(fields) = value {
                transform(fields);
            }
            Ok(())
        })
        .expect("输入转换不返回错误");
    }

    pub(crate) fn try_transform_input(
        &mut self,
        transform: impl Fn(&mut Value) -> Result<(), HttpError> + Send + Sync + 'static,
    ) -> Result<(), HttpError> {
        let apply = |value: &Value| {
            let mut value = value.clone();
            transform(&mut value)?;
            Ok::<_, HttpError>(value)
        };
        let apply_parameters = |value: &Value| {
            let mut value = value.clone();
            transform_parameter_bag(&mut value, &transform)?;
            Ok::<_, HttpError>(value)
        };
        let query = self
            .query_input
            .as_ref()
            .or_else(|| self.query_cache.get().and_then(|value| value.as_ref().ok()))
            .map(apply_parameters)
            .transpose()?;
        let form = self.form_input.as_ref().map(apply_parameters).transpose()?;
        let json = match &self.json_input {
            Some(Ok(JsonDocument::Value(value, updated))) => {
                Some(Ok(JsonDocument::Value(apply(value)?, updated.clone())))
            }
            _ => None,
        };
        if let Some(query) = query {
            if self.query_input.is_some() {
                self.query_input = Some(query);
            } else {
                self.query_cache = OnceLock::from(Ok(query));
            }
        }
        if form.is_some() {
            self.form_input = form;
        }
        if json.is_some() {
            self.json_input = json;
        }
        self.extensions_mut()
            .get_or_insert_default::<InputTransforms>()
            .0
            .push(Arc::new(transform));
        super::context::refresh_page_form(self);
        Ok(())
    }

    pub(super) fn apply_parameter_transforms(&self, value: &mut Value) -> Result<(), HttpError> {
        transform_parameter_bag(value, |value| self.apply_input_transforms(value))
    }

    fn apply_input_transforms(&self, value: &mut Value) -> Result<(), HttpError> {
        if let Some(transforms) = self.extensions().get::<InputTransforms>() {
            for transform in &transforms.0 {
                transform(value)?;
            }
        }
        Ok(())
    }

    pub(crate) fn media_type(&self) -> Result<String, HttpError> {
        let content_type = self.try_header("content-type")?.unwrap_or_default();
        Ok(content_type
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase())
    }

    fn is_multipart_content_type(&self) -> bool {
        self.try_header("content-type")
            .ok()
            .flatten()
            .and_then(|value| value.split(';').next())
            .is_some_and(|media| media.trim().eq_ignore_ascii_case("multipart/form-data"))
    }

    async fn parse_payload(&mut self) -> Result<Payload, InputFailure> {
        let media = self.media_type()?;
        if is_json_media(&media) {
            self.json_values().await?;
            return Ok(Payload::fields(empty(), 0));
        }
        if matches!(*self.get_real_method(), Method::GET | Method::HEAD) {
            return Ok(Payload::fields(empty(), 0));
        }
        match media.as_str() {
            "application/x-www-form-urlencoded" => {
                let bytes = self.body_bytes().await?;
                let raw = std::str::from_utf8(&bytes).map_err(|_| InputFailure::Invalid)?;
                let limit = self.form_limits.fields.min(self.form_limits.parts);
                let (fields, count) = query::parse_counted_form(raw, limit)?;
                Ok(Payload::fields(fields, count))
            }
            "multipart/form-data" => {
                let boundary =
                    multer::parse_boundary(self.try_header("content-type")?.unwrap_or_default())
                        .map_err(multipart_error)?;
                self.read_multipart(&boundary).await
            }
            _ => Ok(Payload::fields(empty(), 0)),
        }
    }

    async fn read_multipart(&mut self, boundary: &str) -> Result<Payload, InputFailure> {
        let limit = self.upload_limit();
        let limits = self.form_limits;
        let text_limit = self.multipart_text_limit();
        if let Some(bytes) = self.prepare_body_read(limit)? {
            let raw = bytes.clone();
            let stream = stream::once(async move { Ok::<_, axum::Error>(bytes) });
            let payload = parse_multipart(stream, boundary, limits, text_limit).await?;
            self.raw_input = RawBody::Multipart(raw);
            return Ok(payload);
        }

        if let Some(form) = self.parts.extensions.get::<StreamedForm>() {
            form.enable();
        }
        let body = Body::new(http_body_util::Limited::new(self.take_raw_body(), limit));
        let raw_limit = self.effective_body_limit().unwrap_or(DEFAULT_BODY_BYTES);
        let mut buffer = (!self.declared_body_exceeds(raw_limit)).then(BodyBuffer::default);
        let mut size = 0usize;
        let mut chunks = body.into_data_stream().map(|chunk| {
            if let Ok(bytes) = &chunk {
                size = size.saturating_add(bytes.len());
                if size > raw_limit {
                    buffer = None;
                } else if let Some(buffer) = &mut buffer {
                    buffer.push(bytes);
                }
            }
            chunk
        });
        let result: Result<Payload, InputFailure> = async {
            let payload = parse_multipart(&mut chunks, boundary, limits, text_limit).await?;
            // 末尾边界后的字节也属于原始正文和总字节预算。
            while let Some(chunk) = chunks.next().await {
                chunk?;
            }
            Ok(payload)
        }
        .await;
        match result {
            Ok(payload) => {
                if let Some(buffer) = buffer {
                    self.finish_body_read(Ok(buffer.finish()), true)?;
                } else {
                    self.raw_input = RawBody::StreamedMultipart(size);
                }
                Ok(payload)
            }
            Err(error) => {
                self.raw_input = RawBody::Failed(error.clone());
                Err(error)
            }
        }
    }
}

fn transform_parameter_bag(
    value: &mut Value,
    transform: impl FnOnce(&mut Value) -> Result<(), HttpError>,
) -> Result<(), HttpError> {
    if !value.as_array().is_some_and(Vec::is_empty) {
        return transform(value);
    }
    // 空查询或表单沿用既有空数组表示，允许应用转换为它补充具名字段。
    let mut fields = Value::Object(Map::new());
    transform(&mut fields)?;
    if !fields.as_object().is_some_and(Map::is_empty) {
        *value = fields;
    }
    Ok(())
}

fn is_json_media(media: &str) -> bool {
    media.ends_with("/json") || media.ends_with("+json")
}

async fn collect(body: Body, limit: usize) -> Result<Bytes, InputFailure> {
    let mut stream = body.into_data_stream();
    let mut buffer = BodyBuffer::default();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(InputFailure::from)?;
        if chunk.len() > limit.saturating_sub(buffer.len()) {
            return Err(InputFailure::Limit);
        }
        buffer.push(&chunk);
    }
    Ok(buffer.finish())
}

#[derive(Default)]
struct BodyBuffer(Vec<u8>);

impl BodyBuffer {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn push(&mut self, chunk: &[u8]) {
        self.0.extend_from_slice(chunk);
    }

    fn finish(self) -> Bytes {
        Bytes::from(self.0)
    }
}

fn enforce_json_key_budget(raw: &[u8], limit: Option<usize>) -> Result<(), InputFailure> {
    if limit.is_some_and(|limit| crate::validation::json_key_budget_exceeded(raw, limit)) {
        return Err(InputFailure::Limit);
    }
    Ok(())
}

fn parse_json(raw: &[u8], key_limit: Option<usize>) -> Result<JsonDocument, InputFailure> {
    if raw.iter().all(u8::is_ascii_whitespace) {
        return Ok(JsonDocument::Empty);
    }
    enforce_json_key_budget(raw, key_limit)?;
    crate::http::parse_json_value(raw)
        .map(|value| JsonDocument::Value(value, Some(Vec::new())))
        .map_err(|_| InputFailure::Invalid)
}

async fn parse_multipart(
    stream: impl futures_util::Stream<Item = Result<Bytes, axum::Error>> + Send,
    boundary: &str,
    limits: FormLimits,
    text_limit: Option<usize>,
) -> Result<Payload, InputFailure> {
    let constraints = multer::Constraints::new()
        .max_fields(limits.parts)
        .size_limit(multer::SizeLimit::new().per_header(MAX_MULTIPART_HEADER_BYTES));
    let mut multipart = multer::Multipart::with_constraints(stream, boundary, constraints);
    let mut fields = VariableBag::default();
    let mut file_indices = VariableBag::default();
    let mut files = Vec::new();
    let mut has_empty_upload = false;
    let mut counts = FormCounts::default();
    while let Some(mut field) = multipart.next_field().await.map_err(multipart_error)? {
        counts.parts += 1;
        let name = field.name().ok_or(InputFailure::Invalid)?.to_owned();
        let filename = field.file_name().map(str::to_owned);
        if filename.is_none() {
            if counts.fields == limits.fields {
                return Err(InputFailure::Limit);
            }
            counts.fields += 1;
        }
        let media = field.content_type().map(ToString::to_string);
        counts.text_bytes = counts.text_bytes.saturating_add(
            name.len()
                + filename.as_ref().map_or(0, String::len)
                + media.as_ref().map_or(0, String::len),
        );
        if text_limit.is_some_and(|limit| counts.text_bytes > limit) {
            return Err(InputFailure::Limit);
        }
        if let Some(filename) = filename {
            if !filename.is_empty() && files.len() >= limits.files {
                return Err(InputFailure::Limit);
            }
            let first = next_upload_chunk(&mut field).await?;
            if filename.is_empty() && first.is_none() {
                has_empty_upload = true;
                file_indices.insert(&name, String::new())?;
            } else {
                if files.len() >= limits.files {
                    return Err(InputFailure::Limit);
                }
                file_indices.insert(&name, files.len().to_string())?;
                files.push(store_multipart_upload(field, first, filename, media).await?);
            }
        } else {
            let mut bytes = Vec::new();
            while let Some(chunk) = field.chunk().await.map_err(multipart_error)? {
                counts.text_bytes = counts.text_bytes.saturating_add(chunk.len());
                if chunk.len() > limits.text_bytes_per_part.saturating_sub(bytes.len())
                    || text_limit.is_some_and(|limit| counts.text_bytes > limit)
                {
                    return Err(InputFailure::Limit);
                }
                bytes.extend_from_slice(&chunk);
            }
            counts.largest_text_part = counts.largest_text_part.max(bytes.len());
            let value = String::from_utf8(bytes).map_err(|_| InputFailure::Invalid)?;
            fields.insert(&name, value)?;
        }
    }
    let file_indices = file_indices.into_value();
    let file_indices = if has_empty_upload {
        filter_file_indices(file_indices).unwrap_or_else(empty)
    } else {
        file_indices
    };
    Ok(Payload {
        fields: fields.into_value(),
        file_indices,
        files,
        counts,
        multipart: true,
    })
}

async fn next_upload_chunk(field: &mut multer::Field<'_>) -> Result<Option<Bytes>, InputFailure> {
    loop {
        match field.chunk().await.map_err(multipart_error)? {
            Some(chunk) if chunk.is_empty() => {}
            chunk => return Ok(chunk),
        }
    }
}

async fn store_multipart_upload(
    mut field: multer::Field<'_>,
    mut chunk: Option<Bytes>,
    filename: String,
    media: Option<String>,
) -> Result<UploadedFile, InputFailure> {
    let temporary =
        tokio::task::spawn_blocking(|| tempfile::Builder::new().prefix("upload-").tempfile())
            .await
            .map_err(io::Error::other)??;
    let (file, path) = temporary.into_parts();
    let mut file = tokio::fs::File::from_std(file);
    let mut content = BodyBuffer::default();
    while let Some(bytes) = chunk {
        file.write_all(&bytes).await?;
        content.push(&bytes);
        chunk = next_upload_chunk(&mut field).await?;
    }
    file.flush().await?;
    drop(file);
    Ok(UploadedFile::from_temporary(
        filename,
        media,
        content.finish(),
        path,
    ))
}

fn multipart_error(error: multer::Error) -> InputFailure {
    match error {
        multer::Error::FieldSizeExceeded { .. }
        | multer::Error::HeaderSizeExceeded { .. }
        | multer::Error::StreamSizeExceeded { .. }
        | multer::Error::TooManyFields { .. } => InputFailure::Limit,
        multer::Error::StreamReadFailed(source) => {
            InputFailure::from_body_error(source.as_ref().as_ref())
        }
        _ => InputFailure::Invalid,
    }
}

fn input_is_empty(value: &Value) -> bool {
    value.is_null()
        || value.as_str().is_some_and(|text| {
            text.trim_matches([' ', '\t', '\n', '\r', '\u{b}', '\0'])
                .is_empty()
        })
}

fn input_collection(value: Value) -> Collection {
    match value {
        Value::Null => Collection::new(),
        Value::Object(entries) => Collection::from_entries(entries),
        Value::Array(items) => Collection::make(items),
        scalar => Collection::make([scalar]),
    }
}

fn empty() -> Value {
    Value::Array(Vec::new())
}

fn child<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(fields) => fields.get(key),
        Value::Array(fields) => key
            .parse::<usize>()
            .ok()
            .filter(|index| index.to_string() == key)
            .and_then(|index| fields.get(index)),
        _ => None,
    }
}

fn lookup(value: &Value, path: &[&str]) -> Option<Value> {
    let Some((key, tail)) = path.split_first() else {
        return Some(value.clone());
    };
    if *key != "*" {
        return lookup(child(value, key)?, tail);
    }
    let values = value
        .as_array()
        .into_iter()
        .flatten()
        .chain(value.as_object().into_iter().flat_map(Map::values));
    if !(value.is_array() || value.is_object()) {
        return None;
    }
    let mut output = Vec::new();
    for value in values {
        match lookup(value, tail) {
            Some(Value::Array(values)) if tail.contains(&"*") => output.extend(values),
            Some(value) => output.push(value),
            None if !tail.contains(&"*") => output.push(Value::Null),
            _ => {}
        }
    }
    Some(Value::Array(output))
}

fn union(body: Value, query: Value) -> Value {
    match (body, query) {
        (Value::Array(mut body), Value::Array(mut query)) => {
            if query.len() > body.len() {
                body.extend(query.drain(body.len()..));
            }
            Value::Array(body)
        }
        (body, query) => {
            let mut merged = as_fields(body);
            for (key, value) in as_fields(query) {
                merged.entry(key).or_insert(value);
            }
            Value::Object(merged)
        }
    }
}

fn as_fields(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(fields) => fields,
        Value::Array(fields) => fields
            .into_iter()
            .enumerate()
            .map(|(index, value)| (index.to_string(), value))
            .collect(),
        _ => Map::new(),
    }
}

fn field_keys(value: &Value) -> impl Iterator<Item = ArrayKey> {
    value
        .as_array()
        .into_iter()
        .flat_map(|items| (0_i64..).zip(items).map(|(index, _)| index))
        .map(ArrayKey::Integer)
        .chain(
            value
                .as_object()
                .into_iter()
                .flat_map(Map::keys)
                .map(|key| ArrayKey::from(key.as_str())),
        )
}

// Like filterFiles, discard empty uploads and groups without reindexing.
fn filter_file_indices(value: Value) -> Option<Value> {
    match value {
        Value::String(index) => (!index.is_empty()).then_some(Value::String(index)),
        Value::Array(fields) => {
            let fields: Vec<_> = fields
                .into_iter()
                .enumerate()
                .filter_map(|(index, field)| Some((index, filter_file_indices(field)?)))
                .collect();
            if fields.is_empty() {
                None
            } else if fields
                .iter()
                .enumerate()
                .all(|(offset, (index, _))| offset == *index)
            {
                Some(Value::Array(
                    fields.into_iter().map(|(_, field)| field).collect(),
                ))
            } else {
                Some(Value::Object(
                    fields
                        .into_iter()
                        .map(|(index, field)| (index.to_string(), field))
                        .collect(),
                ))
            }
        }
        Value::Object(fields) => {
            let fields: Map<_, _> = fields
                .into_iter()
                .filter_map(|(key, field)| Some((key, filter_file_indices(field)?)))
                .collect();
            (!fields.is_empty()).then_some(Value::Object(fields))
        }
        _ => None,
    }
}

impl Payload {
    fn upload(&self, value: &Value) -> Option<&UploadedFile> {
        self.files.get(value.as_str()?.parse::<usize>().ok()?)
    }

    fn upload_metadata(&self, value: &Value) -> Value {
        match value {
            Value::Array(values) => Value::Array(
                values
                    .iter()
                    .map(|value| self.upload_metadata(value))
                    .collect(),
            ),
            Value::Object(fields) => Value::Object(
                fields
                    .iter()
                    .map(|(key, value)| (key.clone(), self.upload_metadata(value)))
                    .collect(),
            ),
            _ => self.upload(value).map_or(Value::Null, |file| {
                let size = crate::support::php_float_string(file.get_size() as f64 / 1000.0);
                serde_json::json!({
                    "name": file.get_client_original_name(),
                    "size": format!("{size}KB"),
                })
            }),
        }
    }

    fn upload_value(&self, value: &Value) -> UploadedFileValue {
        match value {
            Value::Array(fields) => UploadedFileValue::Files(
                fields
                    .iter()
                    .enumerate()
                    .map(|(index, field)| (index.to_string(), self.upload_value(field)))
                    .collect(),
            ),
            Value::Object(fields) => UploadedFileValue::Files(
                fields
                    .iter()
                    .map(|(key, field)| (key.clone(), self.upload_value(field)))
                    .collect(),
            ),
            leaf => self
                .upload(leaf)
                .cloned()
                .map_or(UploadedFileValue::Null, UploadedFileValue::File),
        }
    }
}
