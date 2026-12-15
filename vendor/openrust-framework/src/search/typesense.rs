use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use http::{HeaderValue, Method, StatusCode, header::HeaderName};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Result,
    http::client::{Error as HttpError, Http, RequestBuilder, Response},
};

use super::{
    Document, Engine, Filter, Hits, Index, Kind, Operator, Ranking, Search,
    engine::{EngineParameters, http_found, http_success, weighted_text_fields},
    semantic::EMBEDDING_COLUMN,
};

const MAX_PER_PAGE: u64 = 250;
const NEIGHBORS: u64 = 1000;
const COLLECTION_SEGMENT: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_');

#[derive(Deserialize)]
#[serde(default)]
struct Settings {
    host: String,
    port: u16,
    protocol: String,
    api_key: Option<String>,
    embedding_model: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            host: "localhost".into(),
            port: 8108,
            protocol: "http".into(),
            api_key: None,
            embedding_model: None,
        }
    }
}

/// 核心模型搜索与扩展共用的 Typesense 客户端。
pub struct Typesense {
    nodes: Vec<TypesenseNode>,
    retry: TypesenseRetry,
    api_key: HeaderValue,
    embedding_model: Option<String>,
}

/// Typesense 节点的服务地址及连接状态。
pub struct TypesenseNode {
    base: String,
    retry_after: Mutex<Option<Instant>>,
}

impl TypesenseNode {
    pub fn new(host: &str, port: u16, protocol: &str, path: &str) -> Result<Self> {
        let host = if host.parse::<std::net::Ipv6Addr>().is_ok() {
            format!("[{host}]")
        } else {
            host.to_owned()
        };
        let mut url = reqwest::Url::parse(&format!("{protocol}://{host}:{port}"))
            .map_err(|_| crate::fail("Typesense 服务地址无效"))?;
        if !matches!(url.scheme(), "http" | "https")
            || url.host().is_none()
            || url.path() != "/"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || port == 0
        {
            return Err(crate::fail("Typesense 服务地址无效"));
        }
        let path = path.trim_end_matches('/');
        if !path.is_empty() {
            if !path.starts_with('/')
                || path[1..].split('/').any(|part| {
                    part.is_empty()
                        || matches!(part, "." | "..")
                        || part.bytes().any(|byte| {
                            !(byte.is_ascii_alphanumeric()
                                || matches!(byte, b'-' | b'_' | b'.' | b'~'))
                        })
                })
            {
                return Err(crate::fail("Typesense 服务路径无效"));
            }
            url.set_path(path);
        }
        Ok(Self {
            base: url.as_str().trim_end_matches('/').to_owned(),
            retry_after: Mutex::new(None),
        })
    }

    fn available(&self, now: Instant) -> bool {
        self.retry_after
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_none_or(|retry_after| now >= retry_after)
    }

    fn set_retry_after(&self, after: Option<Instant>) {
        *self
            .retry_after
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = after;
    }
}

pub struct TypesenseRetry {
    pub connect_timeout: Duration,
    pub health_check_interval: Duration,
    pub retry_interval: Duration,
    pub retries: u32,
}

impl Typesense {
    pub(super) fn configured(definition: &EngineParameters) -> Result<Self> {
        let settings = definition
            .json_settings::<Option<Settings>>()?
            .unwrap_or_default();
        Self::from_settings(settings)
    }

    pub fn new(host: String, port: u16, protocol: String, api_key: String) -> Result<Self> {
        Self::from_settings(Settings {
            host,
            port,
            protocol,
            api_key: Some(api_key),
            embedding_model: None,
        })
    }

    fn from_settings(settings: Settings) -> Result<Self> {
        let node = TypesenseNode::new(&settings.host, settings.port, &settings.protocol, "")?;
        let mut client = Self::with_nodes(
            vec![node],
            settings.api_key.as_deref().unwrap_or_default(),
            TypesenseRetry {
                connect_timeout: Duration::from_secs(10),
                health_check_interval: Duration::ZERO,
                retry_interval: Duration::ZERO,
                retries: 0,
            },
        )?;
        client.embedding_model = settings
            .embedding_model
            .filter(|model| !model.trim().is_empty());
        Ok(client)
    }

    pub fn with_nodes(nodes: Vec<TypesenseNode>, key: &str, retry: TypesenseRetry) -> Result<Self> {
        if key.is_empty() {
            return Err(crate::fail(
                "Typesense 需要通过 TYPESENSE_API_KEY 配置 API 密钥",
            ));
        }
        if nodes.is_empty() || retry.connect_timeout.is_zero() {
            return Err(crate::fail("Typesense 需要配置节点及有效的连接超时"));
        }
        let mut api_key = HeaderValue::from_str(key)
            .map_err(|_| crate::fail("Typesense API 密钥包含无效字符"))?;
        api_key.set_sensitive(true);
        Ok(Self {
            nodes,
            retry,
            api_key,
            embedding_model: None,
        })
    }

    fn request(&self) -> Result<RequestBuilder> {
        Ok(Http::accept_json()?
            .without_redirecting()
            .distinguish_connection_setup_failure()
            .connect_timeout(self.retry.connect_timeout)
            .with_header(
                HeaderName::from_static("x-typesense-api-key"),
                self.api_key.clone(),
            ))
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        replay: bool,
        configure: impl Fn(RequestBuilder) -> RequestBuilder + Send + Sync,
    ) -> Result<Response> {
        let now = Instant::now();
        let mut nodes: Vec<_> = self.nodes.iter().collect();
        nodes.sort_by_key(|node| !node.available(now));
        let attempts = u64::from(self.retry.retries) + 1;
        for (attempt, node) in (1..=attempts).zip(nodes.into_iter().cycle()) {
            let response = configure(self.request()?)
                .send(method.clone(), &format!("{}{path}", node.base))
                .await;
            let retry = match &response {
                Ok(response)
                    if response.server_error()
                        || response.status() == StatusCode::REQUEST_TIMEOUT =>
                {
                    replay
                }
                Ok(_) => {
                    node.set_retry_after(None);
                    false
                }
                Err(HttpError::ConnectionNotEstablished) => true,
                Err(HttpError::Connection(_) | HttpError::Timeout) => replay,
                Err(_) => false,
            };
            if !retry {
                return response.map_err(Into::into);
            }
            node.set_retry_after(Instant::now().checked_add(self.retry.health_check_interval));
            if attempt == attempts {
                return response.map_err(Into::into);
            }
            tokio::time::sleep(self.retry.retry_interval).await;
        }
        unreachable!("Typesense 节点和尝试次数非空")
    }

    async fn send_json(
        &self,
        method: Method,
        path: &str,
        body: &Value,
        replay: bool,
    ) -> Result<Response> {
        let body = bytes::Bytes::from(serde_json::to_vec(body)?);
        self.send(method, path, replay, |request| {
            request.with_body(body.clone(), HeaderValue::from_static("application/json"))
        })
        .await
    }

    fn collection(name: &str, suffix: &str) -> Result<String> {
        if name.is_empty() || matches!(name, "." | "..") {
            return Err(crate::fail("Typesense 集合名称无效"));
        }
        let name = utf8_percent_encode(name, COLLECTION_SEGMENT);
        Ok(format!("/collections/{name}{suffix}"))
    }

    async fn create(&self, index: &Index) -> Result<()> {
        self.create_collection(&json!({"name": index.name, "fields": self.schema_fields(index)}))
            .await
    }

    pub async fn create_collection(&self, schema: &Value) -> Result<()> {
        let response = self
            .send_json(Method::POST, "/collections", schema, true)
            .await?;
        // 多个 Worker 可以并发首次写入，已存在的集合可直接使用。
        if response.status() != StatusCode::CONFLICT {
            http_success(response)?;
        }
        Ok(())
    }

    async fn import(
        &self,
        name: &str,
        action: &str,
        body: Vec<u8>,
    ) -> Result<Option<crate::http::client::Response>> {
        let path = Self::collection(name, "/documents/import")?;
        let body = bytes::Bytes::from(body);
        let response = self
            .send(Method::POST, &path, action == "upsert", |request| {
                request
                    .with_query_parameters([("action".into(), action.into())])
                    .with_body(body.clone(), HeaderValue::from_static("text/plain"))
            })
            .await?;
        http_found(response)
    }

    /// 导入文档，并在集合不存在时使用指定配置创建集合。
    pub async fn import_documents(
        &self,
        name: &str,
        documents: &[Document],
        schema: &Value,
        action: &str,
    ) -> Result<()> {
        if documents.is_empty() {
            return Ok(());
        }
        let mut body = Vec::new();
        for document in documents {
            let mut fields = document.fields.clone();
            if fields.get(EMBEDDING_COLUMN).is_some_and(Value::is_null) {
                fields.remove(EMBEDDING_COLUMN);
            }
            fields.insert("id".into(), Value::String(key_text(&document.key)));
            serde_json::to_writer(&mut body, &fields)?;
            body.push(b'\n');
        }
        let response = match self.import(name, action, body.clone()).await? {
            Some(response) => response,
            None => {
                self.create_collection(schema).await?;
                self.import(name, action, body)
                    .await?
                    .ok_or_else(|| crate::fail(format!("Typesense 集合 `{name}` 创建后仍不可用")))?
            }
        };
        let bytes = response.body()?;
        let mut imported = 0;
        for line in bytes
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.iter().all(u8::is_ascii_whitespace))
        {
            let result: Value = serde_json::from_slice(line)?;
            if result["success"] != true {
                let error = result["error"].as_str().unwrap_or("服务未返回成功状态");
                return Err(crate::fail(format!(
                    "Typesense 导入集合 `{name}` 失败：{error}"
                )));
            }
            imported += 1;
        }
        if imported != documents.len() {
            return Err(crate::fail(format!(
                "Typesense 集合 `{name}` 返回的导入结果数量不匹配"
            )));
        }
        Ok(())
    }

    pub async fn delete_keys(&self, name: &str, keys: &[Value]) -> Result<()> {
        if keys.is_empty() {
            return Ok(());
        }
        let ids = keys
            .iter()
            .map(|key| quote(&key_text(key)))
            .collect::<Result<Vec<_>>>()?;
        self.delete_documents(name, "filter_by", format!("id:=[{}]", ids.join(",")))
            .await
    }
}

impl Engine for Typesense {
    async fn upsert(&self, index: &Index, documents: &[Document]) -> Result<()> {
        if index.dimensions.is_some() {
            // 缺少向量的 upsert 会保留旧向量，先删除该文档再导入。
            let unembedded = documents
                .iter()
                .filter(|document| {
                    document
                        .fields
                        .get(EMBEDDING_COLUMN)
                        .is_none_or(Value::is_null)
                })
                .map(|document| document.key.clone())
                .collect::<Vec<_>>();
            self.delete(index, &unembedded).await?;
        }
        let schema = json!({"name": index.name, "fields": self.schema_fields(index)});
        self.import_documents(&index.name, documents, &schema, "upsert")
            .await
    }

    async fn delete(&self, index: &Index, keys: &[Value]) -> Result<()> {
        self.delete_keys(&index.name, keys).await
    }

    async fn search(&self, index: &Index, search: &Search) -> Result<Hits> {
        let mut parameters = text_parameters(index, search)?;
        let vector = self.vector_parameters(index, search, &mut parameters)?;
        let mut start = search.offset;
        let end = start.saturating_add(search.limit.unwrap_or(1000));
        let mut first = Value::Null;
        let mut total = 0;
        let mut keys = Vec::new();
        while start < end {
            let wanted = (end - start).min(MAX_PER_PAGE);
            let mut page = parameters.clone();
            if start.is_multiple_of(wanted) {
                page.insert("page".into(), json!((start / wanted).saturating_add(1)));
                page.insert("per_page".into(), json!(wanted));
            } else {
                page.insert("offset".into(), json!(start));
                page.insert("limit".into(), json!(wanted));
            }
            page.extend(search.options.clone());
            let Some(raw) = self.search_page(&index.name, page, vector).await? else {
                return Ok(Hits::new(Vec::new(), 0));
            };
            let before = keys.len();
            keys.extend(
                raw["hits"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|hit| hit["document"]["id"].clone()),
            );
            total = raw["found"].as_u64().unwrap_or_default();
            if first.is_null() {
                first = raw;
            }
            start += wanted;
            if ((keys.len() - before) as u64) < wanted || start >= total {
                break;
            }
        }
        Ok(Hits::new(keys, total).raw(first))
    }

    async fn flush(&self, index: &Index) -> Result<()> {
        self.delete_documents(&index.name, "truncate", "true".into())
            .await
    }

    async fn sync_index(&self, index: &Index) -> Result<()> {
        let path = Self::collection(&index.name, "")?;
        let Some(response) = http_found(
            self.send(Method::GET, &path, true, |request| request)
                .await?,
        )?
        else {
            return self.create(index).await;
        };
        let current: Value = response.json()?;
        let fields = current["fields"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut missing = self.schema_fields(index);
        missing.retain(|field| !fields.iter().any(|item| item["name"] == field["name"]));
        if !missing.is_empty() {
            for field in &mut missing {
                field["optional"] = json!(true);
            }
            http_success(
                self.send_json(Method::PATCH, &path, &json!({"fields":missing}), false)
                    .await?,
            )?;
        }
        Ok(())
    }

    async fn delete_index(&self, name: &str) -> Result<bool> {
        let response = self
            .send(
                Method::DELETE,
                &Self::collection(name, "")?,
                true,
                |request| request,
            )
            .await?;
        Ok(http_found(response)?.is_some())
    }
}

impl Typesense {
    fn vector_parameters(
        &self,
        index: &Index,
        search: &Search,
        parameters: &mut Map<String, Value>,
    ) -> Result<bool> {
        let (vector, similarity, alpha) = match &search.ranking {
            Ranking::Text => return Ok(false),
            Ranking::Semantic {
                vector,
                min_similarity,
            } => (vector, *min_similarity, None),
            Ranking::Hybrid {
                vector,
                min_similarity,
                text_weight,
                semantic_weight,
            } => {
                let scale = text_weight.max(*semantic_weight);
                let text = text_weight / scale;
                let semantic = semantic_weight / scale;
                (vector, *min_similarity, Some(semantic / (text + semantic)))
            }
        };
        let components = match (index.dimensions, vector) {
            (Some(_), Some(vector)) => {
                if alpha.is_none() {
                    parameters.insert("q".into(), json!("*"));
                }
                vector
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            }
            (None, _) if self.embedding_model.is_some() => {
                if alpha.is_none() {
                    parameters.insert("query_by".into(), json!(EMBEDDING_COLUMN));
                    parameters.remove("query_by_weights");
                    parameters.insert("prefix".into(), json!("false"));
                } else {
                    let query_by = parameters["query_by"].as_str().unwrap_or_default();
                    let prefix = format!("{}false", "true,".repeat(query_by.split(',').count()));
                    parameters.insert(
                        "query_by".into(),
                        json!(format!("{query_by},{EMBEDDING_COLUMN}")),
                    );
                    if let Some(Value::String(weights)) = parameters.get_mut("query_by_weights") {
                        weights.push_str(",0");
                    }
                    parameters.insert("prefix".into(), json!(prefix));
                }
                String::new()
            }
            _ => {
                return Err(crate::fail(
                    "Typesense 语义搜索需要模型应用向量或 TYPESENSE_EMBEDDING_MODEL",
                ));
            }
        };
        let neighbors = search
            .offset
            .saturating_add(search.limit.unwrap_or(1000))
            .max(NEIGHBORS);
        let mut options = vec![format!("k: {neighbors}")];
        if let Some(alpha) = alpha {
            options.push(format!("alpha: {alpha}"));
        }
        if let Some(similarity) = similarity {
            options.push(format!("distance_threshold: {}", 1.0 - similarity));
        }
        parameters.insert(
            "vector_query".into(),
            json!(format!(
                "{EMBEDDING_COLUMN}:([{components}], {})",
                options.join(", ")
            )),
        );
        parameters.insert("exclude_fields".into(), json!(EMBEDDING_COLUMN));
        Ok(true)
    }

    pub async fn search_page(
        &self,
        name: &str,
        parameters: Map<String, Value>,
        vector: bool,
    ) -> Result<Option<Value>> {
        let query = parameters.into_iter().map(|(name, value)| match value {
            Value::String(text) => (name, text),
            other => (name, other.to_string()),
        });
        if !vector {
            let path = Self::collection(name, "/documents/search")?;
            let query = query.collect::<Vec<_>>();
            let response = self
                .send(Method::GET, &path, true, |request| {
                    request.with_query_parameters(query.clone())
                })
                .await?;
            return http_found(response)?
                .map(|response| response.json().map_err(Into::into))
                .transpose();
        }
        let mut query = query
            .map(|(name, value)| (name, Value::String(value)))
            .collect::<Map<_, _>>();
        query.insert("collection".into(), json!(name));
        let body = json!({"searches":[query]});
        let response = self
            .send_json(Method::POST, "/multi_search", &body, true)
            .await?;
        let mut answer: Value = http_success(response)?.json()?;
        let result = answer["results"][0].take();
        match (result["code"].as_u64(), result["error"].as_str()) {
            (Some(404), _) => Ok(None),
            (None, None) if result.is_object() => Ok(Some(result)),
            (_, error) => Err(crate::fail(format!(
                "Typesense 集合 `{name}` 查询失败：{}",
                error.unwrap_or("服务未返回查询结果")
            ))),
        }
    }

    fn schema_fields(&self, index: &Index) -> Vec<Value> {
        let mut fields = schema_fields(index);
        if let Some(dimensions) = index.dimensions {
            fields.push(json!({"name":EMBEDDING_COLUMN,"type":"float[]","num_dim":dimensions,"optional":true}));
        } else if let Some(model) = &self.embedding_model {
            let from = queried_fields(index)
                .map(|field| field.name)
                .collect::<Vec<_>>();
            fields.push(json!({"name":EMBEDDING_COLUMN,"type":"float[]","embed":{"from":from,"model_config":{"model_name":model}}}));
        }
        fields
    }

    async fn delete_documents(&self, name: &str, parameter: &str, value: String) -> Result<()> {
        let response = self
            .send(
                Method::DELETE,
                &Self::collection(name, "/documents")?,
                true,
                |request| request.with_query_parameters([(parameter.into(), value.clone())]),
            )
            .await?;
        http_found(response)?;
        Ok(())
    }
}

fn schema_fields(index: &Index) -> Vec<Value> {
    index.fields.iter().filter(|field| field.name != "id").map(|field| {
        let kind = match field.kind {
            Kind::Text | Kind::Id => "string",
            Kind::Integer | Kind::Timestamp | Kind::Date => "int64",
            Kind::Float => "float",
            Kind::Bool => "bool",
        };
        json!({"name":field.name,"type":kind,"facet":field.filter,"optional":field.optional,"sort":field.sort})
    }).collect()
}

fn text_parameters(index: &Index, search: &Search) -> Result<Map<String, Value>> {
    let fields = queried_fields(index).collect::<Vec<_>>();
    if fields.is_empty() {
        return Err(crate::fail(format!(
            "Typesense 集合 `{}` 需要至少一个可搜索文本字段",
            index.name
        )));
    }
    let terms = if search.terms.trim().is_empty() {
        "*"
    } else {
        &search.terms
    };
    let names = fields
        .iter()
        .map(|field| field.name)
        .collect::<Vec<_>>()
        .join(",");
    let mut parameters = Map::from_iter([
        ("q".into(), json!(terms)),
        ("query_by".into(), json!(names)),
        ("include_fields".into(), json!("id")),
    ]);
    if fields.iter().any(|field| field.weight != 1) {
        let weights = fields
            .iter()
            .map(|field| field.weight.to_string())
            .collect::<Vec<_>>();
        parameters.insert("query_by_weights".into(), json!(weights.join(",")));
    }
    if !search.filters.is_empty() {
        let filters = search
            .filters
            .iter()
            .map(|filter| filter_expression(index, filter))
            .collect::<Result<Vec<_>>>()?;
        parameters.insert("filter_by".into(), json!(filters.join(" && ")));
    }
    if !search.sort.is_empty() {
        if search.sort.iter().any(|sort| sort.field == index.key) {
            return Err(crate::fail(
                "Typesense 以文本 id 保存主键，请指定其他可排序字段",
            ));
        }
        let sort = search
            .sort
            .iter()
            .map(|sort| {
                let order = if sort.descending { "desc" } else { "asc" };
                format!("{}:{order}", sort.field)
            })
            .collect::<Vec<_>>();
        parameters.insert("sort_by".into(), json!(sort.join(",")));
    }
    Ok(parameters)
}

fn queried_fields(index: &Index) -> impl Iterator<Item = &super::Field> {
    weighted_text_fields(index)
        .into_iter()
        .filter(|field| field.name != "id")
}

fn filter_expression(index: &Index, filter: &Filter) -> Result<String> {
    let key = filter.field == index.key;
    let name = if key { "id" } else { &filter.field };
    let is_text = index
        .field(name)
        .is_some_and(|field| matches!(field.kind, Kind::Text | Kind::Id));
    Typesense::filter_expression(index.key, filter, is_text)
}

impl Typesense {
    pub fn filter_expression(key_field: &str, filter: &Filter, is_text: bool) -> Result<String> {
        let key = filter.field == key_field;
        let name = if key { "id" } else { &filter.field };
        let operator = match filter.operator {
            Operator::Eq | Operator::In => ":=",
            Operator::Ne | Operator::NotIn => ":!=",
            _ if key || is_text => {
                return Err(crate::fail(format!(
                    "Typesense 文本字段 `{name}` 只支持等值或集合筛选"
                )));
            }
            Operator::Lt => ":<",
            Operator::Le => ":<=",
            Operator::Gt => ":>",
            Operator::Ge => ":>=",
        };
        let format_value = |value: &Value| {
            if key {
                quote(&key_text(value))
            } else {
                match value {
                    Value::String(text) => quote(text),
                    other => Ok(other.to_string()),
                }
            }
        };
        let value = match &filter.value {
            Value::Array(values) => format!(
                "[{}]",
                values
                    .iter()
                    .map(format_value)
                    .collect::<Result<Vec<_>>>()?
                    .join(",")
            ),
            value => format_value(value)?,
        };
        Ok(format!("{name}{operator}{value}"))
    }
}

fn key_text(key: &Value) -> String {
    key.as_str().map_or_else(|| key.to_string(), str::to_owned)
}

fn quote(text: &str) -> Result<String> {
    if text.contains('`') {
        return Err(crate::fail("Typesense 筛选值不能包含反引号"));
    }
    Ok(format!("`{text}`"))
}
