use http::{Method, StatusCode};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Result,
    http::client::{Http, PendingRequest},
};

use super::{
    Document, Engine, EngineDefinition, Field, Filter, Hits, Index, Kind, Operator, Ranking,
    Search,
    engine::{http_found, http_success, weighted_text_fields},
};

const MAX_WINDOW: u64 = 10_000;

#[derive(Deserialize)]
#[serde(default)]
struct Settings {
    api_key: Option<String>,
    region: String,
    base_url: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            api_key: None,
            region: "gcp-us-central1".into(),
            base_url: None,
        }
    }
}

pub(super) struct Turbopuffer {
    base: String,
    api_key: String,
}

impl Turbopuffer {
    pub(super) fn configured(definition: &EngineDefinition) -> Result<Self> {
        let settings = definition
            .settings::<Option<Settings>>()?
            .unwrap_or_default();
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
        Ok(Self {
            base: url.as_str().trim_end_matches('/').into(),
            api_key,
        })
    }

    fn request(&self) -> Result<PendingRequest> {
        Ok(Http::accept_json()?
            .without_redirecting()
            .with_token(&self.api_key))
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

    async fn query(&self, index: &Index, body: Value) -> Result<Option<Value>> {
        let response = self
            .request()?
            .post(&self.namespace(&index.name, "/query")?, &body)
            .await?;
        if response.status() == StatusCode::ACCEPTED {
            return Err(crate::fail(format!(
                "Turbopuffer 命名空间 `{}` 的索引正在构建，请稍后重试",
                index.name
            )));
        }
        http_found(response)?
            .map(|response| response.json().map_err(Into::into))
            .transpose()
    }

    async fn write(&self, index: &Index, mut body: Value) -> Result<()> {
        body["schema"] = schema(index);
        http_success(
            self.request()?
                .post(&self.namespace(&index.name, "")?, &body)
                .await?,
        )?;
        Ok(())
    }
}

impl Engine for Turbopuffer {
    async fn upsert(&self, index: &Index, documents: &[Document]) -> Result<()> {
        if index.dimensions.is_some() {
            return Err(crate::fail("Turbopuffer 模型向量写入尚未接入"));
        }
        if documents.is_empty() {
            return Ok(());
        }
        let rows = documents
            .iter()
            .map(|document| {
                let mut row = document.fields.clone();
                row.insert("id".into(), document.key.clone());
                row
            })
            .collect::<Vec<_>>();
        self.write(index, json!({"upsert_rows": rows})).await
    }

    async fn delete(&self, index: &Index, keys: &[Value]) -> Result<()> {
        if !keys.is_empty() {
            let response = self
                .request()?
                .post(&self.namespace(&index.name, "")?, &json!({"deletes": keys}))
                .await?;
            http_found(response)?;
        }
        Ok(())
    }

    async fn search(&self, index: &Index, search: &Search) -> Result<Hits> {
        if search.ranking != Ranking::Text {
            return Err(crate::fail("Turbopuffer 的语义和混合搜索尚未接入"));
        }
        let fields = weighted_text_fields(index);
        if fields.is_empty() {
            return Err(crate::fail(format!(
                "Turbopuffer 命名空间 `{}` 需要至少一个可搜索文本字段",
                index.name
            )));
        }
        let blank = search.terms.trim().is_empty();
        let rank = match (blank, search.sort.as_slice()) {
            (false, []) => rank_by(&fields, &search.terms),
            (true, []) => json!(["id", "asc"]),
            (true, [sort]) => json!([
                attribute(index, &sort.field),
                if sort.descending { "desc" } else { "asc" },
            ]),
            (false, _) => {
                return Err(crate::fail(
                    "Turbopuffer 有搜索词时按 BM25 排名，不能指定字段排序",
                ));
            }
            (true, _) => return Err(crate::fail("Turbopuffer 空词查询只支持一个排序字段")),
        };

        let filters = combine(
            "And",
            search
                .filters
                .iter()
                .map(|filter| filter_value(index, filter))
                .collect(),
        );
        let mut raw = json!({"rows": []});
        let limit = search
            .limit
            .unwrap_or(1000)
            .min(MAX_WINDOW.saturating_sub(search.offset));
        if limit > 0 {
            let mut body = Map::from_iter([
                ("rank_by".into(), rank),
                ("offset".into(), json!(search.offset)),
                ("limit".into(), json!(limit)),
            ]);
            if let Some(filters) = filters.as_ref() {
                body.insert("filters".into(), filters.clone());
            }
            body.extend(search.options.clone());
            let Some(response) = self.query(index, Value::Object(body)).await? else {
                return Ok(Hits::new(Vec::new(), 0));
            };
            raw = response;
        }
        let keys = raw["rows"]
            .as_array()
            .into_iter()
            .flatten()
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
        if !search.terms.trim().is_empty() {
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
            .query(index, body)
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

fn filter_value(index: &Index, filter: &Filter) -> Value {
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
    json!([attribute(index, &filter.field), operator, filter.value])
}
