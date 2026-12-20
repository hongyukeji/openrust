//! 完全归父记录所有的小型子表。主记录的授权范围与版本覆盖整组子项。
use super::{Field, FieldAccess, FieldType, Resource, translated};
use openrust::{
    contracts::validation::Validator as _,
    database::{
        Connection, Value as DbValue,
        query::{Builder, Values},
    },
    http::HttpError,
    support::{MessageBag, facades::Validator},
    validation::{Data, RuleSet, ValidationException},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub struct HasMany {
    pub name: &'static str,
    pub label: &'static str,
    pub table: &'static str,
    pub foreign_key: &'static str,
    pub position: &'static str,
    /// 多态关联使用固定的类型列和值，禁止客户端传入。
    pub morph: Option<(&'static str, &'static str)>,
    pub fields: &'static [Field],
    pub max: usize,
}

pub(super) fn valid<R: Resource>(valid: impl Fn(&str) -> bool) -> bool {
    let mut names = BTreeSet::new();
    R::HAS_MANY.iter().all(|r| {
        // SQLite 和 MySQL 的列名不区分大小写。普通字段不能覆盖父键、类型或排序列。
        let mut cols = BTreeSet::from([String::from("id")]);
        let mut column = |v| valid(v) && cols.insert(v.to_ascii_lowercase());
        R::VERSION_COLUMN.is_some()
            && !R::form().is_empty()
            && (1..=100).contains(&r.max)
            && !r.fields.is_empty()
            && super::conditions::valid(&r.fields.iter().collect::<Vec<_>>(), &[])
            && valid(r.name)
            && !matches!(
                r.name,
                "versions" | "ids" | "id" | "__proto__" | "constructor" | "prototype"
            )
            && names.insert(r.name)
            && !R::FIELDS.iter().any(|f| f.name == r.name)
            && valid(r.table)
            && column(r.foreign_key)
            && column(r.position)
            && r.morph
                .is_none_or(|(col, tag)| column(col) && !tag.is_empty())
            && r.fields.iter().all(|f| {
                column(f.name)
                    && f.write_rules.is_some()
                    && !f.identity()
                    && !f.hidden_input()
                    && f.valid_options()
                    && !f.sortable
                    && !f.filterable
            })
    })
}

pub(super) fn error(key: &str) -> HttpError {
    let mut messages = MessageBag::default();
    messages.add(key, "关联数据无效，请核对后重新提交");
    HttpError::Validation(Box::new(ValidationException::new(messages)))
}

impl HasMany {
    fn query(&self, db: &Connection, parent: i64) -> Builder<'static> {
        let query = db.table(self.table).r#where(self.foreign_key, "=", parent);
        match self.morph {
            Some((col, tag)) => query.where_exact_text(col, tag),
            None => query,
        }
    }

    fn schema<R: Resource>(&self, write: bool, create: bool) -> Value {
        let mut items = super::super::openapi::field_schema::<R>(
            self.fields.iter().collect(),
            write,
            false,
            false,
        );
        if !create {
            items["properties"]["id"] = json!({"type":"integer","minimum":1});
            if !write {
                items["required"] = json!(
                    self.fields
                        .iter()
                        .map(|f| f.name)
                        .chain(["id"])
                        .collect::<Vec<_>>()
                );
            }
        }
        json!({"type":"array","maxItems":self.max,"items":items})
    }

    async fn validate(&self, rows: &Value, patch: bool) -> Result<(), HttpError> {
        let mut ids = BTreeSet::new();
        let mut errors = MessageBag::default();
        let rows = rows
            .as_array()
            .filter(|a| a.len() <= self.max)
            .ok_or_else(|| error(self.name))?;
        for (i, row) in rows.iter().enumerate() {
            let prefix = format!("{}.{i}", self.name);
            let fields = row.as_object().ok_or_else(|| error(&prefix))?;
            if let Some(id) = row.get("id")
                && (!patch || !id.as_i64().is_some_and(|v| v > 0 && ids.insert(v)))
            {
                return Err(error(&format!("{prefix}.id")));
            }
            if fields
                .keys()
                .any(|k| k != "id" && !self.fields.iter().any(|f| f.name == k))
            {
                return Err(error(&prefix));
            }
            let mut rules = RuleSet::parse(
                self.fields
                    .iter()
                    .filter_map(|f| f.write_rules.map(|s| (f.name, s))),
            )?;
            for f in self.fields {
                rules = f.with_constraints(rules, None)?;
            }
            match Validator::make(Data::new(row.clone())?, rules)?
                .validate()
                .await
            {
                Ok(_) => {}
                Err(openrust::validation::ValidationError::Invalid(e)) => {
                    for (key, values) in e.errors().messages() {
                        for msg in values {
                            errors.add(format!("{prefix}.{key}"), msg);
                        }
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(HttpError::Validation(Box::new(ValidationException::new(
                errors,
            ))))
        }
    }

    fn values(&self, row: &Value, index: usize) -> Result<Values, HttpError> {
        let mut out = Values::new().set(self.position, index as i64);
        for field in self.fields {
            let key = field.name;
            let invalid = || error(&format!("{}.{index}.{key}", self.name));
            out = match (&row[key], field.kind) {
                (Value::Array(_), _) if field.collection_limit().is_some() => {
                    out.set(key, row[key].to_string())
                }
                (Value::Null, _) if field.allows_null() => out.set(key, DbValue::Null),
                (
                    Value::String(v),
                    FieldType::Text
                    | FieldType::Email
                    | FieldType::Url
                    | FieldType::Date
                    | FieldType::Time
                    | FieldType::UtcDateTime
                    | FieldType::Textarea,
                ) => out.set(key, v.clone()),
                (Value::Number(v), FieldType::Integer) => {
                    out.set(key, v.as_i64().ok_or_else(invalid)?)
                }
                (Value::Bool(v), FieldType::Boolean) => out.set(key, *v),
                _ => return Err(invalid()),
            };
        }
        Ok(out)
    }

    async fn bounded(&self, query: Builder<'static>) -> Result<Vec<super::Row>, HttpError> {
        let rows = query.limit(self.max as u64 + 1).get_rows().await?;
        if rows.len() > self.max {
            return Err(openrust::abort_with(409, "子项超出编辑上限，无法安全处理").into());
        }
        Ok(rows)
    }

    async fn sync(&self, db: &Connection, parent: i64, rows: &[Value]) -> Result<(), HttpError> {
        // 编辑器拒绝加载的超额子项也不能通过直接提交数组覆盖。
        let locked = self
            .query(db, parent)
            .select(["id", self.position])
            .lock_for_update();
        let mut old = BTreeMap::new();
        let mut occupied = BTreeSet::new();
        for row in self.bounded(locked).await? {
            let position = row.try_get::<i64>(self.position)?;
            old.insert(row.try_get::<i64>("id")?, position);
            occupied.insert(position);
        }
        let width = rows.len() as i64;
        let mut moving = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            if let Some(id) = row["id"].as_i64() {
                let position = old
                    .remove(&id)
                    .ok_or_else(|| error(&format!("{}.{index}.id", self.name)))?;
                if position != index as i64 && (0..width).contains(&position) {
                    moving.push(id.into());
                }
            }
        }
        if !old.is_empty() {
            self.query(db, parent)
                .where_in("id", old.into_keys().map(Into::into).collect())
                .delete()
                .await?;
        }
        if !moving.is_empty() {
            // 换位前在同一事务内一次让出目标位置。临时区间避开已有稀疏值，
            // 即使父键和位置有立即检查的唯一约束，也不需要删除再重建子项。
            let mut offset = width;
            while occupied.range(offset..offset + width).next().is_some() {
                offset += width;
            }
            self.query(db, parent)
                .where_in("id", moving)
                .increment(self.position, offset)
                .await?;
        }
        for (index, row) in rows.iter().enumerate() {
            let mut values = self.values(row, index)?;
            if let Some(id) = row["id"].as_i64() {
                self.query(db, parent)
                    .r#where("id", "=", id)
                    .update(values)
                    .await?;
            } else {
                values = values.set(self.foreign_key, parent);
                if let Some((col, tag)) = self.morph {
                    values = values.set(col, tag);
                }
                db.table(self.table).insert(values).await?;
            }
        }
        Ok(())
    }
}

pub(super) async fn extract<R: Resource>(
    data: &mut Value,
    patch: bool,
) -> Result<Value, HttpError> {
    let mut children = json!({});
    if let Some(obj) = data.as_object_mut() {
        for r in R::HAS_MANY {
            if let Some(rows) = obj.remove(r.name) {
                r.validate(&rows, patch).await?;
                children[r.name] = rows;
            }
        }
    }
    Ok(children)
}

pub(super) async fn save<R: Resource>(
    db: &Connection,
    parent: i64,
    data: Option<&Value>,
) -> Result<(), HttpError> {
    for r in R::HAS_MANY {
        if let Some(data) = data {
            if let Some(items) = data[r.name].as_array() {
                r.sync(db, parent, items).await?;
            }
        } else {
            r.query(db, parent).delete().await?;
        }
    }
    Ok(())
}

pub(super) async fn load<R: Resource>(
    db: &Connection,
    access: &FieldAccess,
    data: &mut Value,
) -> Result<(), HttpError> {
    for r in R::HAS_MANY {
        if access.hidden.contains(r.name) {
            continue;
        }
        let parent = data["id"].as_i64().ok_or_else(super::bad_record)?;
        let mut items = Vec::new();
        let mut fields = vec!["id"];
        fields.extend(r.fields.iter().map(|f| f.name));
        let query = r
            .query(db, parent)
            .select(fields)
            .order_by(r.position)
            .order_by("id");
        for row in r.bounded(query).await? {
            let mut item = json!({"id":row.try_get::<i64>("id")?});
            for f in r.fields {
                item[f.name] = match f.kind {
                    FieldType::Boolean => json!(row.try_get::<Option<bool>>(f.name)?),
                    FieldType::Integer => json!(row.try_get::<Option<i64>>(f.name)?),
                    _ => f.decode_column(json!(row.try_get::<Option<String>>(f.name)?))?,
                };
            }
            items.push(item);
        }
        data[r.name] = Value::Array(items);
    }
    Ok(())
}

pub(crate) fn describe<R: Resource>(schema: &mut Value, write: bool, create: bool) {
    for r in R::HAS_MANY {
        schema["properties"][r.name] = r.schema::<R>(write, create);
    }
}

pub(super) fn metadata<R: Resource>(access: &FieldAccess) -> Result<Vec<Value>, HttpError> {
    let mut sections = Vec::new();
    for r in R::HAS_MANY {
        if access.hidden.contains(r.name) {
            continue;
        }
        let text = |suffix: &str, base: &str| match R::TRANSLATIONS {
            Some(prefix) => translated(&format!("{prefix}.{}.{}", r.name, suffix), base),
            None => Ok(base.to_owned()),
        };
        let mut fields = json!(r.fields);
        for (i, f) in r.fields.iter().enumerate() {
            fields[i]["label"] = json!(text(&format!("fields.{}", f.name), f.label)?);
            fields[i]["required"] = json!(
                f.write_rules
                    .is_some_and(|rules| rules.split('|').any(|v| v == "required"))
            );
            fields[i]["required_if"] = json!(f.conditions());
            if let Some(options) = f.options {
                for (j, (value, default)) in options.iter().enumerate() {
                    fields[i]["options"][j][1] =
                        json!(text(&format!("options.{}.{value}", f.name), default)?);
                }
            }
        }
        sections.push(json!({"name":r.name,"label":text("label",r.label)?,"fields":fields,"max":r.max,"writable":!access.readonly.contains(r.name)}));
    }
    Ok(sections)
}
