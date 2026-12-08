//! 队列模型字段按主键保存，并按模型类型批量恢复。

use std::collections::{HashMap, HashSet};

use futures_util::future::BoxFuture;
use serde_json::Value as Json;

use crate::{
    Result,
    database::{Value, eloquent::Model},
};

use super::{
    MissingModels,
    queueable::{
        __undecodable, DefaultKind, Field, Group, ModelField, ModelKind, ModelRows, Pending,
    },
};

struct Rows<M> {
    required: Vec<Json>,
    optional: Vec<Json>,
    found: HashMap<String, M>,
}

impl<M> Default for Rows<M> {
    fn default() -> Self {
        Self {
            required: Vec::new(),
            optional: Vec::new(),
            found: HashMap::new(),
        }
    }
}

fn key<M: Model>(model: &M) -> Result<Json> {
    Ok(match model.get_key() {
        Some(Value::Integer(key)) => Json::from(*key),
        Some(Value::Unsigned(key)) => Json::from(*key),
        Some(Value::Text(key)) => Json::from(key.clone()),
        Some(Value::Bool(key)) => Json::from(*key),
        Some(Value::Real(key)) if key.is_finite() => Json::from(*key),
        Some(Value::Bytes(key)) => serde_json::to_value(key)?,
        _ => return Err(__undecodable("模型主键无效或未保存")),
    })
}

fn database_key(key: &Json) -> Result<Value> {
    Ok(match key {
        Json::String(key) => Value::Text(key.clone()),
        Json::Bool(key) => Value::Bool(*key),
        Json::Number(key) => {
            if let Some(key) = key.as_i64() {
                Value::Integer(key)
            } else if let Some(key) = key.as_u64() {
                Value::Unsigned(key)
            } else if let Some(key) = key.as_f64() {
                Value::Real(key)
            } else {
                return Err(__undecodable("模型主键数值无效"));
            }
        }
        Json::Array(_) => Value::Bytes(serde_json::from_value(key.clone())?),
        _ => return Err(__undecodable("模型主键无效")),
    })
}

impl<M: Model> Group for Rows<M> {
    fn load(&mut self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            let mut seen = HashSet::new();
            let keys = self
                .required
                .iter()
                .chain(&self.optional)
                .filter(|key| seen.insert(key.to_string()))
                .map(database_key)
                .collect::<Result<Vec<_>>>()?;
            if !keys.is_empty() {
                let models = M::from_state(Default::default())
                    .new_query_without_relationships()?
                    .without_global_scopes()
                    .use_write_pdo()
                    .find_many_values(&keys)
                    .await?;
                for model in models {
                    self.found.insert(key(&model)?.to_string(), model);
                }
            }
            let mut missing: Vec<_> = self
                .required
                .iter()
                .filter(|key| !self.found.contains_key(&key.to_string()))
                .map(|key| {
                    key.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| key.to_string())
                })
                .collect();
            missing.sort_unstable();
            missing.dedup();
            if !missing.is_empty() {
                return Err(MissingModels::new(
                    std::any::type_name::<M>()
                        .rsplit("::")
                        .next()
                        .unwrap_or(std::any::type_name::<M>()),
                    missing,
                )
                .into());
            }
            Ok(())
        })
    }
}

fn record<M: Model + Clone>(rows: &mut ModelRows, model: &M) -> Result<Json> {
    let key = key(model)?;
    rows.group::<Rows<M>>()
        .found
        .insert(key.to_string(), model.without_relations());
    Ok(key)
}

fn collect<M: Model>(rows: &mut ModelRows, key: &Json, required: bool) -> Result<()> {
    database_key(key)?;
    let group = rows.group::<Rows<M>>();
    if required {
        group.required.push(key.clone());
    } else {
        group.optional.push(key.clone());
    }
    Ok(())
}

fn restored<M: Model + Clone>(rows: &ModelRows, key: &Json) -> Option<M> {
    rows.loaded::<Rows<M>>()
        .found
        .get(&key.to_string())
        .cloned()
}

impl<M: Model + Clone> ModelField<M> for Field<M> {
    fn store(&self, value: &M, _: &str, rows: &mut ModelRows) -> Result<Json> {
        record(rows, value)
    }

    fn collect(
        &self,
        stored: Option<Json>,
        name: &str,
        rows: &mut ModelRows,
    ) -> Result<Pending<M>> {
        let key = stored.ok_or_else(|| __undecodable(format!("缺少模型字段 `{name}`")))?;
        collect::<M>(rows, &key, true)?;
        Ok(Pending::models(move |rows| {
            restored(rows, &key).expect("缺少已恢复的模型")
        }))
    }
}

impl<M: Model + Clone> ModelField<Option<M>> for Field<Option<M>> {
    fn store(&self, value: &Option<M>, _: &str, rows: &mut ModelRows) -> Result<Json> {
        value
            .as_ref()
            .map(|model| record(rows, model))
            .transpose()
            .map(|key| key.unwrap_or_default())
    }

    fn collect(
        &self,
        stored: Option<Json>,
        _: &str,
        rows: &mut ModelRows,
    ) -> Result<Pending<Option<M>>> {
        let Some(key) = stored.filter(|key| !key.is_null()) else {
            return Ok(Pending::ready(None));
        };
        collect::<M>(rows, &key, true)?;
        Ok(Pending::models(move |rows| {
            Some(restored(rows, &key).expect("缺少已恢复的可选模型"))
        }))
    }
}

impl<M: Model + Clone> ModelField<Vec<M>> for Field<Vec<M>> {
    fn store(&self, value: &Vec<M>, _: &str, rows: &mut ModelRows) -> Result<Json> {
        value
            .iter()
            .map(|model| record(rows, model))
            .collect::<Result<Vec<_>>>()
            .map(Json::Array)
    }

    fn collect(
        &self,
        stored: Option<Json>,
        name: &str,
        rows: &mut ModelRows,
    ) -> Result<Pending<Vec<M>>> {
        let keys: Vec<Json> = serde_json::from_value(
            stored.ok_or_else(|| __undecodable(format!("缺少模型列表字段 `{name}`")))?,
        )?;
        for key in &keys {
            collect::<M>(rows, key, false)?;
        }
        Ok(Pending::models(move |rows| {
            keys.iter().filter_map(|key| restored(rows, key)).collect()
        }))
    }
}

impl<M: Model> DefaultKind<Option<M>> for ModelKind {
    fn default_value(self) -> Option<M> {
        None
    }
}

impl<M: Model> DefaultKind<Vec<M>> for ModelKind {
    fn default_value(self) -> Vec<M> {
        Vec::new()
    }
}
