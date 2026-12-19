use super::{Builder, Field, FieldType, Resource, bad_record, invalid};
use openrust::http::HttpError;
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) fn valid<R: Resource>(grid: &[&Field], detail: &[&Field]) -> bool {
    R::VERSION_COLUMN.is_none_or(|column| {
        column != "id"
            && Some(column) != R::OWNER_COLUMN
            && !R::PROTECTED_FIELDS.contains(&column)
            && !R::FIELDS.iter().any(|field| field.name == "versions")
            && [grid, detail].iter().all(|fields| {
                fields.iter().any(|f| {
                    f.name == column && f.kind == FieldType::Integer && f.write_rules.is_none()
                })
            })
    })
}

/// 在业务字段校验前分离版本，拒绝缺失、额外或非正整数版本。
pub(super) fn take<R: Resource>(
    data: &mut Value,
    ids: impl IntoIterator<Item = i64>,
) -> Result<BTreeMap<i64, i64>, HttpError> {
    let mut expected = BTreeMap::new();
    if R::VERSION_COLUMN.is_some() {
        let error = || invalid("versions");
        let mut values = data
            .as_object_mut()
            .and_then(|v| v.remove("versions"))
            .ok_or_else(error)?;
        let versions = values.as_object_mut().ok_or_else(error)?;
        for id in ids {
            let n = versions
                .remove(&id.to_string())
                .and_then(|v| v.as_i64())
                .filter(|n| *n > 0 && *n < i64::MAX)
                .ok_or_else(error)?;
            expected.insert(id, n);
        }
        if !versions.is_empty() {
            return Err(error());
        }
    }
    Ok(expected)
}

pub(super) fn conflict() -> HttpError {
    openrust::abort_with(409, "记录已被修改，请核对最新内容后再提交").into()
}

/// 先确认当前身份仍能操作记录，再报告版本冲突。写入时仍以旧版本为条件。
pub(super) async fn lock<R: Resource>(
    query: &mut Builder<'_>,
    expected: Option<i64>,
    input: Option<&Value>,
    condition: Option<&super::ActionState>,
) -> Result<Option<(&'static str, i64)>, HttpError> {
    let column = R::VERSION_COLUMN.unwrap_or("id");
    let partial = input
        .map(super::conditions::PartialForm::missing::<R>)
        .unwrap_or_default();
    let mut columns = crate::relation::columns::<R>(&partial.columns);
    columns.insert(column);
    if let Some(state) = condition {
        columns.insert(state.field);
    }
    let row = query
        .clone_query()
        .select(columns)
        .lock_for_update()
        .first_row()
        .await?
        .ok_or_else(bad_record)?;
    let version = if R::VERSION_COLUMN.is_some() {
        let current = row.try_get::<i64>(column)?;
        if Some(current) != expected {
            return Err(conflict());
        }
        Some((column, current))
    } else {
        None
    };
    if let Some(state) = condition
        && !matches!(row.get(state.field), Some(super::DbValue::Text(value)) if state.values.contains(&value.as_str()))
    {
        return Err(bad_record());
    }
    if let Some(input) = input {
        partial.validate::<R>(&row, input).await?;
    }
    Ok(version)
}
