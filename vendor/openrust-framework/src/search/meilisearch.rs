use std::time::Duration;

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    Result,
    http::client::{Http, PendingRequest},
};

use super::semantic::EMBEDDING_COLUMN;
use super::{
    Document, Engine, EngineDefinition, Filter, Hits, Index, Operator, Ranking, Search,
    engine::{http_found as found, http_success as success, weighted_text_fields},
};

const HOST: &str = "http://localhost:7700";
const MANAGED_EMBEDDER: &str = "application";
const INDEX_SEGMENT: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_');
const RANKING_RULES: &[&str] = &[
    "words",
    "typo",
    "proximity",
    "attribute",
    "sort",
    "exactness",
];

#[derive(Deserialize)]
#[serde(default)]
struct Settings {
    host: String,
    key: Option<String>,
    embedder: Option<String>,
    embedding_source: Option<String>,
    embedding_model: Option<String>,
    embedding_api_key: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            host: HOST.into(),
            key: None,
            embedder: None,
            embedding_source: None,
            embedding_model: None,
            embedding_api_key: None,
        }
    }
}

enum Embedder {
    Named(String),
    Managed {
        source: String,
        model: String,
        api_key: Option<String>,
    },
}

pub(super) struct Meilisearch {
    host: String,
    key: Option<String>,
    embedder: Option<Embedder>,
}

impl Meilisearch {
    pub(super) fn configured(definition: &EngineDefinition) -> Result<Self> {
        let settings = definition
            .settings::<Option<Settings>>()?
            .unwrap_or_default();
        let host = reqwest::Url::parse(&settings.host)
            .map_err(|_| crate::fail("Meilisearch 地址必须为有效的 HTTP 或 HTTPS URL"))?;
        if !matches!(host.scheme(), "http" | "https")
            || host.host().is_none()
            || host.query().is_some()
            || host.fragment().is_some()
            || !host.username().is_empty()
            || host.password().is_some()
        {
            return Err(crate::fail(
                "Meilisearch 地址必须为有效的 HTTP 或 HTTPS URL",
            ));
        }
        let name = settings.embedder.filter(|value| !value.is_empty());
        let source = settings.embedding_source.filter(|value| !value.is_empty());
        let embedder = match (name, source) {
            (Some(_), Some(_)) => {
                return Err(crate::fail(
                    "MEILISEARCH_EMBEDDER 与 MEILISEARCH_EMBEDDING_SOURCE 只能设置一个",
                ));
            }
            (Some(name), None) => Some(Embedder::Named(name)),
            (None, None) => None,
            (None, Some(source)) => {
                if !matches!(source.as_str(), "huggingFace" | "openAi") {
                    return Err(crate::fail(
                        "MEILISEARCH_EMBEDDING_SOURCE 仅支持 huggingFace 或 openAi",
                    ));
                }
                let model = settings
                    .embedding_model
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| {
                        crate::fail("配置 Meilisearch 嵌入来源后须设置 MEILISEARCH_EMBEDDING_MODEL")
                    })?;
                let api_key = if source == "openAi" {
                    Some(
                        settings
                            .embedding_api_key
                            .filter(|value| !value.is_empty())
                            .ok_or_else(|| {
                                crate::fail("使用 openAi 嵌入须设置 MEILISEARCH_EMBEDDING_API_KEY")
                            })?,
                    )
                } else {
                    None
                };
                Some(Embedder::Managed {
                    source,
                    model,
                    api_key,
                })
            }
        };
        Ok(Self {
            host: host.as_str().trim_end_matches('/').into(),
            key: settings.key,
            embedder,
        })
    }

    fn request(&self) -> Result<PendingRequest> {
        let request = Http::accept_json()?.without_redirecting();
        Ok(match self.key.as_deref().filter(|key| !key.is_empty()) {
            Some(key) => request.with_token(key),
            None => request,
        })
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.host)
    }

    fn index_url(&self, name: &str, suffix: &str) -> Result<String> {
        if name.is_empty() || matches!(name, "." | "..") {
            return Err(crate::fail("Meilisearch 索引名称无效"));
        }
        let name = utf8_percent_encode(name, INDEX_SEGMENT);
        Ok(self.url(&format!("/indexes/{name}{suffix}")))
    }

    async fn wait_for_task(
        &self,
        task: Value,
        operation: &str,
        accepts_existing: bool,
    ) -> Result<()> {
        let uid = task["taskUid"]
            .as_u64()
            .ok_or_else(|| crate::fail("Meilisearch 响应缺少任务编号"))?;
        let url = self.url(&format!("/tasks/{uid}"));
        let poll = async {
            loop {
                let task: Value = success(self.request()?.get(&url).await?)?.json()?;
                match task["status"].as_str() {
                    Some("succeeded") => return Ok(()),
                    Some("failed")
                        if accepts_existing && task["error"]["code"] == "index_already_exists" =>
                    {
                        return Ok(());
                    }
                    Some(status @ ("failed" | "canceled")) => {
                        let message = task["error"]["message"].as_str().unwrap_or(status);
                        return Err(crate::fail(format!(
                            "Meilisearch {operation}失败：{message}"
                        )));
                    }
                    Some("enqueued" | "processing") => {
                        tokio::time::sleep(Duration::from_millis(50)).await
                    }
                    _ => return Err(crate::fail(format!("Meilisearch 任务 {uid} 的状态无效"))),
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(60), poll)
            .await
            .map_err(|_| crate::fail(format!("等待 Meilisearch {operation}超时，任务编号 {uid}")))?
    }
}

impl Engine for Meilisearch {
    async fn upsert(&self, index: &Index, documents: &[Document]) -> Result<()> {
        if documents.is_empty() {
            return Ok(());
        }
        let body = documents
            .iter()
            .map(|document| {
                let mut fields = document.fields.clone();
                fields.insert(index.key.to_owned(), document.key.clone());
                if index.dimensions.is_some() {
                    let embedding = fields.remove(EMBEDDING_COLUMN).unwrap_or(Value::Null);
                    fields.insert("_vectors".into(), json!({EMBEDDING_COLUMN: embedding}));
                }
                fields
            })
            .collect::<Vec<_>>();
        let response = self
            .request()?
            .with_query_parameters([("primaryKey".into(), index.key.into())])
            .post(&self.index_url(&index.name, "/documents")?, &body)
            .await?;
        success(response)?;
        Ok(())
    }

    async fn delete(&self, index: &Index, keys: &[Value]) -> Result<()> {
        if !keys.is_empty() {
            let response = self
                .request()?
                .post(
                    &self.index_url(&index.name, "/documents/delete-batch")?,
                    keys,
                )
                .await?;
            found(response)?;
        }
        Ok(())
    }

    async fn search(&self, index: &Index, search: &Search) -> Result<Hits> {
        let mut body = serde_json::Map::from_iter([
            ("q".into(), json!(search.terms)),
            ("attributesToRetrieve".into(), json!([index.key])),
        ]);
        let semantics = match &search.ranking {
            Ranking::Text => None,
            Ranking::Semantic {
                vector,
                min_similarity,
            } => Some((vector, *min_similarity, 1.0)),
            Ranking::Hybrid {
                vector,
                min_similarity,
                text_weight,
                semantic_weight,
            } => {
                let scale = text_weight.max(*semantic_weight);
                let text = text_weight / scale;
                let semantic = semantic_weight / scale;
                Some((vector, *min_similarity, semantic / (text + semantic)))
            }
        };
        if let Some((vector, similarity, ratio)) = semantics {
            let name = if let Some(vector) = vector {
                body.insert("vector".into(), json!(vector));
                EMBEDDING_COLUMN
            } else {
                match &self.embedder {
                    Some(Embedder::Named(name)) => name,
                    Some(Embedder::Managed { .. }) => MANAGED_EMBEDDER,
                    None => {
                        return Err(crate::fail(
                            "Meilisearch 语义搜索需要应用向量或已配置的 Meilisearch 嵌入器",
                        ));
                    }
                }
            };
            body.insert(
                "hybrid".into(),
                json!({"embedder":name,"semanticRatio":ratio}),
            );
            if let Some(similarity) = similarity {
                body.insert("rankingScoreThreshold".into(), json!(similarity));
            }
        }
        if !search.filters.is_empty() {
            body.insert("filter".into(), json!(filter_expression(&search.filters)));
        }
        if !search.sort.is_empty() {
            let mut sort = search
                .sort
                .iter()
                .map(|sort| {
                    let direction = if sort.descending { "desc" } else { "asc" };
                    format!("{}:{direction}", sort.field)
                })
                .collect::<Vec<_>>();
            if !search.sort.iter().any(|sort| sort.field == index.key) {
                sort.push(format!("{}:desc", index.key));
            }
            body.insert("sort".into(), json!(sort));
        }
        let offset = search.offset;
        let limit = search.limit.unwrap_or(1000);
        if limit > 0 && offset.is_multiple_of(limit) {
            body.insert("hitsPerPage".into(), json!(limit));
            body.insert("page".into(), json!((offset / limit).saturating_add(1)));
        } else {
            body.insert("offset".into(), json!(offset));
            body.insert("limit".into(), json!(limit));
        }
        body.extend(search.options.clone());
        let response = self
            .request()?
            .post(&self.index_url(&index.name, "/search")?, &body)
            .await?;
        let Some(response) = found(response)? else {
            return Ok(Hits::new(Vec::new(), 0));
        };
        let raw: Value = response.json()?;
        let keys = raw["hits"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|hit| hit[index.key].clone())
            .collect();
        let total = raw["totalHits"]
            .as_u64()
            .or_else(|| raw["estimatedTotalHits"].as_u64())
            .unwrap_or_default();
        Ok(Hits::new(keys, total).raw(raw))
    }

    async fn flush(&self, index: &Index) -> Result<()> {
        let response = self
            .request()?
            .send(
                http::Method::DELETE,
                &self.index_url(&index.name, "/documents")?,
            )
            .await?;
        found(response)?;
        Ok(())
    }

    async fn sync_index(&self, index: &Index) -> Result<()> {
        let url = self.index_url(&index.name, "")?;
        if found(self.request()?.get(&url).await?)?.is_none() {
            let create = json!({ "uid": index.name, "primaryKey": index.key });
            let response = self.request()?.post(&self.url("/indexes"), &create).await?;
            self.wait_for_task(success(response)?.json()?, "创建索引", true)
                .await?;
        }
        let settings_url = self.index_url(&index.name, "/settings")?;
        let current: Value = success(self.request()?.get(&settings_url).await?)?.json()?;
        let rules = current["rankingRules"]
            .as_array()
            .cloned()
            .unwrap_or_else(|| RANKING_RULES.iter().map(|rule| json!(rule)).collect());
        let mut ranking = vec![json!("sort")];
        ranking.extend(rules.into_iter().filter(|rule| rule != "sort"));

        let searchable = weighted_text_fields(index)
            .iter()
            .map(|field| field.name)
            .collect::<Vec<_>>();
        let marked = |role: fn(&super::Field) -> bool| {
            std::iter::once(index.key)
                .chain(
                    index
                        .fields
                        .iter()
                        .filter(|field| field.name != index.key && role(field))
                        .map(|field| field.name),
                )
                .collect::<Vec<_>>()
        };
        let mut body = json!({
            "rankingRules": ranking,
            "searchableAttributes": searchable,
            "filterableAttributes": marked(|field| field.filter),
            "sortableAttributes": marked(|field| field.sort),
        });
        let existing = &current["embedders"];
        let mut embedders = serde_json::Map::new();
        if let Some(dimensions) = index.dimensions {
            embedders.insert(
                EMBEDDING_COLUMN.into(),
                json!({"source":"userProvided","dimensions":dimensions}),
            );
        } else if let Some(Embedder::Managed {
            source,
            model,
            api_key,
        }) = &self.embedder
        {
            let template = index
                .fields
                .iter()
                .filter(|field| field.text.is_some())
                .map(|field| format!("{{{{doc.{}}}}}", field.name))
                .collect::<Vec<_>>()
                .join("\n\n");
            let mut managed = json!({"source":source,"model":model,"documentTemplate":template});
            if let Some(key) = api_key {
                managed["apiKey"] = json!(key);
            }
            embedders.insert(MANAGED_EMBEDDER.into(), managed);
        }
        let using_named =
            matches!(&self.embedder, Some(Embedder::Named(name)) if name == MANAGED_EMBEDDER);
        if !using_named && existing.get(MANAGED_EMBEDDER).is_some() {
            embedders.entry(MANAGED_EMBEDDER).or_insert(Value::Null);
        }
        embedders.retain(|name, wanted| {
            !wanted.as_object().is_some_and(|fields| {
                fields
                    .iter()
                    .all(|(field, value)| field == "apiKey" || existing[name][field] == *value)
            })
        });
        let mut request = self.request()?;
        if !embedders.is_empty() {
            if embedders
                .values()
                .any(|value| value.get("apiKey").is_some())
            {
                request = request.redact_payload();
            }
            body["embedders"] = Value::Object(embedders);
        }
        let response = request.patch(&settings_url, &body).await?;
        self.wait_for_task(success(response)?.json()?, "更新索引设置", false)
            .await
    }

    async fn delete_index(&self, name: &str) -> Result<bool> {
        let url = self.index_url(name, "")?;
        if found(self.request()?.get(&url).await?)?.is_none() {
            return Ok(false);
        }
        Ok(found(self.request()?.send(http::Method::DELETE, &url).await?)?.is_some())
    }
}

fn filter_expression(filters: &[Filter]) -> String {
    fn value(value: &Value) -> String {
        match value {
            Value::String(text) => {
                format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
            }
            other => other.to_string(),
        }
    }

    filters
        .iter()
        .map(|filter| {
            let operator = match filter.operator {
                Operator::Eq => "=",
                Operator::Ne => "!=",
                Operator::Lt => "<",
                Operator::Le => "<=",
                Operator::Gt => ">",
                Operator::Ge => ">=",
                Operator::In => "IN",
                Operator::NotIn => "NOT IN",
            };
            let operand = match &filter.value {
                Value::Array(values) => format!(
                    "[{}]",
                    values.iter().map(value).collect::<Vec<_>>().join(", ")
                ),
                scalar => value(scalar),
            };
            format!("{} {operator} {operand}", filter.field)
        })
        .collect::<Vec<_>>()
        .join(" AND ")
}
