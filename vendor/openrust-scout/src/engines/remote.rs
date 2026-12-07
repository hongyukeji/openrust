use openrust::{
    database::Value,
    search::{Filter, Operator},
};
use serde_json::{Value as Json, json};

use crate::{Builder, Error, Result, Searchable};

pub(super) fn filters<M: Searchable>(builder: &Builder<M>) -> Result<Vec<Filter>> {
    let mut filters = Vec::new();
    for condition in &builder.wheres {
        field_name(&condition.field)?;
        let operator = match condition.operator.as_str() {
            "=" | "==" => Operator::Eq,
            "!=" | "<>" => Operator::Ne,
            "<" => Operator::Lt,
            "<=" => Operator::Le,
            ">" => Operator::Gt,
            ">=" => Operator::Ge,
            _ => {
                return Err(Error::NotSupported(format!(
                    "远程搜索不支持筛选运算符 {}",
                    condition.operator
                )));
            }
        };
        filters.push(Filter::new(
            &condition.field,
            operator,
            scalar(&condition.value)?,
        ));
    }
    for (operator, sets) in [
        (Operator::In, &builder.where_ins),
        (Operator::NotIn, &builder.where_not_ins),
    ] {
        for (field, values) in sets {
            field_name(field)?;
            let values = values.iter().map(scalar).collect::<Result<Vec<_>>>()?;
            filters.push(Filter::new(field, operator, Json::Array(values)));
        }
    }
    Ok(filters)
}

pub(super) fn field_name(field: &str) -> Result<()> {
    if field.split('.').all(|segment| {
        !segment.is_empty()
            && segment
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == b'_')
    }) {
        Ok(())
    } else {
        Err(Error::InvalidConfiguration(format!(
            "无效的远程搜索筛选或排序字段 `{field}`"
        )))
    }
}

fn scalar(value: &Value) -> Result<Json> {
    match value {
        Value::Null => Ok(Json::Null),
        Value::Bool(value) => Ok(json!(value)),
        Value::Integer(value) => Ok(json!(value)),
        Value::Unsigned(value) => Ok(json!(value)),
        Value::Real(value) if value.is_finite() => Ok(json!(value)),
        Value::Text(value) => Ok(json!(value)),
        _ => Err(Error::InvalidConfiguration(
            "远程搜索筛选值必须为标量".into(),
        )),
    }
}
