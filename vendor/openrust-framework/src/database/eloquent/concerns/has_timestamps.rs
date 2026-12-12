use crate::database::{Connection, DatabaseResult, Value};

use super::super::casts::date::format_for_storage;

pub(in crate::database::eloquent) fn timestamp(
    connection: &Connection,
    format: &str,
) -> DatabaseResult<Value> {
    let owner = Connection::model_container(Some(connection));
    let now = crate::support::utc_now_for(owner.as_deref());
    let now = if let Some(precision) = connection.time_precision {
        let fraction = now.as_nanosecond().rem_euclid(1_000_000_000) as u32;
        let truncated = crate::database::truncate_time_fraction(fraction, precision);
        jiff::Timestamp::from_nanosecond(now.as_nanosecond() - i128::from(fraction - truncated))
            .expect("截断后仍在同一秒内")
    } else {
        now
    };
    format_for_storage(now.to_zoned(connection.model_timezone.clone()), format)
}
