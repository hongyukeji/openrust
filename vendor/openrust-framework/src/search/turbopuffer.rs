use std::time::Duration;

use http::{Method, StatusCode};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Result,
    http::client::{Error as HttpError, Http, RequestBuilder},
};

use super::{
    Document, Engine, Field, Filter, Hits, Index, Kind, Operator, Ranking,
    Search,
    engine::{EngineParameters, http_found, http_success, weighted_text_fields},
    semantic::{EMBEDDING_COLUMN, document_text},
};

const MAX_WINDOW: u64 = 10_000;
const NATIVE_INPUT: &str = "embedding_input";

#[derive(Deserialize)]
#[serde(default)]
struct Settings {
    api_key: Option<String>,
    region: String,
    base_url: Option<String>,
    embedding_model: Option<String>,
    timeout: Option<u64>,
    connect_timeout: Option<u64>,
    retries: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            api_key: None,
            region: "gcp-us-central1".into(),
            base_url: None,
            embedding_model: None,
            timeout: None,
            connect_timeout: None,
            retries: 0,
        }
    }
}

/// 核心模型搜索与扩展共用的 Turbopuffer 客户端。
pub struct Turbopuffer {
    base: String,
    api_key: String,
    embedding_model: Option<String>,
    timeout: Option<Duration>,
    connect_timeout: Option<Duration>,
    attempts: usize,
}

impl Turbopuffer {
    pub(super) fn configured(definition: &EngineParameters) -> Result<Self> {
        Self::from_settings(
            definition
                .json_settings::<Option<Settings>>()?
                .unwrap_or_default(),
        )
    }

    pub fn from_config(settings: Value) -> Result<Self> {
        Self::from_settings(
            serde_json::from_value::<Option<Settings>>(settings)?.unwrap_or_default(),
        )
    }

    fn from_settings(settings: Settings) -> Result<Self> {
        let api_key = settings
            .api_key
            .filter(|key| !key.is_empty())
            .ok_or_else(|| crate::fail("Turbopuffer 需要通过 TURBOPUFFER_API_KEY 配置 API 密钥"))?;
        http::HeaderValue::from_str(&format!("Bearer {api_key}"))
            .map_err(|_| crate::fail("Turbopuffer API 密钥包含无效字符"))?;
        let url = match settings.base_url.filter(|url| !url.is_empty()) {
            Some(url) => url,
            None => {
                let region = settings.region;
                if region.is_empty()
                    || !region
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                {
                    return Err(crate::fail("Turbopuffer 区域名称无效"));
                }
                format!("https://{region}.turbopuffer.com")
            }
        };
        let url = reqwest::Url::parse(&url).map_err(|_| crate::fail("Turbopuffer 服务地址无效"))?;
        if !matches!(url.scheme(), "http" | "https")
            || url.host().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(crate::fail("Turbopuffer 服务地址无效"));
        }
        if settings.timeout == Some(0) || settings.connect_timeout == Some(0) {
            return Err(crate::fail("Turbopuffer 超时须大于零"));
        }
        Ok(Self {
            base: url.as_str().trim_end_matches('/').into(),
            api_key,
            embedding_model: settings
                .embedding_model
                .filter(|model| !model.trim().is_empty()),
            timeout: settings.timeout.map(Duration::from_secs),
            connect_timeout: settings.connect_timeout.map(Duration::from_secs),
            attempts: settings.retries.saturating_add(1),
        })
    }

    fn request(&self) -> Result<RequestBuilder> {
        let mut request = Http::accept_json()?
            .without_redirecting()
            .with_token(&self.api_key);
        if let Some(timeout) = self.timeout {
            request = request.timeout(timeout);
        }
        if let Some(timeout) = self.connect_timeout {
            request = request.connect_timeout(timeout);
        }
        if self.attempts > 1 {
            request = request
                .retry(self.attempts, Duration::from_millis(250))
                .throw_on_retry_failure(false)
                .retry_when(|error| match error {
                    HttpError::Connection(_)
                    | HttpError::ConnectionNotEstablished
                    | HttpError::Timeout => true,
                    HttpError::Status(response) => matches!(
                        response.status().as_u16(),
                        408 | 409 | 429 | 500 | 502 | 503 | 504
                    ),
                    _ => false,
                });
        }
        Ok(request)
    }

    fn namespace(&self, name: &str, suffix: &str) -> Result<String> {
        if !(1..=128).contains(&name.len())
            || matches!(name, "." | "..")
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
        {
            return Err(crate::fail(
                "Turbopuffer 命名空间只支持 1 至 128 个英文字母、数字、下划线、点或连字符",
            ));
        }
        Ok(format!("{}/v2/namespaces/{name}{suffix}", self.base))
    }

    pub async fn query_namespace(&self, name: &str, body: &Value) -> Result<Option<Value>> {
        let response = self
            .request()?
            .post(&self.namespace(name, "/query")?, body)
            .await?;
        if response.status() == StatusCode::ACCEPTED {
            return Err(crate::fail(format!(
                "Turbopuffer 命名空间 `{name}` 的索引正在构建，请稍后重试"
            )));
        }
        http_found(response)?
            .map(|response| response.json().map_err(Into::into))
            .transpose()
    }

    async fn write(&self, index: &Index, mut body: Value) -> Result<()> {
        let mut fields = schema(index);
        if let Some(dimensions) = index.dimensions {
            fields[EMBEDDING_COLUMN] = json!({"type":format!("[{dimensions}]f32"),"ann":true});
            body["distance_metric"] = json!("cosine_distance");
        } else if let Some(model) = self.native_model(index) {
            fields[NATIVE_INPUT] = json!({"type":"string","embed":model,"filterable":false});
            body["distance_metric"] = json!("cosine_distance");
        }
        body["schema"] = fields;
        self.write_namespace(&index.name, &body).await
    }

    pub async fn write_namespace(&self, name: &str, body: &Value) -> Result<()> {
        http_success(
            self.request()?
                .post(&self.namespace(name, "")?, body)
                .await?,
        )?;
        Ok(())
    }

    pub async fn delete_keys(&self, name: &str, keys: &[Value]) -> Result<()> {
        if !keys.is_empty() {
            let response = self
                .request()?
                .post(&self.namespace(name, "")?, &json!({"deletes": keys}))
                .await?;
            http_found(response)?;
        }
        Ok(())
    }

    pub fn filter_expression(key_field: &str, filter: &Filter) -> Value {
        let field = if filter.field == key_field {
            "id"
        } else {
            &filter.field
        };
        let operator = match filter.operator {
            Operator::Eq => "Eq",
            Operator::Ne => "NotEq",
            Operator::Lt => "Lt",
            Operator::Le => "Lte",
            Operator::Gt => "Gt",
            Operator::Ge => "Gte",
            Operator::In => "In",
            Operator::NotIn => "NotIn",
        };
        json!([field, operator, filter.value])
    }

    fn native_model(&self, index: &Index) -> Option<&str> {
        if index.dimensions.is_none() {
            self.embedding_model.as_deref()
        } else {
            None
        }
    }

    fn vector_rank(&self, index: &Index, search: &Search) -> Result<Option<Value>> {
        let (vector, threshold) = match &search.ranking {
            Ranking::Text => return Ok(None),
            Ranking::Semantic {
                vector,
                min_similarity,
            }
            | Ranking::Hybrid {
                vector,
                min_similarity,
                ..
            } => (vector, min_similarity),
        };
        if threshold.is_some() {
            return Err(crate::fail("Turbopuffer 向量查询不支持 min_similarity"));
        }
        if index.dimensions.is_some()
            && let Some(vector) = vector
        {
            return Ok(Some(json!([EMBEDDING_COLUMN, "ANN", vector])));
        }
        if self.native_model(index).is_some() {
            return Ok(Some(json!([NATIVE_INPUT, "ANN", ["Embed", search.terms]])));
        }
        Err(crate::fail(
            "Turbopuffer 语义搜索需要模型应用向量或 TURBOPUFFER_EMBEDDING_MODEL",
        ))
    }
}

impl Engine for Turbopuffer {
    async fn upsert(&self, index: &Index, documents: &[Document]) -> Result<()> {
        if documents.is_empty() {
            return Ok(());
        }
        let native_fields = self
            .native_model(index)
            .map(|_| weighted_text_fields(index));
        let rows = documents
            .iter()
            .map(|document| {
                let mut row = document.fields.clone();
                row.insert("id".into(), document.key.clone());
                if let Some(dimensions) = index.dimensions
                    && row.get(EMBEDDING_COLUMN).is_none_or(Value::is_null)
                {
                    row.insert(
                        EMBEDDING_COLUMN.into(),
                        json!(vec![0.0; dimensions as usize]),
                    );
                }
                if let Some(fields) = &native_fields {
                    let text = document_text(document, fields.iter().copied());
                    row.insert(
                        NATIVE_INPUT.into(),
                        json!(if text.is_empty() {
                            " ".to_owned()
                        } else {
                            text
                        }),
                    );
                }
                row
            })
            .collect::<Vec<_>>();
        self.write(index, json!({"upsert_rows": rows})).await
    }

    async fn delete(&self, index: &Index, keys: &[Value]) -> Result<()> {
        self.delete_keys(&index.name, keys).await
    }

    async fn search(&self, index: &Index, search: &Search) -> Result<Hits> {
        let vector = self.vector_rank(index, search)?;
        let fields = weighted_text_fields(index);
        if fields.is_empty() {
            return Err(crate::fail(format!(
                "Turbopuffer 命名空间 `{}` 需要至少一个可搜索文本字段",
                index.name
            )));
        }
        let blank = search.terms.trim().is_empty();
        let text_rank = || match (blank, search.sort.as_slice()) {
            (false, []) => Ok(rank_by(&fields, &search.terms)),
            (true, []) => Ok(json!(["id", "asc"])),
            (true, [sort]) => Ok(json!([
                attribute(index, &sort.field),
                if sort.descending { "desc" } else { "asc" },
            ])),
            (false, _) => Err(crate::fail(
                "Turbopuffer 有搜索词时按 BM25 排名，不能指定字段排序",
            )),
            (true, _) => Err(crate::fail("Turbopuffer 空词查询只支持一个排序字段")),
        };

        let filters = combine(
            "And",
            search
                .filters
                .iter()
                .map(|filter| Self::filter_expression(index.key, filter))
                .collect(),
        );
        let mut raw = json!({"rows": []});
        let limit = search
            .limit
            .unwrap_or(1000)
            .min(MAX_WINDOW.saturating_sub(search.offset));
        let payload = |rank: Value, offset: Option<u64>, limit: u64| {
            let mut body =
                Map::from_iter([("rank_by".into(), rank), ("limit".into(), json!(limit))]);
            if let Some(offset) = offset {
                body.insert("offset".into(), json!(offset));
            }
            if let Some(filters) = filters.as_ref() {
                body.insert("filters".into(), filters.clone());
            }
            body.extend(search.options.clone());
            Value::Object(body)
        };
        let semantic = vector.is_some();
        let text = if !semantic { Some(text_rank()?) } else { None };
        if limit > 0 {
            let end = search.offset + limit;
            let body = match (&search.ranking, vector) {
                (
                    Ranking::Hybrid {
                        text_weight,
                        semantic_weight,
                        ..
                    },
                    Some(nearest),
                ) => json!({
                    "queries":[payload(rank_by(&fields, &search.terms), None, end), payload(nearest, None, end)],
                    "rerank_by":["RRF", {"weights":[text_weight,semantic_weight]}],
                }),
                (_, Some(nearest)) => payload(nearest, None, end),
                _ => payload(text.expect("已准备文本排名"), Some(search.offset), limit),
            };
            let Some(response) = self.query_namespace(&index.name, &body).await? else {
                return Ok(Hits::new(Vec::new(), 0));
            };
            raw = response;
        }
        let rows = if raw["rows"].is_array() {
            &raw["rows"]
        } else {
            &raw["results"][0]["rows"]
        };
        let keys = rows
            .as_array()
            .into_iter()
            .flatten()
            .skip(if semantic {
                search.offset.min(MAX_WINDOW) as usize
            } else {
                0
            })
            .take(if semantic { limit as usize } else { usize::MAX })
            .map(|row| row["id"].clone())
            .collect::<Vec<_>>();
        let total = if search.count {
            self.count(index, &fields, search, filters).await?
        } else {
            keys.len() as u64
        };
        Ok(Hits::new(keys, total).raw(raw))
    }

    async fn flush(&self, index: &Index) -> Result<()> {
        self.delete_index(&index.name).await?;
        Ok(())
    }

    async fn sync_index(&self, index: &Index) -> Result<()> {
        self.write(index, json!({"create_namespace":true})).await
    }

    async fn delete_index(&self, name: &str) -> Result<bool> {
        let response = self
            .request()?
            .send(Method::DELETE, &self.namespace(name, "")?)
            .await?;
        Ok(http_found(response)?.is_some())
    }
}

impl Turbopuffer {
    async fn count(
        &self,
        index: &Index,
        fields: &[&Field],
        search: &Search,
        filters: Option<Value>,
    ) -> Result<u64> {
        let mut clauses = Vec::new();
        if search.ranking == Ranking::Text && !search.terms.trim().is_empty() {
            let text = fields.iter().map(|field| {
                json!([field.name, "ContainsAnyToken", search.terms, {"last_as_prefix":true}])
            }).collect();
            clauses.extend(combine("Or", text));
        }
        clauses.extend(filters);
        let mut body = json!({"aggregate_by":{"count":["Count"]}});
        if let Some(filters) = combine("And", clauses) {
            body["filters"] = filters;
        }
        Ok(self
            .query_namespace(&index.name, &body)
            .await?
            .and_then(|response| response["aggregations"]["count"].as_u64())
            .unwrap_or_default()
            .min(MAX_WINDOW))
    }
}

fn schema(index: &Index) -> Value {
    let key = if index.key_kind == Kind::Integer {
        "uint"
    } else {
        "string"
    };
    let mut fields = Map::from_iter([("id".into(), json!(key))]);
    fields.extend(
        index
            .fields
            .iter()
            .filter(|field| field.name != index.key && field.name != "id")
            .map(|field| {
                let kind = match field.kind {
                    Kind::Text | Kind::Id => "string",
                    Kind::Integer | Kind::Timestamp | Kind::Date => "int",
                    Kind::Float => "float",
                    Kind::Bool => "bool",
                };
                let value = if field.text.is_some() {
                    json!({"type":kind,"full_text_search":true,"filterable":field.filter})
                } else {
                    json!(kind)
                };
                (field.name.into(), value)
            }),
    );
    Value::Object(fields)
}

fn rank_by(fields: &[&Field], terms: &str) -> Value {
    let last = terms.split_whitespace().last().unwrap_or(terms);
    let ranks = fields.iter().map(|field| {
        let rank = json!(["Sum", [[field.name,"BM25",terms], [field.name,"BM25",last,{"last_as_prefix":true}]]]);
        if field.weight == 1 { rank } else { json!(["Product", field.weight, rank]) }
    }).collect();
    combine("Sum", ranks).expect("已校验文本字段")
}

fn combine(operator: &str, mut values: Vec<Value>) -> Option<Value> {
    match values.len() {
        0 => None,
        1 => values.pop(),
        _ => Some(json!([operator, values])),
    }
}

fn attribute<'a>(index: &Index, name: &'a str) -> &'a str {
    if name == index.key { "id" } else { name }
}
