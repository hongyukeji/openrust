use crate::database::{Connection, DatabaseResult, Value};

use super::super::casts::date::format_for_connection;

pub(in crate::database::eloquent) fn timestamp(
    connection: &Connection,
    format: &str,
) -> DatabaseResult<Value> {
    let owner = Connection::model_container(Some(connection));
    let now = crate::support::utc_now_for(owner.as_deref());
    format_for_connection(
        now.to_zoned(connection.model_timezone.clone()),
        format,
        connection.time_precision,
    )
}
