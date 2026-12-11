//! 队列模型字段按主键和来源连接保存，并按模型类型和连接批量恢复。

use std::collections::{BTreeMap, HashMap};

use futures_util::future::BoxFuture;
use serde_json::Value as Json;

use crate::{
    Result,
    database::{
        Db, Value,
        eloquent::{Builder, Model},
    },
    support::facades::Facade as _,
};

use super::{
    MissingModels,
    queueable::{
        __undecodable, DefaultKind, Field, Group, ModelField, ModelKind, ModelRows, Pending,
    },
};

struct Rows<M> {
    required: Vec<QueuedKey>,
    optional: Vec<QueuedKey>,
    found: BTreeMap<Option<String>, HashMap<String, M>>,
}

impl<M> Default for Rows<M> {
    fn default() -> Self {
        Self {
            required: Vec::new(),
            optional: Vec::new(),
            found: BTreeMap::new(),
        }
    }
}

#[derive(Clone)]
struct QueuedKey {
    key: Json,
    connection: Option<String>,
}

impl QueuedKey {
    fn for_model<M: Model>(model: &M) -> Result<Self> {
        let key = key(model)?;
        let connection = model.get_queueable_connection().and_then(|name| {
            let unbound = M::from_state(Default::default());
            let is_default = match unbound.get_queueable_connection() {
                Some(default) => default == name,
                None => Db::get_facade_root()
                    .ok()
                    .and_then(|manager| manager.configured_default_connection().ok())
                    .is_some_and(|default| default == name),
            };
            (!is_default).then(|| name.to_owned())
        });
        Ok(Self { key, connection })
    }

    fn into_json(self) -> Json {
        match self.connection {
            Some(connection) => serde_json::json!({"key": self.key, "connection": connection}),
            None => self.key,
        }
    }

    fn from_json(value: Json) -> Result<Self> {
        if let Json::Object(mut fields) = value {
            if fields.len() == 2
                && let Some(Json::String(connection)) = fields.remove("connection")
                && !connection.is_empty()
                && let Some(key) = fields.remove("key")
            {
                database_key(&key)?;
                return Ok(Self {
                    key,
                    connection: Some(connection),
                });
            }
            return Err(__undecodable("模型主键或连接无效"));
        }
        database_key(&value)?;
        Ok(Self {
            key: value,
            connection: None,
        })
    }
}

impl<M> Rows<M> {
    fn get(&self, key: &QueuedKey) -> Option<&M> {
        self.found.get(&key.connection)?.get(&key.key.to_string())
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
            let mut by_connection = BTreeMap::<Option<&str>, BTreeMap<String, Value>>::new();
            for key in self.required.iter().chain(&self.optional) {
                by_connection
                    .entry(key.connection.as_deref())
                    .or_default()
                    .insert(key.key.to_string(), database_key(&key.key)?);
            }
            for (connection, keys) in by_connection {
                let model = M::from_state(Default::default());
                let query = match connection {
                    Some(name) => Builder::for_model(&model, &Db::connection(Some(name))?),
                    None => model.new_query_without_relationships()?,
                };
                let keys = keys.into_values().collect::<Vec<_>>();
                let models = query
                    .without_global_scopes()
                    .use_write_pdo()
                    .find_many_values(&keys)
                    .await?;
                let found = self.found.entry(connection.map(str::to_owned)).or_default();
                for model in models {
                    found.insert(key(&model)?.to_string(), model);
                }
            }
            let mut missing: Vec<_> = self
                .required
                .iter()
                .filter(|key| self.get(key).is_none())
                .map(|key| {
                    key.key
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| key.key.to_string())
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
    let key = QueuedKey::for_model(model)?;
    rows.group::<Rows<M>>()
        .found
        .entry(key.connection.clone())
        .or_default()
        .insert(key.key.to_string(), model.without_relations());
    Ok(key.into_json())
}

fn collect<M: Model>(rows: &mut ModelRows, key: &QueuedKey, required: bool) {
    let group = rows.group::<Rows<M>>();
    if required {
        group.required.push(key.clone());
    } else {
        group.optional.push(key.clone());
    }
}

fn restored<M: Model + Clone>(rows: &ModelRows, key: &QueuedKey) -> Option<M> {
    rows.loaded::<Rows<M>>().get(key).cloned()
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
        let key = QueuedKey::from_json(key)?;
        collect::<M>(rows, &key, true);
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
        let key = QueuedKey::from_json(key)?;
        collect::<M>(rows, &key, true);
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
        let keys = keys
            .into_iter()
            .map(QueuedKey::from_json)
            .collect::<Result<Vec<_>>>()?;
        for key in &keys {
            collect::<M>(rows, key, false);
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
