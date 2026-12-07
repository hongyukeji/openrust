use std::{any::type_name, sync::Arc};

use openrust::{
    contracts::config::Repository, database::eloquent::ModelKeyType, search::Turbopuffer,
};
use serde_json::{Map, Value as Json, json};

use super::{
    Engine, SearchResults,
    remote::{field_name, filters},
};
use crate::{Builder, Error, Result, ScoutFuture, Searchable, jobs, searchable::normalized_key};

const MAX_WINDOW: u64 = 10_000;
const SOFT_DELETED: &str = "__soft_deleted";

pub(crate) struct TurbopufferEngine {
    client: Turbopuffer,
    config: Arc<dyn Repository>,
    soft_delete: bool,
}

impl TurbopufferEngine {
    pub(crate) fn configured(config: Arc<dyn Repository>, soft_delete: bool) -> Result<Self> {
        let client = Turbopuffer::from_config(config.get("scout.turbopuffer").unwrap_or_default())?;
        Ok(Self {
            client,
            config,
            soft_delete,
        })
    }

    pub(crate) async fn drop_namespace(&self, name: &str) -> Result<()> {
        openrust::search::Engine::delete_index(&self.client, name).await?;
        Ok(())
    }

    fn model_settings<M: Searchable>(&self) -> Json {
        self.config
            .get("scout.turbopuffer.model-settings")
            .and_then(|settings| settings.get(type_name::<M>()).cloned())
            .unwrap_or_default()
    }

    fn schema<M: Searchable>(&self, model: &M) -> Result<Map<String, Json>> {
        let settings = self.model_settings::<M>();
        let mut schema = match settings.get("schema") {
            None | Some(Json::Null) => Map::new(),
            Some(Json::Object(schema)) => schema.clone(),
            _ => {
                return Err(Error::InvalidConfiguration(
                    "Turbopuffer schema 必须为对象".into(),
                ));
            }
        };
        for (attribute, _) in searchable_attributes(&settings)? {
            let entry = schema.entry(attribute).or_insert_with(|| json!("string"));
            if let Json::String(kind) = entry {
                *entry = json!({"type":kind,"full_text_search":true});
            } else if let Some(options) = entry.as_object_mut() {
                options
                    .entry("full_text_search")
                    .or_insert(Json::Bool(true));
            } else {
                return Err(Error::InvalidConfiguration(
                    "Turbopuffer 字段结构须为字符串或对象".into(),
                ));
            }
        }
        schema.entry("id").or_insert_with(|| {
            json!(if model.get_scout_key_type() == ModelKeyType::Integer {
                "uint"
            } else {
                "string"
            })
        });
        if self.soft_delete && model.get_deleted_at_column().is_some() {
            schema.entry(SOFT_DELETED).or_insert_with(|| json!("int"));
        }
        Ok(schema)
    }

    async fn query<M: Searchable>(
        &self,
        builder: &Builder<M>,
        offset: u64,
        limit: u64,
        count: bool,
    ) -> Result<SearchResults> {
        if builder.callback.is_some() {
            return Err(Error::NotSupported(
                "Turbopuffer 不支持 SQL 搜索回调，加载模型时可使用 query 回调".into(),
            ));
        }
        let limit = limit.min(MAX_WINDOW.saturating_sub(offset));
        let name = match &builder.index {
            Some(name) => name.clone(),
            None => builder
                .manager
                .in_context(|| builder.model.searchable_as())?,
        };
        let mut parameters =
            builder.options.as_object().cloned().ok_or_else(|| {
                Error::InvalidConfiguration("Turbopuffer 查询选项必须为对象".into())
            })?;
        for unsupported in ["queries", "aggregate_by", "group_by", "rerank_by"] {
            if parameters.contains_key(unsupported) {
                return Err(Error::NotSupported(format!(
                    "Scout Turbopuffer 查询不支持 {unsupported}"
                )));
            }
        }
        for paging in ["limit", "top_k", "offset"] {
            parameters.remove(paging);
        }
        let key = builder.model.get_scout_key_name();
        let mut clauses: Vec<_> = filters(builder)?
            .iter()
            .map(|filter| Turbopuffer::filter_expression(&key, filter))
            .collect();
        clauses.extend(
            parameters
                .remove("filters")
                .filter(|value| !value.is_null()),
        );
        let filters = combine("And", clauses);
        let (rank, matching) = self.rank(builder, &key, parameters.remove("rank_by"))?;
        for (option, include) in [("include_attributes", true), ("exclude_attributes", false)] {
            if let Some(Json::Array(fields)) = parameters.get_mut(option) {
                fields.retain(|field| field != "id");
                if include {
                    fields.push(json!("id"));
                }
            }
        }
        let consistency = parameters.get("consistency").cloned();
        parameters.insert("rank_by".into(), rank);
        parameters.insert("limit".into(), json!(limit));
        if offset != 0 {
            parameters.insert("offset".into(), json!(offset));
        }
        if let Some(filters) = &filters {
            parameters.insert("filters".into(), filters.clone());
        }
        let mut raw = if limit == 0 {
            json!({"rows":[]})
        } else {
            let Some(raw) = self
                .client
                .query_namespace(&name, &Json::Object(parameters))
                .await?
            else {
                return Ok(SearchResults {
                    raw: json!({"rows":[],"total":0}),
                    ..Default::default()
                });
            };
            raw
        };
        let ids = raw["rows"]
            .as_array()
            .ok_or_else(|| {
                Error::InvalidConfiguration("Turbopuffer 查询响应缺少 rows 数组".into())
            })?
            .iter()
            .map(|row| {
                jobs::key_from_json(&row["id"]).map(|key| normalized_key(&builder.model, key))
            })
            .collect::<Result<Vec<_>>>()?;
        let total = if count {
            let mut request = json!({"aggregate_by":{"count":["Count"]}});
            if let Some(filters) = combine("And", filters.into_iter().chain(matching).collect()) {
                request["filters"] = filters;
            }
            if let Some(consistency) = consistency {
                request["consistency"] = consistency;
            }
            self.client
                .query_namespace(&name, &request)
                .await?
                .and_then(|row| row["aggregations"]["count"].as_u64())
                .unwrap_or_default()
                .min(MAX_WINDOW)
        } else {
            ids.len() as u64
        };
        raw["total"] = json!(total);
        Ok(SearchResults { ids, total, raw })
    }

    fn rank<M: Searchable>(
        &self,
        builder: &Builder<M>,
        key: &str,
        custom: Option<Json>,
    ) -> Result<(Json, Option<Json>)> {
        if let Some(custom) = custom.filter(|value| !value.is_null()) {
            if !builder.orders.is_empty() {
                return Err(Error::InvalidConfiguration(
                    "Turbopuffer 自定义排名不能同时指定排序".into(),
                ));
            }
            return Ok((custom, None));
        }
        if builder.query.trim().is_empty() || builder.query == "*" {
            let rank = match builder.orders.as_slice() {
                [] => json!(["id", "asc"]),
                [(field, direction)] => {
                    field_name(field)?;
                    json!([if field == key { "id" } else { field }, direction])
                }
                _ => {
                    return Err(Error::NotSupported(
                        "Turbopuffer 空词查询只支持一个排序字段".into(),
                    ));
                }
            };
            return Ok((rank, None));
        }
        if !builder.orders.is_empty() {
            return Err(Error::NotSupported(
                "Turbopuffer 全文查询使用 BM25 排名".into(),
            ));
        }
        let fields = searchable_attributes(&self.model_settings::<M>())?;
        let mut ranking = Vec::new();
        let mut matching = Vec::new();
        for (field, weight) in fields {
            let bm25 = json!([field, "BM25", builder.query]);
            ranking.push(if weight == 1.0 {
                bm25
            } else {
                json!(["Product", weight, bm25])
            });
            matching.push(json!([field, "ContainsAnyToken", builder.query]));
        }
        let rank = combine("Sum", ranking).ok_or_else(|| {
            Error::InvalidConfiguration("Turbopuffer 全文查询需要 searchable-attributes".into())
        })?;
        Ok((rank, combine("Or", matching)))
    }
}

impl<M: Searchable> Engine<M> for TurbopufferEngine {
    fn update<'a>(&'a self, models: &'a [M]) -> ScoutFuture<'a, ()> {
        Box::pin(async move {
            let Some(first) = models.first() else {
                return Ok(());
            };
            let mut rows = Vec::new();
            for model in models {
                let mut row = model.to_searchable_array()?;
                if row.is_empty() {
                    continue;
                }
                row.extend(model.scout_metadata().clone());
                if self.soft_delete && model.get_deleted_at_column().is_some() {
                    row.insert(SOFT_DELETED.into(), json!(u8::from(model.trashed())));
                }
                row.insert("id".into(), model_key(model)?);
                rows.push(Json::Object(row));
            }
            if !rows.is_empty() {
                self.client
                    .write_namespace(
                        &first.indexable_as()?,
                        &json!({"upsert_rows":rows,"schema":self.schema(first)?}),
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
        Box::pin(self.query(
            builder,
            0,
            builder.limit.map_or(1000, |limit| limit as u64),
            false,
        ))
    }

    fn paginate<'a>(
        &'a self,
        builder: &'a Builder<M>,
        per_page: u64,
        page: u64,
    ) -> ScoutFuture<'a, SearchResults> {
        Box::pin(self.query(
            builder,
            page.saturating_sub(1).saturating_mul(per_page),
            per_page,
            true,
        ))
    }

    fn flush<'a>(&'a self, model: &'a M) -> ScoutFuture<'a, ()> {
        Box::pin(async move { self.drop_namespace(&model.indexable_as()?).await })
    }

    fn create_index<'a>(&'a self, _: &'a str, _: &'a Json) -> ScoutFuture<'a, ()> {
        Box::pin(async {
            Err(Error::NotSupported(
                "Turbopuffer 在首次同步时创建命名空间".into(),
            ))
        })
    }

    fn delete_index<'a>(&'a self, name: &'a str) -> ScoutFuture<'a, ()> {
        Box::pin(self.drop_namespace(name))
    }
}

fn model_key(model: &impl Searchable) -> Result<Json> {
    let key = model
        .get_scout_key()
        .ok_or_else(|| Error::InvalidConfiguration("可搜索模型必须有 Scout 主键".into()))?;
    let key = jobs::key_to_json(key)?;
    if key.is_number() && key.as_u64().is_none() {
        return Err(Error::InvalidConfiguration(
            "Turbopuffer 数字主键须为非负整数".into(),
        ));
    }
    Ok(key)
}

fn searchable_attributes(settings: &Json) -> Result<Vec<(String, f64)>> {
    let invalid = || {
        Error::InvalidConfiguration(
            "Turbopuffer searchable-attributes 须声明字段名及非负权重".into(),
        )
    };
    let attributes = match settings.get("searchable-attributes") {
        None | Some(Json::Null) => Vec::new(),
        Some(Json::Array(attributes)) => attributes
            .iter()
            .map(|attribute| {
                attribute
                    .as_str()
                    .map(|attribute| (attribute.to_owned(), 1.0))
                    .ok_or_else(invalid)
            })
            .collect::<Result<_>>()?,
        Some(Json::Object(attributes)) => attributes
            .iter()
            .map(|(attribute, weight)| {
                weight
                    .as_f64()
                    .filter(|weight| weight.is_finite() && *weight >= 0.0)
                    .map(|weight| (attribute.clone(), weight))
                    .ok_or_else(invalid)
            })
            .collect::<Result<_>>()?,
        _ => return Err(invalid()),
    };
    for (attribute, _) in &attributes {
        field_name(attribute)?;
    }
    Ok(attributes)
}

fn combine(operator: &str, mut clauses: Vec<Json>) -> Option<Json> {
    match clauses.len() {
        0 => None,
        1 => clauses.pop(),
        _ => Some(json!([operator, clauses])),
    }
}
