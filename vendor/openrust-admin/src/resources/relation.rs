use crate::{Field, Resource};
use openrust::{
    database::{Row, query::Builder},
    http::HttpError,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// 只读关联字段。应用按当前身份提供关联查询，后台仅投影编号和展示列。
pub struct BelongsTo {
    pub field: &'static str,
    pub foreign_key: &'static str,
    pub display: &'static str,
    pub scope: fn(&Value) -> Result<Builder<'static>, HttpError>,
}

pub fn columns<R: Resource>(fields: &[&Field]) -> BTreeSet<&'static str> {
    fields
        .iter()
        .map(|field| {
            R::BELONGS_TO
                .iter()
                .find(|r| r.field == field.name)
                .map_or(field.name, |r| r.foreign_key)
        })
        .collect()
}

pub async fn project<R: Resource>(
    actor: &Value,
    rows: Vec<Row>,
    fields: &[&Field],
) -> Result<Vec<Value>, HttpError> {
    let mut records = rows
        .iter()
        .map(|row| crate::resources::project::<R>(row, fields))
        .collect::<Result<Vec<_>, _>>()?;
    for relation in R::BELONGS_TO {
        if !fields.iter().any(|f| f.name == relation.field) {
            continue;
        }
        let keys = rows
            .iter()
            .map(|row| row.try_get::<Option<i64>>(relation.foreign_key))
            .collect::<Result<Vec<_>, _>>()?;
        let ids = keys.iter().copied().flatten().collect::<BTreeSet<_>>();
        let mut labels = BTreeMap::new();
        if !ids.is_empty() {
            for row in (relation.scope)(actor)?
                .select(["id", relation.display])
                .where_in("id", ids.into_iter().map(Into::into).collect())
                .get_rows()
                .await?
            {
                labels.insert(
                    row.try_get::<i64>("id")?,
                    row.try_get::<Option<String>>(relation.display)?,
                );
            }
        }
        for (record, key) in records.iter_mut().zip(keys) {
            record[relation.field] = key
                .and_then(|id| labels.get(&id))
                .and_then(|v| v.clone())
                .into();
        }
    }
    Ok(records)
}
