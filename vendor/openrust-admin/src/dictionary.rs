//! 按请求读取动态选项。停用值保留显示信息，写入额外受业务固定枚举限制。
use crate::Resource;
use openrust::{
    http::HttpError,
    support::facades::{App, Db},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Default, Serialize)]
pub struct Binding {
    pub references: Vec<String>,
    pub options: Option<&'static [(&'static str, &'static str)]>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub value: String,
    pub label: String,
    pub en: Option<String>,
    pub hant: Option<String>,
    pub color: Option<String>,
    pub enabled: bool,
}

pub fn valid_code(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
}

async fn load(code: &str) -> Result<Option<(bool, Vec<Entry>)>, HttpError> {
    let Some(row) = Db::table("admin_dictionaries")?
        .r#where("code", "=", code)
        .first_row()
        .await?
    else {
        return Ok(None);
    };
    let entries = serde_json::from_str(&row.try_get::<String>("entries")?)
        .map_err(|_| openrust::abort(500))?;
    Ok(Some((row.try_get::<i64>("enabled")? != 0, entries)))
}

pub(crate) async fn accepts(code: &str, key: &str, fixed: bool) -> Result<bool, HttpError> {
    Ok(match load(code).await? {
        None => fixed,
        Some((enabled, entries)) => {
            enabled && entries.iter().any(|item| item.enabled && item.value == key)
        }
    })
}

pub(crate) async fn project<R: Resource>(
    fields: &mut Value,
    form: &mut Value,
) -> Result<(), HttpError> {
    for &(name, code) in R::DICTIONARIES {
        let Some(index) = R::FIELDS.iter().position(|f| f.name == name) else {
            continue;
        };
        let field = &R::FIELDS[index];
        let output = &mut fields[index];
        output["dictionary"] = json!(code);
        let (enabled, entries) = match load(code).await? {
            Some(data) => data,
            None if field.options.is_some() => continue,
            None => (false, Vec::new()),
        };
        let locale = App::current_locale()?;
        let mut options = Vec::new();
        let mut choices = Vec::new();
        let mut labels = Vec::new();
        let mut disabled = Vec::new();
        let mut colors = json!({});
        for item in entries {
            if field
                .options
                .is_some_and(|opts| !opts.iter().any(|(key, _)| *key == item.value))
            {
                continue;
            }
            let label = match locale.as_str() {
                "zh-Hant" => item.hant,
                "zh-Hans" => None,
                _ => item.en,
            }
            .unwrap_or(item.label);
            options.push(json!([item.value, label]));
            if let Some(color) = item.color {
                colors[&item.value] = json!(color);
            }
            if enabled && item.enabled {
                choices.push(json!(item.value));
                labels.push(label);
            } else {
                disabled.push(item.value);
            }
        }
        output["options"] = json!(options);
        output["disabled_options"] = json!(disabled);
        output["colors"] = colors;
        if let Some(prop) = form["properties"].get_mut(name) {
            if field.allows_null() {
                choices.push(Value::Null);
            }
            prop["enum"] = json!(choices);
            prop["x-enum-labels"] = json!(labels);
        }
    }
    Ok(())
}
