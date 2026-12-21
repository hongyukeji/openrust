use openrust::{
    contracts::validation::Validator as _,
    database::Row,
    http::HttpError,
    support::{
        MessageBag,
        facades::{Lang, Validator},
    },
    time::Timestamp,
    validation::{Data, Rule, RuleSet, ValidationError, ValidationException},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

// 标识沿用模型保存时的白名单。只构造已知类型的规则，不执行模型作者输入的规则字符串。
pub(crate) async fn validate(
    definitions: Vec<Row>,
    rows: Vec<Row>,
) -> Result<(Vec<Value>, Vec<Value>), HttpError> {
    let fields = describe(definitions)?;
    let values = rows
        .iter()
        .map(|row| {
            Ok((
                row.try_get::<String>("handle")?,
                row.try_get::<String>("field_value")?,
            ))
        })
        .collect::<openrust::database::DatabaseResult<Vec<_>>>()?;
    check(fields, values, true).await
}

// 字段快照同时用于内容审核与公开表单。保存后更改模型不能悄悄改变已发布的验证规则。
pub(super) fn describe(definitions: Vec<Row>) -> Result<Vec<Value>, HttpError> {
    let mut fields = Vec::new();
    for row in definitions {
        let key = row.try_get::<String>("handle")?;
        let kind = row.try_get::<String>("kind")?;
        let label = row.try_get::<String>("label")?;
        let required = row.try_get::<Option<bool>>("is_required")?.unwrap_or(false);
        let limit = row.try_get::<Option<i64>>("max_length")?;
        let source = row
            .try_get::<Option<String>>("required_with")?
            .filter(|s| !s.is_empty());
        let mut definition = json!({"handle":key,"label":label,"kind":kind,"is_required":required,"max_length":limit,"required_with":source});
        if kind == "custom" {
            definition["extension"] = json!(row.try_get::<String>("extension")?);
        }
        fields.push(definition);
    }
    Ok(fields)
}

pub(super) async fn check(
    mut fields: Vec<Value>,
    values: Vec<(String, String)>,
    project: bool,
) -> Result<(Vec<Value>, Vec<Value>), HttpError> {
    let mut rules = RuleSet::new();
    let mut kinds = BTreeMap::new();
    let registry = openrust::support::facades::App::make::<crate::extensions::Registry>().await?;
    for (position, field) in fields.iter().enumerate() {
        let key = field["handle"]
            .as_str()
            .ok_or_else(|| openrust::abort(409))?
            .to_owned();
        let kind = field["kind"]
            .as_str()
            .ok_or_else(|| openrust::abort(409))?
            .to_owned();
        let required = field["is_required"] == true;
        let limit = field["max_length"].as_i64();
        let source = field["required_with"].as_str();
        let mut checks = Vec::new();
        if required {
            checks.push(Rule::required());
        }
        if let Some(other) = source {
            checks.push(Rule::required_with([other]).into());
        }
        if let Some(n) = limit {
            checks.push(Rule::max_length(
                usize::try_from(n).map_err(|_| openrust::abort(500))?,
            ));
        }
        if !checks.is_empty() {
            rules = rules.field(&key, checks)?;
        }
        let custom = if kind == "custom" {
            let name = field["extension"]
                .as_str()
                .ok_or_else(|| openrust::abort(409))?;
            Some(
                registry
                    .field(name)
                    .ok_or_else(|| super::invalid("entries", "attributes", "extension"))?,
            )
        } else {
            None
        };
        kinds.insert(key, (kind, custom, position));
    }

    let mut positions = BTreeMap::new();
    let mut data = serde_json::Map::new();
    let mut attributes = Vec::new();
    for (index, (handle, value)) in values.into_iter().enumerate() {
        let error = |field: &str, reason: &str| {
            super::invalid("entries", &format!("attributes.{index}.{field}"), reason)
        };
        let (kind, custom, position) = kinds
            .get(&handle)
            .ok_or_else(|| error("handle", "unknown"))?;
        if positions.insert(handle.clone(), index).is_some() {
            return Err(error("handle", "duplicate"));
        }
        match kind.as_str() {
            "text" => {}
            "custom" => {
                if !custom
                    .as_ref()
                    .is_some_and(|extension| extension.validate(&value))
                {
                    return Err(error("field_value", "extension"));
                }
            }
            "integer" if value.parse::<i64>().is_ok() => {}
            "datetime"
                if value.len() == 20
                    && value
                        .parse::<Timestamp>()
                        .is_ok_and(|t| t.to_string() == value) => {}
            "integer" | "datetime" => return Err(error("field_value", kind)),
            _ => return Err(error("handle", "unknown")),
        }
        let item = json!({"handle":handle,"field_value":value});
        // 审核的是提交时生成的公开值。更换实现不会动态改写已批准内容。
        if project
            && let Some(text) = custom
                .as_ref()
                .and_then(|extension| extension.public_value(&value))
        {
            if text.chars().count() > 4000 || text.contains('\0') {
                return Err(error("field_value", "extension"));
            }
            fields[*position]["public_value"] = json!(text);
        }
        attributes.push(item);
        data.insert(handle, Value::String(value));
    }
    let mut validator = Validator::make(Data::new(Value::Object(data))?, rules)?;
    match validator.validate().await {
        Ok(_) => Ok((fields, attributes)),
        Err(ValidationError::Invalid(e)) => {
            // 已填写的值定位到输入行。缺少整行时在子表提示要补充的字段标识。
            let mut bag = MessageBag::default();
            for key in e.errors().messages().keys() {
                let args = BTreeMap::from([("field".to_owned(), key.clone())]);
                if let Some(index) = positions.get(key) {
                    bag.add(
                        format!("attributes.{index}.field_value"),
                        Lang::get("cms::admin.entries.errors.length", &args, None)?,
                    );
                } else {
                    bag.add(
                        "attributes",
                        Lang::get("cms::admin.entries.errors.missing", &args, None)?,
                    );
                }
            }
            Err(HttpError::Validation(Box::new(ValidationException::new(
                bag,
            ))))
        }
        Err(error) => Err(error.into()),
    }
}
