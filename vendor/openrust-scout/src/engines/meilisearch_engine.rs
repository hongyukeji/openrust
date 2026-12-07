use std::{any::type_name, sync::Arc};

use openrust::{
    contracts::config::Repository,
    database::{Value, query::Vector},
    search::{self, Document, Filter, Operator},
};
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};

use super::{Engine, SearchResults};
use crate::{Builder, Error, Result, ScoutFuture, SearchEmbedding, Searchable, jobs};

const SOFT_DELETED: &str = "__soft_deleted";

/// 使用框架客户端的 Scout Meilisearch 驱动。
pub struct MeilisearchEngine {
    client: search::Meilisearch,
    config: Arc<dyn Repository>,
    soft_delete: bool,
}

impl MeilisearchEngine {
    pub(crate) fn configured(config: Arc<dyn Repository>, soft_delete: bool) -> Result<Self> {
        let host = config
            .get("scout.meilisearch.host")
            .unwrap_or_else(|| json!("http://localhost:7700"));
        let host = host.as_str().ok_or_else(|| {
            Error::InvalidConfiguration("scout.meilisearch.host 必须为字符串".into())
        })?;
        let key = config
            .get("scout.meilisearch.key")
            .filter(|value| !value.is_null())
            .map(|value| {
                value.as_str().map(str::to_owned).ok_or_else(|| {
                    Error::InvalidConfiguration("scout.meilisearch.key 必须为字符串".into())
                })
            })
            .transpose()?;
        Ok(Self {
            client: search::Meilisearch::new(host.into(), key)?,
            config,
            soft_delete,
        })
    }

    pub(crate) async fn sync_index(
        &self,
        name: &str,
        key: Option<&str>,
        settings: Option<Json>,
        model_uses_soft_deletes: bool,
    ) -> Result<()> {
        let settings = self.prepare_index_settings(settings, model_uses_soft_deletes)?;
        self.client.create_index(name, key).await?;
        self.apply_index_settings(name, settings).await
    }

    pub(crate) fn prepare_index_settings(
        &self,
        settings: Option<Json>,
        model_uses_soft_deletes: bool,
    ) -> Result<Map<String, Json>> {
        let mut settings = match settings {
            None | Some(Json::Null) => Map::new(),
            Some(Json::Object(settings)) => settings,
            Some(_) => {
                return Err(Error::InvalidConfiguration(
                    "Meilisearch 索引设置必须为对象".into(),
                ));
            }
        };
        if self.soft_delete && model_uses_soft_deletes {
            let attributes = settings
                .entry("filterableAttributes")
                .or_insert_with(|| json!([]));
            let attributes = attributes.as_array_mut().ok_or_else(|| {
                Error::InvalidConfiguration("filterableAttributes 必须为数组".into())
            })?;
            if !attributes.iter().any(|value| value == SOFT_DELETED) {
                attributes.push(json!(SOFT_DELETED));
            }
        }
        Ok(settings)
    }

    pub(crate) async fn apply_index_settings(
        &self,
        name: &str,
        settings: Map<String, Json>,
    ) -> Result<()> {
        if !settings.is_empty() {
            self.client
                .update_index_settings(name, &Json::Object(settings))
                .await?;
        }
        Ok(())
    }

    pub(crate) async fn drop_index(&self, name: &str) -> Result<()> {
        search::Engine::delete_index(&self.client, name).await?;
        Ok(())
    }

    async fn perform_search<M: Searchable>(
        &self,
        builder: &Builder<M>,
        page: Option<(u64, u64)>,
    ) -> Result<SearchResults> {
        if builder.callback.is_some() {
            return Err(Error::NotSupported(
                "Meilisearch 不支持 SQL 搜索回调，加载模型时可使用 query 回调".into(),
            ));
        }
        let key = builder.model.get_scout_key_name();
        let name = match &builder.index {
            Some(name) => name.clone(),
            None => builder
                .manager
                .in_context(|| builder.model.searchable_as())?,
        };
        let mut parameters =
            builder.options.as_object().cloned().ok_or_else(|| {
                Error::InvalidConfiguration("Meilisearch 查询选项必须为对象".into())
            })?;
        if let Some(attributes) = parameters.get_mut("attributesToRetrieve") {
            let attributes = attributes.as_array_mut().ok_or_else(|| {
                Error::InvalidConfiguration("attributesToRetrieve 必须为数组".into())
            })?;
            if !attributes.iter().any(|attribute| attribute == &key) {
                attributes.insert(0, json!(key));
            }
        }
        parameters.insert("q".into(), json!(builder.query));
        let filters = filters(builder)?;
        if !filters.is_empty() {
            parameters.insert(
                "filter".into(),
                json!(search::Meilisearch::filter_expression(&filters)),
            );
        }
        if !builder.orders.is_empty() {
            let orders = builder
                .orders
                .iter()
                .map(|(field, direction)| {
                    field_name(field)?;
                    Ok(format!("{field}:{direction}"))
                })
                .collect::<Result<Vec<_>>>()?;
            parameters.insert("sort".into(), json!(orders));
        }
        if let Some((per_page, page)) = page {
            parameters.insert("hitsPerPage".into(), json!(per_page));
            parameters.insert("page".into(), json!(page));
        } else if let Some(limit) = builder.limit {
            parameters.insert("hitsPerPage".into(), json!(limit));
        }
        if let Some(weights) = builder.hybrid_search {
            self.add_ranking(builder, &mut parameters, weights).await?;
        } else if builder.semantic_search {
            self.add_ranking(builder, &mut parameters, (0.0, 1.0))
                .await?;
        }
        let hits = self
            .client
            .search_documents(&name, &key, &parameters)
            .await?;
        let ids = hits
            .keys
            .iter()
            .map(jobs::key_from_json)
            .collect::<Result<_>>()?;
        Ok(SearchResults {
            ids,
            total: hits.total,
            raw: hits.raw,
        })
    }

    fn embedding<M: Searchable>(&self) -> Result<Option<Embedding>> {
        let settings = self.config.get("scout.meilisearch.model-settings");
        let Some(value) = settings
            .as_ref()
            .and_then(|models| models.get(type_name::<M>()))
            .and_then(|model| model.get("embedding"))
        else {
            return Ok(None);
        };
        let setting: Embedding = serde_json::from_value(value.clone()).map_err(|error| {
            Error::InvalidConfiguration(format!(
                "模型 {} 的 Meilisearch 嵌入设置无效：{error}",
                type_name::<M>()
            ))
        })?;
        if setting.embedder.trim().is_empty()
            || setting.dimensions == Some(0)
            || (setting.driver == EmbeddingDriver::Application && setting.dimensions.is_none())
        {
            return Err(Error::InvalidConfiguration(format!(
                "模型 {} 需要有效的嵌入器名称和维数",
                type_name::<M>()
            )));
        }
        Ok(Some(setting))
    }

    async fn add_ranking<M: Searchable>(
        &self,
        builder: &Builder<M>,
        parameters: &mut Map<String, Json>,
        weights: (f64, f64),
    ) -> Result<()> {
        if parameters.contains_key("hybrid") {
            return Err(Error::InvalidConfiguration(
                "语义或混合搜索不能同时设置 Meilisearch hybrid 选项".into(),
            ));
        }
        if let Some(threshold) = builder.minimum_similarity {
            if !(0.0..=1.0).contains(&threshold) {
                return Err(Error::InvalidConfiguration(
                    "Meilisearch 相似度阈值须在 0 到 1 之间".into(),
                ));
            }
            parameters.insert("rankingScoreThreshold".into(), json!(threshold));
        }
        let embedding = self.embedding::<M>()?.ok_or_else(|| {
            Error::InvalidConfiguration(format!(
                "模型 {} 未配置 Meilisearch 嵌入",
                type_name::<M>()
            ))
        })?;
        if let Some(vector) = parameters.get("vector") {
            let vector = serde_json::from_value::<Vec<f32>>(vector.clone())
                .map_err(|_| embedding.invalid_vector())?;
            embedding.validate(&vector)?;
        } else if let Some(dimensions) = embedding.application_dimensions() {
            let vectors =
                search::embed_texts(type_name::<M>(), dimensions, vec![builder.query.clone()])
                    .await?;
            parameters.insert("vector".into(), json!(vectors[0]));
        }
        let (text, semantic) = weights;
        let scale = text.max(semantic);
        let ratio = (semantic / scale) / (text / scale + semantic / scale);
        parameters.insert(
            "hybrid".into(),
            json!({"embedder":embedding.embedder,"semanticRatio":ratio}),
        );
        Ok(())
    }

    async fn documents<M: Searchable>(&self, models: &[M]) -> Result<Vec<Document>> {
        let embedding = self.embedding::<M>()?;
        let application = embedding
            .as_ref()
            .and_then(Embedding::application_dimensions);
        let mut documents = Vec::with_capacity(models.len());
        let mut pending = Vec::new();
        let mut texts = Vec::new();
        for model in models {
            let mut fields = model.to_searchable_array()?;
            if fields.is_empty() {
                continue;
            }
            fields.extend(model.scout_metadata().clone());
            if self.soft_delete && model.get_deleted_at_column().is_some() {
                fields.insert(SOFT_DELETED.into(), json!(u8::from(model.trashed())));
            }
            if let Some(embedding) = embedding.as_ref().filter(|_| application.is_some()) {
                let vector = match model.to_searchable_embedding()? {
                    Some(SearchEmbedding::Text(text)) if !text.trim().is_empty() => {
                        pending.push(documents.len());
                        texts.push(text);
                        None
                    }
                    Some(SearchEmbedding::Vector(vector)) => {
                        embedding.validate(&vector)?;
                        Some(vector)
                    }
                    _ => None,
                };
                embedding.insert(&mut fields, vector)?;
            }
            documents.push(Document::new(model_key(model)?, fields));
        }
        if !texts.is_empty()
            && let Some(embedding) = &embedding
            && let Some(dimensions) = application
        {
            let vectors = search::embed_texts(type_name::<M>(), dimensions, texts).await?;
            for (position, vector) in pending.into_iter().zip(vectors) {
                embedding.insert(&mut documents[position].fields, Some(vector))?;
            }
        }
        Ok(documents)
    }
}

impl<M: Searchable> Engine<M> for MeilisearchEngine {
    fn supports_semantic_search(&self) -> bool {
        true
    }

    fn metadata_hits<'a>(&self, results: &'a SearchResults) -> &'a [Json] {
        results.raw["hits"].as_array().map_or(&[], Vec::as_slice)
    }

    fn update<'a>(&'a self, models: &'a [M]) -> ScoutFuture<'a, ()> {
        Box::pin(async move {
            let Some(first) = models.first() else {
                return Ok(());
            };
            let documents = self.documents(models).await?;
            self.client
                .upsert_documents(
                    &first.indexable_as()?,
                    &first.get_scout_key_name(),
                    &documents,
                    None,
                )
                .await?;
            Ok(())
        })
    }

    fn delete<'a>(&'a self, models: &'a [M]) -> ScoutFuture<'a, ()> {
        Box::pin(async move {
            let Some(first) = models.first() else {
                return Ok(());
            };
            let keys = models.iter().map(model_key).collect::<Result<Vec<_>>>()?;
            self.client
                .delete_documents(&first.indexable_as()?, &keys)
                .await?;
            Ok(())
        })
    }

    fn search<'a>(&'a self, builder: &'a Builder<M>) -> ScoutFuture<'a, SearchResults> {
        Box::pin(self.perform_search(builder, None))
    }

    fn paginate<'a>(
        &'a self,
        builder: &'a Builder<M>,
        per_page: u64,
        page: u64,
    ) -> ScoutFuture<'a, SearchResults> {
        Box::pin(self.perform_search(builder, Some((per_page, page))))
    }

    fn flush<'a>(&'a self, model: &'a M) -> ScoutFuture<'a, ()> {
        Box::pin(async move {
            self.client.flush_documents(&model.indexable_as()?).await?;
            Ok(())
        })
    }

    fn create_index<'a>(&'a self, name: &'a str, options: &'a Json) -> ScoutFuture<'a, ()> {
        Box::pin(self.sync_index(name, options["primaryKey"].as_str(), None, false))
    }

    fn delete_index<'a>(&'a self, name: &'a str) -> ScoutFuture<'a, ()> {
        Box::pin(self.drop_index(name))
    }
}

#[derive(Clone, Copy, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum EmbeddingDriver {
    #[default]
    Application,
    Meilisearch,
}

#[derive(Deserialize)]
struct Embedding {
    embedder: String,
    #[serde(default)]
    driver: EmbeddingDriver,
    dimensions: Option<u32>,
}

impl Embedding {
    fn application_dimensions(&self) -> Option<u32> {
        (self.driver == EmbeddingDriver::Application)
            .then_some(self.dimensions)
            .flatten()
    }

    fn invalid_vector(&self) -> Error {
        let size = self
            .dimensions
            .map_or_else(|| "非空".into(), |dimensions| format!("{dimensions} 维"));
        Error::InvalidConfiguration(format!(
            "Meilisearch 嵌入器 {} 需要{size}有限向量",
            self.embedder
        ))
    }

    fn validate(&self, vector: &[f32]) -> Result<()> {
        if vector.is_empty()
            || self
                .dimensions
                .is_some_and(|size| vector.len() != size as usize)
            || vector.iter().any(|value| !value.is_finite())
        {
            return Err(self.invalid_vector());
        }
        Ok(())
    }

    fn insert(&self, fields: &mut Map<String, Json>, vector: Option<Vector>) -> Result<()> {
        let vectors = fields.entry("_vectors").or_insert_with(|| json!({}));
        let vectors = vectors.as_object_mut().ok_or_else(|| {
            Error::InvalidConfiguration("Meilisearch 文档 _vectors 必须为对象".into())
        })?;
        vectors.insert(self.embedder.clone(), json!(vector));
        Ok(())
    }
}

fn model_key(model: &impl Searchable) -> Result<Json> {
    let key = model
        .get_scout_key()
        .ok_or_else(|| Error::InvalidConfiguration("可搜索模型必须有 Scout 主键".into()))?;
    jobs::key_to_json(key)
}

fn filters<M: Searchable>(builder: &Builder<M>) -> Result<Vec<Filter>> {
    let mut filters = Vec::new();
    for condition in &builder.wheres {
        field_name(&condition.field)?;
        let operator = match condition.operator.as_str() {
            "=" | "==" => Operator::Eq,
            "!=" | "<>" => Operator::Ne,
            "<" => Operator::Lt,
            "<=" => Operator::Le,
            ">" => Operator::Gt,
            ">=" => Operator::Ge,
            _ => {
                return Err(Error::NotSupported(format!(
                    "Meilisearch 不支持筛选运算符 {}",
                    condition.operator
                )));
            }
        };
        filters.push(Filter::new(
            &condition.field,
            operator,
            scalar(&condition.value)?,
        ));
    }
    for (operator, sets) in [
        (Operator::In, &builder.where_ins),
        (Operator::NotIn, &builder.where_not_ins),
    ] {
        for (field, values) in sets {
            field_name(field)?;
            let values = values.iter().map(scalar).collect::<Result<Vec<_>>>()?;
            filters.push(Filter::new(field, operator, Json::Array(values)));
        }
    }
    Ok(filters)
}

fn field_name(field: &str) -> Result<()> {
    if field.split('.').all(|segment| {
        !segment.is_empty()
            && segment
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == b'_')
    }) {
        Ok(())
    } else {
        Err(Error::InvalidConfiguration(format!(
            "无效的 Meilisearch 筛选或排序字段 `{field}`"
        )))
    }
}

fn scalar(value: &Value) -> Result<Json> {
    match value {
        Value::Null => Ok(Json::Null),
        Value::Bool(value) => Ok(json!(value)),
        Value::Integer(value) => Ok(json!(value)),
        Value::Unsigned(value) => Ok(json!(value)),
        Value::Real(value) if value.is_finite() => Ok(json!(value)),
        Value::Text(value) => Ok(json!(value)),
        _ => Err(Error::InvalidConfiguration(
            "Meilisearch 筛选值必须为标量".into(),
        )),
    }
}
