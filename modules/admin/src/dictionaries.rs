//! 每个字典的条目按显示顺序整体保存，使用修订号保护并发编辑和重排。
use crate::role_api::id;
use openrust::{
    database::query::Values,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::{App, Db},
};
use openrust_admin::{
    dictionary::{Binding, Entry, valid_code},
    panel::Registry,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

const TABLE: &str = "admin_dictionaries";
const MANAGE: &str = "admin.dictionaries.manage";
pub(super) fn routes(router: &mut Router) {
    let base = "/dashboard/dictionaries";
    let item = "/dashboard/dictionaries/{record}";
    router
        .get(base, index)
        .name("admin.api.dictionaries.index")
        .can(MANAGE, &[]);
    router
        .post(base, save)
        .name("admin.api.dictionaries.create")
        .can(MANAGE, &[]);
    router
        .put(item, save)
        .name("admin.api.dictionaries.update")
        .can(MANAGE, &[]);
    router
        .delete(item, remove)
        .name("admin.api.dictionaries.delete")
        .can(MANAGE, &[]);
}

fn index(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let bindings = App::make::<Registry>().await?.dictionaries();
        let mut items = Vec::new();
        for row in Db::table(TABLE)?
            .order_by_column("code", "asc")
            .get_rows()
            .await?
        {
            let entries: Vec<Entry> = serde_json::from_str(&row.try_get::<String>("entries")?)
                .map_err(|_| openrust::abort(500))?;
            items.push(json!({"id":row.try_get::<i64>("id")?,"code":row.try_get::<String>("code")?,
                "label":row.try_get::<String>("label")?,"en":row.try_get::<String>("en")?,"hant":row.try_get::<String>("hant")?,
                "description":row.try_get::<String>("description")?,"enabled":row.try_get::<i64>("enabled")?!=0,
                "revision":row.try_get::<i64>("revision")?,"entries":entries}));
        }
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"items":items,"bindings":bindings})),
        )
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Dictionary {
    code: String,
    label: String,
    hant: Option<String>,
    en: Option<String>,
    description: Option<String>,
    enabled: bool,
    #[serde(default)]
    revision: i64,
    #[serde(default)]
    entries: Vec<Entry>,
}

fn valid_label(label: &str, en: &Option<String>, hant: &Option<String>) -> bool {
    !label.trim().is_empty()
        && label.chars().count() <= 100
        && [en, hant]
            .into_iter()
            .flatten()
            .all(|v| v.chars().count() <= 100)
}

impl Dictionary {
    fn validate(&self, binding: Option<&Binding>) -> Result<(), HttpError> {
        if !valid_code(&self.code)
            || !valid_label(&self.label, &self.en, &self.hant)
            || self
                .description
                .as_deref()
                .unwrap_or_default()
                .chars()
                .count()
                > 500
            || self.entries.len() > 500
        {
            return Err(openrust::abort(422).into());
        }
        let mut values = BTreeSet::new();
        for item in &self.entries {
            if !valid_label(&item.label, &item.en, &item.hant)
                || item.value.trim().is_empty()
                || item.value.trim() != item.value
                || item.value.len() > 128
                || !values.insert(item.value.as_str())
                || item.color.as_ref().is_some_and(|v| {
                    v.len() != 7
                        || !v.starts_with('#')
                        || !v[1..].bytes().all(|c| c.is_ascii_hexdigit())
                })
            {
                return Err(openrust::abort(422).into());
            }
        }
        if let Some(options) = binding.and_then(|b| b.options)
            && (options.len() != values.len()
                || options.iter().any(|(key, _)| !values.contains(key)))
        {
            return Err(openrust::abort(422).into());
        }
        Ok(())
    }
}

fn save(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut input: Dictionary =
            serde_json::from_value(request.json_field(None).await?.unwrap_or_default())
                .map_err(|_| openrust::abort(422))?;
        let bindings = App::make::<Registry>().await?.dictionaries();
        let binding = bindings.get(input.code.as_str());
        let create = request.method() == "POST";
        if create
            && input.entries.is_empty()
            && let Some(options) = binding.and_then(|b| b.options)
        {
            input.entries = options
                .iter()
                .map(|(value, label)| Entry {
                    value: value.to_string(),
                    label: label.to_string(),
                    en: None,
                    hant: None,
                    color: None,
                    enabled: true,
                })
                .collect();
        }
        input.validate(binding)?;
        let mut tx = Db::begin_transaction().await?;
        let record = if create {
            if input.revision != 0 {
                return Err(openrust::abort(422).into());
            }
            None
        } else {
            let key = id(request, "record")?;
            let row = tx
                .table(TABLE)
                .r#where("id", "=", key)
                .lock_for_update()
                .first_row()
                .await?
                .ok_or(HttpError::NotFound)?;
            if row.try_get::<String>("code")? != input.code
                || row.try_get::<i64>("revision")? != input.revision
            {
                return Err(openrust::abort(409).into());
            }
            if binding.is_some() {
                let old: Vec<Entry> = serde_json::from_str(&row.try_get::<String>("entries")?)
                    .map_err(|_| openrust::abort(500))?;
                if old
                    .iter()
                    .any(|entry| !input.entries.iter().any(|v| v.value == entry.value))
                {
                    return Err(openrust::abort(409).into());
                }
            }
            Some(key)
        };
        let revision = input.revision + 1;
        let values = Values::new()
            .set("code", input.code)
            .set("label", input.label.trim().to_owned())
            .set("en", input.en.unwrap_or_default())
            .set("hant", input.hant.unwrap_or_default())
            .set("description", input.description.unwrap_or_default())
            .set("enabled", i64::from(input.enabled))
            .set("revision", revision)
            .set("entries", json!(input.entries).to_string());
        let (status, key) = if let Some(key) = record {
            if tx
                .table(TABLE)
                .r#where("id", "=", key)
                .r#where("revision", "=", input.revision)
                .update(values)
                .await?
                != 1
            {
                return Err(openrust::abort(409).into());
            }
            (StatusCode::OK, key)
        } else {
            let key = match tx.table(TABLE).insert_get_id(values, "id").await {
                Err(e) if e.is_unique_violation() => return Err(openrust::abort(409).into()),
                result => result?,
            };
            (StatusCode::CREATED, key)
        };
        tx.commit().await?;
        Response::json(
            status,
            ApiResult::success(json!({"id":key,"revision":revision})),
        )
    })
}

fn remove(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let key = id(request, "record")?;
        let revision = request
            .json_field(Some("revision"))
            .await?
            .as_ref()
            .and_then(Value::as_i64)
            .ok_or_else(|| openrust::abort(422))?;
        let mut tx = Db::begin_transaction().await?;
        let row = tx
            .table(TABLE)
            .r#where("id", "=", key)
            .lock_for_update()
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        if App::make::<Registry>()
            .await?
            .dictionaries()
            .contains_key(row.try_get::<String>("code")?.as_str())
            || row.try_get::<String>("entries")? != "[]"
        {
            return Err(openrust::abort(409).into());
        }
        if tx
            .table(TABLE)
            .r#where("id", "=", key)
            .r#where("revision", "=", revision)
            .delete()
            .await?
            != 1
        {
            return Err(openrust::abort(409).into());
        }
        tx.commit().await?;
        Ok(Response::no_content())
    })
}
