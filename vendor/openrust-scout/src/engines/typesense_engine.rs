use std::{any::type_name, sync::Arc, time::Duration};

use openrust::{
    contracts::config::Repository,
    search::{self, Document, Typesense, TypesenseNode, TypesenseRetry},
};
use serde_json::{Map, Value as Json, json};

use super::{
    Engine, SearchResults,
    remote::{field_name, filters},
};
use crate::{
    Builder, Error, Result, ScoutFuture, SearchEmbedding, Searchable, jobs,
    searchable::normalized_key,
};

mod embedding;
use embedding::Embedding;

const SOFT_DELETED: &str = "__soft_deleted";
const PER_REQUEST: u64 = 250;

#[derive(Clone)]
pub(crate) struct TypesenseEngine {
    client: Arc<Typesense>,
    config: Arc<dyn Repository>,
    soft_delete: bool,
}

impl TypesenseEngine {
    pub(crate) fn configured(
        config: Arc<dyn Repository>,
        settings: &Json,
        soft_delete: bool,
    ) -> Result<Self> {
        let nearest = settings.get("nearest_node").filter(|node| !node.is_null());
        let nodes = settings["nodes"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut nodes = nearest
            .into_iter()
            .chain(nodes.iter())
            .map(parse_node)
            .collect::<Result<Vec<_>>>()?;
        if nodes.is_empty() {
            nodes.push(parse_node(&Json::Null)?);
        }
        let api_key = settings["api_key"].as_str().unwrap_or_default();
        let retry = TypesenseRetry {
            connect_timeout: duration(settings, "connection_timeout_seconds", 2.0)?,
            health_check_interval: duration(settings, "healthcheck_interval_seconds", 30.0)?,
            retry_interval: duration(settings, "retry_interval_seconds", 0.1)?,
            retries: setting_u64(settings, "num_retries", 3)?
                .try_into()
                .map_err(|_| {
                    Error::InvalidConfiguration("Typesense num_retries 超出范围".into())
                })?,
        };
        Ok(Self {
            client: Arc::new(Typesense::with_nodes(nodes, api_key, retry)?),
            config,
            soft_delete,
        })
    }

    fn model_settings<M: Searchable>(&self) -> Json {
        self.config
            .get("scout.typesense.model-settings")
            .and_then(|settings| settings.get(type_name::<M>()).cloned())
            .unwrap_or_default()
    }

    fn schema<M: Searchable>(
        &self,
        model: &M,
        name: &str,
        embedding: Option<&Embedding>,
    ) -> Result<Json> {
        let mut schema = match model.typesense_collection_schema()? {
            Some(schema) => schema,
            None => self.model_settings::<M>()["collection-schema"]
                .as_object()
                .cloned()
                .ok_or_else(|| {
                    Error::InvalidConfiguration(format!(
                        "Typesense 集合 `{name}` 缺少 collection-schema"
                    ))
                })?,
        };
        schema.insert("name".into(), json!(name));
        let fields = schema
            .get_mut("fields")
            .and_then(Json::as_array_mut)
            .ok_or_else(|| {
                Error::InvalidConfiguration("Typesense 集合结构缺少 fields 数组".into())
            })?;
        if self.soft_delete
            && model.get_deleted_at_column().is_some()
            && !fields.iter().any(|field| field["name"] == SOFT_DELETED)
        {
            fields.push(json!({"name":SOFT_DELETED,"type":"int32","facet":true}));
        }
        if let Some(embedding) = embedding {
            embedding.prepare_field(fields)?;
        }
        Ok(Json::Object(schema))
    }

    fn import_action(&self) -> Result<String> {
        let action = self
            .config
            .get("scout.typesense.import_action")
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_else(|| "upsert".into());
        if !matches!(action.as_str(), "upsert" | "create" | "update" | "emplace") {
            return Err(Error::InvalidConfiguration(format!(
                "无效的 Typesense 导入操作 `{action}`"
            )));
        }
        Ok(action)
    }

    pub(crate) async fn drop_collection(&self, name: &str) -> Result<()> {
        openrust::search::Engine::delete_index(self.client.as_ref(), name).await?;
        Ok(())
    }

    fn parameters<M: Searchable>(&self, builder: &Builder<M>) -> Result<Map<String, Json>> {
        if builder.callback.is_some() {
            return Err(Error::NotSupported(
                "Typesense 不支持 SQL 搜索回调，加载模型时可使用 query 回调".into(),
            ));
        }
        let settings = self.model_settings::<M>();
        let mut parameters = Map::from_iter([
            (
                "q".into(),
                json!(if builder.query.trim().is_empty() {
                    "*"
                } else {
                    builder.query.as_str()
                }),
            ),
            ("highlight_start_tag".into(), json!("<mark>")),
            ("highlight_end_tag".into(), json!("</mark>")),
            ("snippet_threshold".into(), json!(30)),
            ("prefix".into(), json!(true)),
        ]);
        if let Some(configured) = settings["search-parameters"].as_object() {
            parameters.extend(configured.clone());
        }
        parameters.extend(builder.model.typesense_search_parameters()?);
        let options = builder
            .options
            .as_object()
            .ok_or_else(|| Error::InvalidConfiguration("Typesense 查询选项必须为对象".into()))?;
        parameters.extend(options.clone());
        if !builder.semantic_search
            && parameters
                .get("query_by")
                .and_then(Json::as_str)
                .is_none_or(|value| value.trim().is_empty())
        {
            return Err(Error::InvalidConfiguration(
                "Typesense 文本查询需要 query_by".into(),
            ));
        }
        let mut expressions = filters(builder)?
            .iter()
            .map(|filter| {
                let text = filter.value.is_string();
                Typesense::filter_expression(&builder.model.get_scout_key_name(), filter, text)
            })
            .collect::<openrust::Result<Vec<_>>>()?;
        if let Some(extra) = parameters
            .get("filter_by")
            .and_then(Json::as_str)
            .filter(|value| !value.is_empty())
        {
            expressions.insert(0, format!("({extra})"));
        }
        if !expressions.is_empty() {
            parameters.insert("filter_by".into(), json!(expressions.join(" && ")));
        }
        if !builder.orders.is_empty() {
            let mut orders = Vec::new();
            if let Some(configured) = parameters
                .get("sort_by")
                .and_then(Json::as_str)
                .filter(|order| !order.is_empty())
            {
                orders.push(configured.to_owned());
            }
            for (field, direction) in &builder.orders {
                field_name(field)?;
                if field == &builder.model.get_scout_key_name() || field == "id" {
                    return Err(Error::NotSupported(
                        "Typesense 请使用可排序的非主键字段".into(),
                    ));
                }
                orders.push(format!("{field}:{direction}"));
            }
            parameters.insert("sort_by".into(), json!(orders.join(",")));
        }
        for (option, include) in [("include_fields", true), ("exclude_fields", false)] {
            if let Some(fields) = parameters.get_mut(option) {
                let names = fields.as_str().ok_or_else(|| {
                    Error::InvalidConfiguration(format!(
                        "Typesense {option} 必须为逗号分隔的字符串"
                    ))
                })?;
                let mut names: Vec<_> = names
                    .split(',')
                    .map(str::trim)
                    .filter(|name| !name.is_empty() && *name != "id")
                    .collect();
                if include {
                    names.push("id");
                }
                *fields = json!(names.join(","));
            }
        }
        Ok(parameters)
    }

    async fn search_range<M: Searchable>(
        &self,
        builder: &Builder<M>,
        mut offset: u64,
        limit: u64,
    ) -> Result<SearchResults> {
        let name = match &builder.index {
            Some(name) => name.clone(),
            None => builder
                .manager
                .in_context(|| builder.model.searchable_as())?,
        };
        let mut parameters = self.parameters(builder)?;
        for reserved in ["page", "per_page", "offset", "limit"] {
            parameters.remove(reserved);
        }
        let end = offset.saturating_add(limit);
        if builder.semantic_search || builder.hybrid_search.is_some() {
            let embedding =
                Embedding::configured(&self.model_settings::<M>())?.ok_or_else(|| {
                    Error::InvalidConfiguration(format!(
                        "模型 {} 未配置 Typesense 嵌入",
                        type_name::<M>()
                    ))
                })?;
            embedding
                .apply_query(builder, &mut parameters, end.max(1000))
                .await?;
        }
        let mut result = SearchResults::default();
        while offset < end {
            let wanted = (end - offset).min(PER_REQUEST);
            let mut page = parameters.clone();
            if offset.is_multiple_of(wanted) {
                page.insert("page".into(), json!(offset / wanted + 1));
                page.insert("per_page".into(), json!(wanted));
            } else {
                page.insert("offset".into(), json!(offset));
                page.insert("limit".into(), json!(wanted));
            }
            let vector = page.contains_key("vector_query");
            let Some(mut raw) = self.client.search_page(&name, page, vector).await? else {
                break;
            };
            let hit_key = if raw["grouped_hits"].is_array() {
                "grouped_hits"
            } else {
                "hits"
            };
            let batch = raw[hit_key]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            for hit in batch {
                let key = if hit_key == "hits" {
                    &hit["document"]["id"]
                } else {
                    &hit["hits"][0]["document"]["id"]
                };
                result
                    .ids
                    .push(normalized_key(&builder.model, jobs::key_from_json(key)?));
            }
            let received = batch.len() as u64;
            result.total = raw["found"].as_u64().unwrap_or_default();
            if result.raw.is_null() {
                result.raw = raw;
            } else if let (Some(all), Some(next)) = (
                result.raw[hit_key].as_array_mut(),
                raw[hit_key].take().as_array_mut(),
            ) {
                all.append(next);
            }
            offset += wanted;
            if received < wanted || offset >= result.total {
                break;
            }
        }
        Ok(result)
    }
}

fn parse_node(node: &Json) -> Result<TypesenseNode> {
    let port = setting_u64(node, "port", 8108)?
        .try_into()
        .map_err(|_| Error::InvalidConfiguration("Typesense 端口超出范围".into()))?;
    Ok(TypesenseNode::new(
        node["host"].as_str().unwrap_or("localhost"),
        port,
        node["protocol"].as_str().unwrap_or("http"),
        node["path"].as_str().unwrap_or_default(),
    )?)
}

fn setting_u64(settings: &Json, name: &str, default: u64) -> Result<u64> {
    let value = &settings[name];
    match value {
        Json::Null => Some(default),
        Json::Number(value) => value.as_u64(),
        Json::String(value) => value.parse().ok(),
        _ => None,
    }
    .ok_or_else(|| Error::InvalidConfiguration(format!("Typesense {name} 必须为非负整数")))
}

fn duration(settings: &Json, name: &str, default: f64) -> Result<Duration> {
    let value = &settings[name];
    let seconds = match value {
        Json::Null => Some(default),
        Json::Number(value) => value.as_f64(),
        Json::String(value) => value.parse().ok(),
        _ => None,
    };
    seconds
        .and_then(|value| Duration::try_from_secs_f64(value).ok())
        .ok_or_else(|| Error::InvalidConfiguration(format!("Typesense {name} 必须为有效秒数")))
}

impl<M: Searchable> Engine<M> for TypesenseEngine {
    fn supports_semantic_search(&self) -> bool {
        true
    }

    fn update<'a>(&'a self, models: &'a [M]) -> ScoutFuture<'a, ()> {
        Box::pin(async move {
            let Some(first) = models.first() else {
                return Ok(());
            };
            let name = first.indexable_as()?;
            let embedding = Embedding::configured(&self.model_settings::<M>())?;
            let application = embedding
                .as_ref()
                .filter(|embedding| !embedding.is_native());
            let mut documents = Vec::new();
            let mut inputs = Vec::new();
            let mut positions = Vec::new();
            for model in models {
                let mut fields = model.to_searchable_array()?;
                if fields.is_empty() {
                    continue;
                }
                fields.extend(model.scout_metadata().clone());
                if self.soft_delete && model.get_deleted_at_column().is_some() {
                    fields.insert(SOFT_DELETED.into(), json!(u8::from(model.trashed())));
                }
                if let Some(embedding) = application {
                    match model.to_searchable_embedding()? {
                        Some(SearchEmbedding::Text(text)) if !text.trim().is_empty() => {
                            inputs.push(text);
                            positions.push(documents.len());
                        }
                        Some(SearchEmbedding::Vector(vector)) => {
                            embedding.validate_vector(&vector)?;
                            fields.insert(embedding.attribute.clone(), json!(vector));
                        }
                        _ => {
                            return Err(Error::InvalidConfiguration(
                                "Typesense 应用嵌入需要非空文本或预计算向量".into(),
                            ));
                        }
                    }
                }
                documents.push(Document::new(model_key(model)?, fields));
            }
            if let Some(embedding) = application
                && !inputs.is_empty()
            {
                let vectors = search::embed_texts(
                    type_name::<M>(),
                    embedding.application_dimensions()?,
                    inputs,
                )
                .await?;
                for (position, vector) in positions.into_iter().zip(vectors) {
                    documents[position]
                        .fields
                        .insert(embedding.attribute.clone(), json!(vector));
                }
            }
            if !documents.is_empty() {
                self.client
                    .import_documents(
                        &name,
                        &documents,
                        &self.schema(first, &name, embedding.as_ref())?,
                        &self.import_action()?,
                    )
                    .await?;
            }
            Ok(())
        })
    }
    fn delete<'a>(&'a self, models: &'a [M]) -> ScoutFuture<'a, ()> {
        Box::pin(async move {
            if let Some(first) = models.first() {
                let keys = models.iter().map(model_key).collect::<Result<Vec<_>>>()?;
                self.client
                    .delete_keys(&first.indexable_as()?, &keys)
                    .await?;
            }
            Ok(())
        })
    }
    fn search<'a>(&'a self, builder: &'a Builder<M>) -> ScoutFuture<'a, SearchResults> {
        let maximum = self
            .config
            .get("scout.typesense.max_total_results")
            .and_then(|value| value.as_u64())
            .unwrap_or(1000);
        Box::pin(
            self.search_range(
                builder,
                0,
                builder
                    .limit
                    .map_or(PER_REQUEST, |limit| limit as u64)
                    .min(maximum),
            ),
        )
    }
    fn paginate<'a>(
        &'a self,
        builder: &'a Builder<M>,
        per_page: u64,
        page: u64,
    ) -> ScoutFuture<'a, SearchResults> {
        Box::pin(self.search_range(
            builder,
            page.saturating_sub(1).saturating_mul(per_page),
            per_page,
        ))
    }
    fn flush<'a>(&'a self, model: &'a M) -> ScoutFuture<'a, ()> {
        Box::pin(async move { self.drop_collection(&model.indexable_as()?).await })
    }
    fn create_index<'a>(&'a self, _: &'a str, _: &'a Json) -> ScoutFuture<'a, ()> {
        Box::pin(async {
            Err(Error::NotSupported("Typesense 在首次同步时创建集合".into()))
        })
    }
    fn delete_index<'a>(&'a self, name: &'a str) -> ScoutFuture<'a, ()> {
        Box::pin(self.drop_collection(name))
    }
}

fn model_key(model: &impl Searchable) -> Result<Json> {
    let key = model
        .get_scout_key()
        .ok_or_else(|| Error::InvalidConfiguration("可搜索模型必须有 Scout 主键".into()))?;
    jobs::key_to_json(key)
}
