use std::{collections::HashSet, sync::Arc};

use crate::database::{
    ConnectionResolverInterface, DatabaseError, Value as Binding,
    query::{Builder, Column, Conditions, Expression},
};

use super::{
    Data, ValidationError, ValidationResult, Value,
    rules::{DatabaseRule, Exclusion, RequestExclusion, Unique, prepare_id},
};

/// Queries the application's write connections for database validation rules.
#[derive(Clone)]
pub struct DatabasePresenceVerifier {
    resolver: Arc<dyn ConnectionResolverInterface>,
}

impl DatabasePresenceVerifier {
    pub fn new(resolver: Arc<dyn ConnectionResolverInterface>) -> Self {
        Self { resolver }
    }

    pub(super) async fn exists(
        &self,
        rule: &DatabaseRule,
        column: &str,
        value: &Value,
        request_filters: Vec<Conditions>,
    ) -> ValidationResult<bool> {
        let elements = match value {
            Value::Array(values) => Some(values.iter().collect::<Vec<_>>()),
            Value::Object(values) => Some(values.values().collect()),
            _ => None,
        };
        if let Some(elements) = elements {
            let Some(bindings) = elements
                .iter()
                .map(|value| binding(value))
                .collect::<Option<Vec<_>>>()
            else {
                return Ok(false);
            };
            let expected = elements
                .into_iter()
                .map(distinct_input)
                .collect::<HashSet<_>>()
                .len() as u64;
            if expected == 0 {
                return Ok(true);
            }
            let query = self.table(rule)?.where_in(column, bindings).distinct();
            return rule
                .apply(query, request_filters)
                .count_column(column)
                .await
                .map(|count| count >= expected)
                .map_err(execution);
        }
        let Some(binding) = binding(value) else {
            return Ok(false);
        };
        let table = self.table(rule)?;
        if rule.is_typed() && !can_bind(&table, &binding)? {
            return Ok(false);
        }
        let query = equal(table, column, binding);
        rule.apply(query, request_filters)
            .count_column("*")
            .await
            .map(|count| count > 0)
            .map_err(execution)
    }

    pub(super) async fn unique(
        &self,
        rule: &Unique,
        column: &str,
        value: &Value,
        data: &Data,
        request_exclusion: Option<RequestExclusion>,
        request_filters: Vec<Conditions>,
    ) -> ValidationResult<bool> {
        let Some(value) = binding(value) else {
            return Ok(false);
        };
        let table = self.table(&rule.target)?;
        if rule.target.is_typed() && !can_bind(&table, &value)? {
            return Ok(true);
        }
        let query = equal(table, column, value);
        let query = Self::exclude(query, rule, data, request_exclusion)?;
        rule.target
            .apply(query, request_filters)
            .count_column("*")
            .await
            .map(|count| count == 0)
            .map_err(execution)
    }

    fn exclude(
        query: Builder<'static>,
        rule: &Unique,
        data: &Data,
        request_exclusion: Option<RequestExclusion>,
    ) -> ValidationResult<Builder<'static>> {
        let explicit_column = rule.exclusion_column.as_deref();
        if let Some(exclusion) = request_exclusion {
            return match exclusion {
                RequestExclusion::User(column, id) => {
                    exclude_user(query, explicit_column.unwrap_or(&column), id)
                }
                RequestExclusion::Model(column, id) => {
                    exclude_id(query, explicit_column.unwrap_or(column), id)
                }
            };
        }
        let excluded = match &rule.exclusion {
            Some(Exclusion::Value(column, id)) => Some((column, id.clone())),
            Some(Exclusion::Invalid(error)) => {
                return Err(ValidationError::Execution {
                    source: Box::new(error.clone()),
                });
            }
            Some(Exclusion::Input(column, path)) => data
                .attributes(path)?
                .into_iter()
                .next()
                .and_then(|(_, value)| value)
                .filter(|value| !matches!(value, Value::Null | Value::Object(_) | Value::Array(_)))
                .and_then(|value| prepare_id(&distinct_input(value)))
                .map(|id| (column, id)),
            Some(Exclusion::User | Exclusion::Route(..)) | None => None,
        };
        if let Some((column, id)) = excluded.filter(|(_, id)| !matches!(id, Binding::Null)) {
            let column = explicit_column.unwrap_or(column);
            return if rule.target.is_typed() {
                exclude_id(query, column, id)
            } else {
                Ok(query.r#where(column, "<>", id))
            };
        }
        Ok(query)
    }

    fn table(&self, rule: &DatabaseRule) -> ValidationResult<Builder<'static>> {
        Ok(self
            .resolver
            .connection(rule.connection.as_deref())
            .map_err(execution)?
            .table(&rule.table)
            .use_write_pdo())
    }
}

fn exclude_id(
    query: Builder<'static>,
    column: &str,
    id: Binding,
) -> ValidationResult<Builder<'static>> {
    if id == Binding::Null || !can_bind(&query, &id)? {
        return Ok(query);
    }
    Ok(query.where_not(|condition| condition.where_null_safe_equals(column, id)))
}

fn exclude_user(
    query: Builder<'static>,
    column: &str,
    id: String,
) -> ValidationResult<Builder<'static>> {
    let id = Binding::Text(id);
    if !can_bind(&query, &id)? {
        return Ok(query);
    }
    // 认证标识按文本比较，数字和字符串身份共享同一排除语义。
    let column = query
        .get_grammar()
        .and_then(|grammar| grammar.column(column))
        .map_err(execution)?;
    let ty = match query.get_connection().map_err(execution)?.get_driver_name() {
        "mysql" | "mariadb" => "char",
        "sqlsrv" => "nvarchar(max)",
        _ => "text",
    };
    let column = Column::Raw(Expression::new(format!("cast({column} as {ty})")));
    Ok(query.where_not(|condition| condition.where_null_safe_equals_operands(column, id, false)))
}

fn can_bind(query: &Builder<'_>, value: &Binding) -> ValidationResult<bool> {
    Ok(
        match (
            query.get_connection().map_err(execution)?.get_driver_name(),
            value,
        ) {
            ("pgsql" | "sqlite", Binding::Unsigned(value)) => i64::try_from(*value).is_ok(),
            ("pgsql", Binding::Text(value)) => !value.contains('\0'),
            _ => true,
        },
    )
}

fn equal(query: Builder<'static>, column: &str, value: Binding) -> Builder<'static> {
    if value == Binding::Null {
        query.where_null(column)
    } else {
        query.r#where(column, "=", value)
    }
}

fn execution(source: DatabaseError) -> ValidationError {
    ValidationError::Execution {
        source: Box::new(source),
    }
}

fn binding(value: &Value) -> Option<Binding> {
    Some(match value {
        Value::Null => Binding::Null,
        Value::Bool(value) => Binding::Bool(*value),
        Value::String(value) => Binding::Text(value.clone()),
        Value::Number(value) => value
            .as_i64()
            .map(Binding::Integer)
            .or_else(|| value.as_u64().map(Binding::Unsigned))
            .or_else(|| value.as_f64().map(Binding::Real))?,
        _ => return None,
    })
}

fn distinct_input(value: &Value) -> String {
    match value {
        Value::Null | Value::Bool(false) => String::new(),
        Value::Bool(true) => "1".into(),
        Value::String(value) => value.clone(),
        Value::Number(value) => value
            .as_f64()
            .filter(|_| value.is_f64())
            .map_or_else(|| value.to_string(), php_float),
        _ => unreachable!("non-scalar values are rejected before comparison"),
    }
}

fn php_float(value: f64) -> String {
    // PHP's default string precision is 14 significant digits.
    let scientific = format!("{value:.13e}");
    let (mantissa, exponent) = scientific.split_once('e').expect("scientific float");
    let exponent = exponent.parse::<i32>().expect("scientific exponent");
    let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
    if !(-4..14).contains(&exponent) {
        let decimal = if mantissa.contains('.') { "" } else { ".0" };
        return format!("{mantissa}{decimal}E{exponent:+}");
    }
    let precision = (13 - exponent) as usize;
    let fixed = format!("{value:.precision$}");
    if fixed.contains('.') {
        fixed.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        fixed
    }
}
