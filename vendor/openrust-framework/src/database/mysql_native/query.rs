use futures_util::stream::BoxStream;
use mysql_async::{
    Params, Row as NativeRow, Value as Parameter,
    consts::{ColumnFlags, ColumnType},
    prelude::Queryable as _,
};

use super::{DatabaseError, DatabaseResult, Lease, Row, Value};
use crate::database::connection::StatementResult;

impl Lease {
    pub(in crate::database) async fn fetch_all<'a>(
        &mut self,
        sql: &str,
        bindings: impl Iterator<Item = &'a Value>,
    ) -> DatabaseResult<Vec<Row>> {
        Ok(self
            .result_sets(sql, bindings)
            .await?
            .into_iter()
            .flat_map(|(_, rows)| rows)
            .collect())
    }

    pub(in crate::database) async fn fetch_optional<'a>(
        &mut self,
        sql: &str,
        bindings: impl Iterator<Item = &'a Value>,
    ) -> DatabaseResult<Option<Row>> {
        let arguments = parameters(bindings)?;
        let connection = self.start()?;
        let result = async {
            let mut rows = connection.exec_iter(sql, arguments).await?;
            let row = rows.next().await?;
            rows.drop_result().await?;
            Ok(row)
        }
        .await;
        Ok(self.finish("select", result)?.map(Row::from_driver))
    }

    pub(in crate::database) async fn execute<'a>(
        &mut self,
        sql: &str,
        bindings: impl Iterator<Item = &'a Value>,
    ) -> DatabaseResult<StatementResult> {
        let arguments = parameters(bindings)?;
        let connection = self.start()?;
        let result = async {
            let result = connection.exec_iter(sql, arguments).await?;
            let affected = result.affected_rows();
            let insert_id = result.last_insert_id().map_or(Value::Null, Value::Unsigned);
            result.drop_result().await?;
            Ok(StatementResult {
                affected,
                insert_id,
            })
        }
        .await;
        self.finish("execute", result)
    }

    pub(in crate::database) async fn column_names(
        &mut self,
        sql: &str,
    ) -> DatabaseResult<Vec<String>> {
        let result = self.start()?.prep(sql).await;
        self.finish("prepare", result).map(|statement| {
            statement
                .columns()
                .iter()
                .map(|column| column.name_str().into_owned())
                .collect()
        })
    }

    pub(in crate::database) async fn result_sets<'a>(
        &mut self,
        sql: &str,
        bindings: impl Iterator<Item = &'a Value>,
    ) -> DatabaseResult<Vec<(StatementResult, Vec<Row>)>> {
        let arguments = parameters(bindings)?;
        let connection = self.start()?;
        let result = async {
            let mut result = connection.exec_iter(sql, arguments).await?;
            let mut sets = Vec::new();
            loop {
                let affected = result.affected_rows();
                let insert_id = result.last_insert_id().map_or(Value::Null, Value::Unsigned);
                sets.push((
                    StatementResult {
                        affected,
                        insert_id,
                    },
                    result.collect::<NativeRow>().await?,
                ));
                if result.is_empty() && result.columns().is_none() {
                    break;
                }
            }
            Ok(sets)
        }
        .await;
        Ok(self
            .finish("select", result)?
            .into_iter()
            .map(|(result, rows)| (result, rows.into_iter().map(Row::from_driver).collect()))
            .collect())
    }

    pub(in crate::database) fn cursor<'a>(
        &'a mut self,
        sql: &'a str,
        bindings: impl Iterator<Item = &'a Value> + Send + 'a,
        resumable: bool,
    ) -> BoxStream<'a, DatabaseResult<Row>> {
        Box::pin(async_stream::try_stream! {
            let arguments = parameters(bindings)?;
            let (connection, dirty) = self.start_with_state()?;
            let result = {
                match connection.exec_iter(sql, arguments).await {
                    Ok(mut rows) => 'rows: loop {
                        match rows.next().await {
                            Ok(Some(row)) => {
                                if resumable {
                                    // 已完整读取行包。下一条驱动命令会清理未读取的结果。
                                    *dirty = false;
                                }
                                yield Row::from_driver(row);
                                *dirty = true;
                            }
                            Ok(None) if rows.is_empty() => break 'rows Ok(()),
                            Ok(None) => {}
                            Err(error) => break 'rows Err(error),
                        }
                    },
                    Err(error) => Err(error),
                }
            };
            self.finish("cursor", result)?;
        })
    }
}

fn parameters<'a>(bindings: impl Iterator<Item = &'a Value>) -> DatabaseResult<Params> {
    let mut values = Vec::new();
    for value in bindings {
        values.push(match value {
            Value::Null => Parameter::NULL,
            Value::Bool(value) => Parameter::Int(i64::from(*value)),
            Value::Integer(value) => Parameter::Int(*value),
            Value::Unsigned(value) => Parameter::UInt(*value),
            Value::Real(value) => Parameter::Double(*value),
            Value::Text(value) => Parameter::Bytes(value.as_bytes().to_vec()),
            Value::Bytes(value) => Parameter::Bytes(value.clone()),
            Value::Json(value) => Parameter::Bytes(value.to_string().into_bytes()),
            Value::RawJson(value) => Parameter::Bytes(value.0.get().as_bytes().to_vec()),
            Value::InvalidJson(_) => {
                return Err(DatabaseError::InvalidQuery("JSON 参数序列化失败"));
            }
        });
    }
    Ok(if values.is_empty() {
        Params::Empty
    } else {
        Params::Positional(values)
    })
}

pub(in crate::database) fn cursor_kind(
    column: &mysql_async::Column,
) -> Option<crate::database::CursorValueKind> {
    let name = match column.column_type() {
        ColumnType::MYSQL_TYPE_DATE | ColumnType::MYSQL_TYPE_NEWDATE => "DATE",
        ColumnType::MYSQL_TYPE_TIME | ColumnType::MYSQL_TYPE_TIME2 => "TIME",
        ColumnType::MYSQL_TYPE_DATETIME | ColumnType::MYSQL_TYPE_DATETIME2 => "DATETIME",
        ColumnType::MYSQL_TYPE_TIMESTAMP | ColumnType::MYSQL_TYPE_TIMESTAMP2 => "TIMESTAMP",
        ColumnType::MYSQL_TYPE_DECIMAL | ColumnType::MYSQL_TYPE_NEWDECIMAL => "DECIMAL",
        _ => return None,
    };
    crate::database::CursorValueKind::mysql(name)
}

pub(in crate::database) fn decode(
    row: &NativeRow,
    index: usize,
    raw_json: bool,
) -> DatabaseResult<Value> {
    let missing = || DatabaseError::InvalidQuery("查询结果缺少指定列");
    let column = row.columns_ref().get(index).ok_or_else(missing)?;
    let value = row.as_ref(index).ok_or_else(missing)?.clone();
    decode_value(
        value,
        column.column_type(),
        column.flags(),
        column.column_length(),
        column.character_set(),
        raw_json,
    )
}

fn decode_value(
    value: Parameter,
    kind: ColumnType,
    flags: ColumnFlags,
    length: u32,
    charset: u16,
    raw_json: bool,
) -> DatabaseResult<Value> {
    let invalid = || DatabaseError::InvalidQuery("无法解码 MySQL 查询结果");
    Ok(match value {
        Parameter::NULL => Value::Null,
        Parameter::Int(value) if kind == ColumnType::MYSQL_TYPE_TINY && length == 1 => {
            Value::Bool(value != 0)
        }
        // mysql_common 对可放入 i64 的无符号整数也返回 Int，以服务端列元数据还原符号。
        Parameter::Int(value) if flags.contains(ColumnFlags::UNSIGNED_FLAG) => {
            Value::Unsigned(u64::try_from(value).map_err(|_| invalid())?)
        }
        Parameter::Int(value) => Value::Integer(value),
        Parameter::UInt(value) => Value::Unsigned(value),
        Parameter::Float(value) => Value::Real(f64::from(value)),
        Parameter::Double(value) => Value::Real(value),
        Parameter::Bytes(bytes) => match kind {
            ColumnType::MYSQL_TYPE_JSON if raw_json => Value::RawJson(crate::database::RawJson(
                serde_json::value::RawValue::from_string(
                    String::from_utf8(bytes).map_err(|_| invalid())?,
                )
                .map_err(|_| invalid())?,
            )),
            ColumnType::MYSQL_TYPE_JSON => {
                Value::Json(serde_json::from_slice(&bytes).map_err(|_| invalid())?)
            }
            ColumnType::MYSQL_TYPE_DECIMAL | ColumnType::MYSQL_TYPE_NEWDECIMAL => {
                Value::Text(String::from_utf8(bytes).map_err(|_| invalid())?)
            }
            ColumnType::MYSQL_TYPE_BIT if bytes.len() <= 8 => Value::Unsigned(
                bytes
                    .into_iter()
                    .fold(0, |value, byte| (value << 8) | u64::from(byte)),
            ),
            ColumnType::MYSQL_TYPE_GEOMETRY => Value::Bytes(bytes),
            _ if charset == 63 && flags.contains(ColumnFlags::BINARY_FLAG) => Value::Bytes(bytes),
            _ => Value::Text(String::from_utf8(bytes).map_err(|_| invalid())?),
        },
        // MySQL 二进制协议用零长度日期表示全零日期，沿用 SQLx 的空值语义。
        Parameter::Date(0, 0, 0, 0, 0, 0, 0) => Value::Null,
        Parameter::Date(year, month, day, hour, minute, second, micros) => {
            let date = time::Date::from_calendar_date(
                i32::from(year),
                time::Month::try_from(month).map_err(|_| invalid())?,
                day,
            )
            .map_err(|_| invalid())?;
            if matches!(
                kind,
                ColumnType::MYSQL_TYPE_DATE | ColumnType::MYSQL_TYPE_NEWDATE
            ) {
                Value::Text(date.to_string())
            } else {
                let time = time::Time::from_hms_micro(hour, minute, second, micros)
                    .map_err(|_| invalid())?;
                Value::Text(crate::database::value::timestamp_text(date.with_time(time)))
            }
        }
        Parameter::Time(negative, days, hours, minutes, seconds, micros) => {
            let sign = if negative { "-" } else { "" };
            let hours = u64::from(days) * 24 + u64::from(hours);
            // TIME 也可以表示时长，不能按 24 小时取余。
            let mut text = format!("{sign}{hours}:{minutes:02}:{seconds:02}");
            if micros != 0 {
                use std::fmt::Write as _;
                write!(text, ".{micros:06}").expect("写入字符串");
                while text.ends_with('0') {
                    text.pop();
                }
            }
            Value::Text(text)
        }
    })
}
