use std::{collections::BTreeMap, fmt::Write as _};

use serde_json::{Map, Value as Json};

use crate::database::{
    Connection, DatabaseError, DatabaseResult, Value,
    query::{ValueOperand, Values, grammars::Grammar},
};

enum Assignment {
    Column(String, ValueOperand),
    Json(String),
}

pub(super) fn compile_assignments(
    connection: &Connection,
    qualifier: Option<&str>,
    values: Values,
    target: Option<&str>,
    ordered: bool,
) -> DatabaseResult<(Vec<String>, Vec<Value>)> {
    let grammar = &connection.grammar;
    let mut order = Vec::new();
    let mut assignments = Vec::new();
    let mut bindings = Vec::new();
    let mut json = BTreeMap::<String, Vec<(String, ValueOperand)>>::new();
    for (column, value) in values.0 {
        if let Some((field, path)) = column.split_once("->") {
            if grammar.is_sql_server() {
                return Err(DatabaseError::UnsupportedOperation(
                    "SQL Server JSON path update",
                ));
            }
            if field.is_empty() || path.split("->").any(str::is_empty) {
                return Err(DatabaseError::InvalidQuery("JSON update path"));
            }
            let field = if ordered || grammar.is_postgres() {
                unqualified(field)
            } else {
                field
            };
            let changes = json.entry(field.to_owned()).or_default();
            if ordered && changes.is_empty() {
                order.push(Assignment::Json(field.to_owned()));
            }
            changes.push((path.to_owned(), value));
        } else {
            order.push(Assignment::Column(column, value));
        }
    }
    if !ordered {
        order.extend(json.keys().cloned().map(Assignment::Json));
    }

    for assignment in order {
        match assignment {
            Assignment::Column(column, value) => {
                let column = if ordered {
                    unqualified(&column)
                } else {
                    &column
                };
                let column = write_column(grammar, column)?;
                let mut sql = format!("{column} = ");
                value.compile(connection, qualifier, &mut sql, &mut bindings)?;
                assignments.push(sql);
            }
            Assignment::Json(field) => {
                let column = write_column(grammar, &field)?;
                let changes = json.remove(&field).expect("已登记的 JSON 列");
                assignments.push(json_assignment(
                    connection,
                    qualifier,
                    &column,
                    target,
                    changes,
                    ordered,
                    &mut bindings,
                )?);
            }
        }
    }
    Ok((assignments, bindings))
}

fn json_assignment(
    connection: &Connection,
    qualifier: Option<&str>,
    column: &str,
    target: Option<&str>,
    changes: Vec<(String, ValueOperand)>,
    ordered: bool,
    bindings: &mut Vec<Value>,
) -> DatabaseResult<String> {
    let grammar = &connection.grammar;
    if grammar.is_postgres() {
        return postgres_assignment(
            connection, qualifier, column, target, changes, ordered, bindings,
        );
    }
    let reference = target.map(|table| format!("{table}.{column}"));
    let reference = reference.as_deref().unwrap_or(column);
    let array = changes[0].0.starts_with('[');
    if grammar.is_mysql() || ordered || array {
        let literal = if !grammar.is_mysql() {
            "json(?)"
        } else if grammar.is_mariadb() {
            "json_extract(?, '$')"
        } else {
            "cast(? as json)"
        };
        let empty = match (grammar.is_mysql(), array) {
            (true, true) => "json_array()",
            (true, false) => "json_object()",
            (false, true) => "'[]'",
            (false, false) => "'{}'",
        };
        let mut sql = format!("{column} = json_set(coalesce({reference}, {empty})");
        for (path, value) in changes {
            bindings.push(mysql_path(&path)?.into());
            sql.push_str(", ?, ");
            if matches!(value, ValueOperand::Value(_)) {
                sql.push_str(literal);
                bindings.push(json_value(value)?.to_string().into());
            } else {
                value.compile(connection, qualifier, &mut sql, bindings)?;
            }
        }
        sql.push(')');
        return Ok(sql);
    }

    let sql = format!("{column} = json_patch(ifnull({reference}, json('{{}}')), json(?))");
    let mut patch = Json::Object(Map::new());
    for (path, value) in changes {
        let segments: Vec<_> = path.split("->").flat_map(|key| key.split('.')).collect();
        set_patch(&mut patch, &segments, json_value(value)?)?;
    }
    bindings.push(patch.to_string().into());
    Ok(sql)
}

fn postgres_assignment(
    connection: &Connection,
    qualifier: Option<&str>,
    column: &str,
    target: Option<&str>,
    changes: Vec<(String, ValueOperand)>,
    ordered: bool,
    bindings: &mut Vec<Value>,
) -> DatabaseResult<String> {
    let mut sql = format!("{column} = {}coalesce(", "jsonb_set(".repeat(changes.len()));
    if let Some(target) = target {
        sql.push_str(target);
        sql.push('.');
    }
    sql.push_str(column);
    sql.push_str(if changes[0].0.starts_with('[') {
        "::jsonb, '[]'::jsonb)"
    } else {
        "::jsonb, '{}'::jsonb)"
    });
    for (path, value) in changes {
        let path = Grammar::postgres_json_path(&path)?;
        let placeholders = vec!["?"; path.len()].join(", ");
        write!(sql, ", array[{placeholders}]::text[], ")
            .expect("writing to a String is infallible");
        bindings.extend(path.into_iter().map(Value::from));
        if matches!(value, ValueOperand::Value(_)) {
            sql.push_str("?::jsonb)");
            bindings.push(Value::Json(json_value(value)?));
        } else {
            if ordered {
                sql.push_str("to_jsonb(");
            } else {
                sql.push('(');
            }
            value.compile(connection, qualifier, &mut sql, bindings)?;
            sql.push_str(if ordered { "))" } else { ")::jsonb)" });
        }
    }
    Ok(sql)
}

pub(super) fn write_column(grammar: &Grammar, column: &str) -> DatabaseResult<String> {
    let column = if grammar.is_mysql() {
        column
    } else {
        unqualified(column)
    };
    grammar.column(column)
}

fn unqualified(column: &str) -> &str {
    column.rsplit_once('.').map_or(column, |(_, field)| field)
}

fn json_value(value: ValueOperand) -> DatabaseResult<Json> {
    let ValueOperand::Value(value) = value else {
        return Err(DatabaseError::InvalidQuery("JSON update value"));
    };
    Ok(match value {
        Value::Null => Json::Null,
        Value::Bool(value) => Json::Bool(value),
        Value::Integer(value) => value.into(),
        Value::Unsigned(value) => value.into(),
        Value::Real(value) => serde_json::Number::from_f64(value)
            .map(Json::Number)
            .ok_or(DatabaseError::InvalidQuery("JSON update number"))?,
        Value::Text(value) => value.into(),
        Value::Json(value) => value,
        Value::RawJson(value) => serde_json::from_str(value.0.get())
            .map_err(|_| DatabaseError::InvalidQuery("JSON update value"))?,
        Value::Bytes(_) | Value::InvalidJson(_) => {
            return Err(DatabaseError::InvalidQuery("JSON update value"));
        }
    })
}

fn set_patch(mut target: &mut Json, path: &[&str], value: Json) -> DatabaseResult<()> {
    for key in path {
        if key.is_empty() {
            return Err(DatabaseError::InvalidQuery("JSON update path"));
        }
        if !target.is_object() {
            *target = Json::Object(Map::new());
        }
        target = target
            .as_object_mut()
            .expect("JSON object")
            .entry(*key)
            .or_insert(Json::Null);
    }
    *target = value;
    Ok(())
}

fn mysql_path(path: &str) -> DatabaseResult<String> {
    let mut result = "$".to_owned();
    for segment in path.split("->") {
        let (key, mut indexes) = segment
            .find('[')
            .map_or((segment, ""), |index| segment.split_at(index));
        if !key.is_empty() {
            result.push('.');
            result.push_str(&Json::from(key).to_string());
        }
        while let Some(indexes_start) = indexes.strip_prefix('[') {
            let (index, next) = indexes_start
                .split_once(']')
                .ok_or(DatabaseError::InvalidQuery("JSON array index"))?;
            if index.is_empty() || !index.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(DatabaseError::InvalidQuery("JSON array index"));
            }
            result.push('[');
            result.push_str(index);
            result.push(']');
            indexes = next;
        }
        if !indexes.is_empty() {
            return Err(DatabaseError::InvalidQuery("JSON array index"));
        }
    }
    Ok(result)
}
