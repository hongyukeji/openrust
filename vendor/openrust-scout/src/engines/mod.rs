mod algolia_engine;
mod collection_engine;
mod database_engine;
mod meilisearch_engine;
mod null_engine;
mod remote;
mod turbopuffer_engine;
mod typesense_engine;
use crate::{Builder, ScoutFuture, Searchable};
pub(crate) use algolia_engine::AlgoliaEngine;
pub use collection_engine::CollectionEngine;
pub use database_engine::DatabaseEngine;
pub(crate) use meilisearch_engine::MeilisearchEngine;
pub use null_engine::NullEngine;
use openrust::database::Value;
use serde_json::{Map, Value as Json};
use std::collections::HashMap;
pub(crate) use turbopuffer_engine::TurbopufferEngine;
pub(crate) use typesense_engine::TypesenseEngine;
/// Engine results retain the ordered model keys alongside provider-specific data.
#[derive(Clone, Debug, Default)]
pub struct SearchResults {
    pub ids: Vec<Value>,
    pub total: u64,
    pub raw: serde_json::Value,
}
impl SearchResults {
    fn from_models<M: Searchable>(models: &[M], total: u64) -> crate::Result<Self> {
        let rows = models
            .iter()
            .map(M::to_array)
            .collect::<openrust::database::DatabaseResult<Vec<_>>>()?;
        Ok(Self {
            ids: models
                .iter()
                .filter_map(Searchable::get_scout_key)
                .collect(),
            total,
            raw: serde_json::json!({"results": rows, "total": total}),
        })
    }
}
pub trait Engine<M: Searchable>: Send + Sync {
    fn supports_semantic_search(&self) -> bool {
        false
    }
    /// 引擎是否已将模型查询回调用于搜索及计数。
    fn queries_model_rows(&self) -> bool {
        false
    }
    fn update<'a>(&'a self, models: &'a [M]) -> ScoutFuture<'a, ()>;
    fn delete<'a>(&'a self, models: &'a [M]) -> ScoutFuture<'a, ()>;
    fn search<'a>(&'a self, builder: &'a Builder<M>) -> ScoutFuture<'a, SearchResults>;
    fn paginate<'a>(
        &'a self,
        builder: &'a Builder<M>,
        per_page: u64,
        page: u64,
    ) -> ScoutFuture<'a, SearchResults>;
    fn flush<'a>(&'a self, model: &'a M) -> ScoutFuture<'a, ()>;
    fn create_index<'a>(
        &'a self,
        name: &'a str,
        options: &'a serde_json::Value,
    ) -> ScoutFuture<'a, ()>;
    fn delete_index<'a>(&'a self, name: &'a str) -> ScoutFuture<'a, ()>;
    fn map_ids(&self, results: &SearchResults) -> Vec<Value> {
        results.ids.clone()
    }
    fn map_ids_from(&self, results: &SearchResults, _key: &str) -> Vec<Value> {
        self.map_ids(results)
    }
    fn get_total_count(&self, results: &SearchResults) -> u64 {
        results.total
    }
    /// 返回包含模型主键与提供方元数据的原始命中。
    fn metadata_hits<'a>(&self, _results: &'a SearchResults) -> &'a [Json] {
        &[]
    }
    fn metadata_key(&self, model: &M) -> String {
        model.get_scout_key_name()
    }
    fn metadata_fields(&self, hit: &Map<String, Json>) -> Map<String, Json> {
        hit.iter()
            .filter(|(name, _)| name.starts_with('_'))
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect()
    }
    fn keys<'a>(&'a self, builder: &'a Builder<M>) -> ScoutFuture<'a, Vec<Value>> {
        Box::pin(async move { Ok(self.map_ids(&self.search(builder).await?)) })
    }
    fn get<'a>(
        &'a self,
        builder: &'a Builder<M>,
    ) -> ScoutFuture<'a, openrust::database::eloquent::Collection<M>> {
        Box::pin(async move {
            let results = builder.apply_after_raw_search_callback(self.search(builder).await?)?;
            Ok(M::new_collection(self.map(builder, &results).await?))
        })
    }
    fn cursor<'a>(
        &'a self,
        builder: &'a Builder<M>,
    ) -> ScoutFuture<'a, futures_util::stream::BoxStream<'static, crate::Result<M>>> {
        Box::pin(async move {
            let results = builder.apply_after_raw_search_callback(self.search(builder).await?)?;
            Ok(self.lazy_map(builder, &results))
        })
    }
    fn lazy_map(
        &self,
        builder: &Builder<M>,
        results: &SearchResults,
    ) -> futures_util::stream::BoxStream<'static, crate::Result<M>> {
        use futures_util::{StreamExt as _, TryStreamExt as _};
        if results.ids.is_empty() {
            return futures_util::stream::empty().boxed();
        }
        let metadata = hit_metadata(self, &builder.model, self.metadata_hits(results));
        match builder
            .model
            .query_scout_models_by_ids(builder, results.ids.clone())
        {
            Ok(query) => query
                .unordered()
                .in_order_of(
                    builder.model.get_scout_key_name(),
                    crate::searchable::normalized_keys(&builder.model, results.ids.clone()),
                )
                .cursor()
                .map_err(crate::Error::from)
                .map_ok(move |mut model| {
                    apply_hit_metadata(&mut model, &metadata);
                    model
                })
                .boxed(),
            Err(error) => futures_util::stream::once(async { Err(error) }).boxed(),
        }
    }
    fn map<'a>(
        &'a self,
        builder: &'a Builder<M>,
        results: &'a SearchResults,
    ) -> ScoutFuture<'a, Vec<M>> {
        Box::pin(async move {
            if results.ids.is_empty() {
                return Ok(Vec::new());
            }
            let mut models: Vec<_> = builder
                .model
                .get_scout_models_by_ids(builder, results.ids.clone())
                .await?
                .into_iter()
                .collect();
            models.retain(|model| {
                model
                    .get_scout_key()
                    .is_some_and(|id| results.ids.iter().any(|key| same_key(key, &id)))
            });
            models.sort_by_key(|model| {
                results
                    .ids
                    .iter()
                    .position(|id| model.get_scout_key().is_some_and(|key| same_key(id, &key)))
            });
            let metadata = hit_metadata(self, &builder.model, self.metadata_hits(results));
            for model in &mut models {
                apply_hit_metadata(model, &metadata);
            }
            Ok(models)
        })
    }
}

fn hit_metadata<M: Searchable>(
    engine: &(impl Engine<M> + ?Sized),
    model: &M,
    hits: &[Json],
) -> HashMap<Json, Map<String, Json>> {
    use crate::{jobs::key_from_json, searchable::normalized_key};
    let mut metadata = HashMap::new();
    if hits.is_empty() {
        return metadata;
    }
    let primary_key = engine.metadata_key(model);
    for hit in hits.iter().filter_map(Json::as_object) {
        let Some(key) = hit
            .get(&primary_key)
            .and_then(|key| key_from_json(key).ok())
        else {
            continue;
        };
        let Ok(key) = crate::jobs::key_to_json(normalized_key(model, key)) else {
            continue;
        };
        let fields = engine.metadata_fields(hit);
        if !fields.is_empty() {
            metadata.insert(key, fields);
        }
    }
    metadata
}

fn apply_hit_metadata(model: &mut impl Searchable, metadata: &HashMap<Json, Map<String, Json>>) {
    if metadata.is_empty() {
        return;
    }
    if let Some(fields) = model
        .get_scout_key()
        .and_then(|key| {
            crate::jobs::key_to_json(crate::searchable::normalized_key(model, key)).ok()
        })
        .and_then(|key| metadata.get(&key))
    {
        for (name, value) in fields {
            model.with_scout_metadata(name.clone(), value.clone());
        }
    }
}

fn same_key(left: &Value, right: &Value) -> bool {
    let text = |key: &Value| match key {
        Value::Integer(n) => Some(n.to_string()),
        Value::Unsigned(n) => Some(n.to_string()),
        Value::Text(s) => Some(s.clone()),
        _ => None,
    };
    left == right
        || text(left)
            .zip(text(right))
            .is_some_and(|(a, b)| openrust::support::php_loose_string_equal(&a, &b))
}
