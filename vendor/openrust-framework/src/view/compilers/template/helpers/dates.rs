use crate::{
    time::{
        Dates, Timestamp, ZonedDateTime,
        civil::{Date, DateTime},
        fmt::strtime,
        tz::TimeZone,
    },
    view::{ViewResult, ViewValue},
};

use super::render_error;

pub(super) fn format(
    value: &ViewValue,
    format: Option<&ViewValue>,
    timezone: Option<&ViewValue>,
) -> ViewResult<ViewValue> {
    let format = optional_text(format)?.unwrap_or("%B %-d, %Y");
    let zone = match optional_text(timezone)? {
        Some(name) => TimeZone::get(name).map_err(|_| render_error("日期时区无效。"))?,
        None => TimeZone::UTC,
    };
    let Some(date) = read(value, &zone)? else {
        return Ok(ViewValue::Null);
    };
    strtime::format(format, &date)
        .map(ViewValue::String)
        .map_err(|_| render_error("日期格式无效。"))
}

pub(super) fn relative(value: &ViewValue, compact: bool) -> ViewResult<ViewValue> {
    if value.is_null() {
        return Ok(ViewValue::Null);
    }
    if crate::support::facades::current_container().is_none() {
        return Err(render_error("相对日期需要应用作用域。"));
    }
    if let Some(date) = value.as_str().and_then(|text| {
        text.parse::<Date>()
            .ok()
            .filter(|date| date.to_string() == text)
    }) {
        return Ok(ViewValue::String(if compact {
            date.compact_for_humans()
        } else {
            date.for_humans()
        }));
    }
    let date = read(value, &TimeZone::UTC)?.ok_or_else(|| render_error("日期无效。"))?;
    Ok(ViewValue::String(if compact {
        date.compact_for_humans()
    } else {
        date.for_humans()
    }))
}

fn optional_text(value: Option<&ViewValue>) -> ViewResult<Option<&str>> {
    match value {
        None | Some(ViewValue::Null) => Ok(None),
        Some(value) => value
            .as_str()
            .map(Some)
            .ok_or_else(|| render_error("日期参数必须为字符串。")),
    }
}

fn read(value: &ViewValue, zone: &TimeZone) -> ViewResult<Option<ZonedDateTime>> {
    if value.is_null() {
        return Ok(None);
    }
    let error = || render_error("日期需要日期字符串、时间戳或 Unix 整数秒。");
    if let Some(seconds) = value.as_i64() {
        return Timestamp::from_second(seconds)
            .map(|timestamp| Some(timestamp.to_zoned(zone.clone())))
            .map_err(|_| error());
    }
    let text = value.as_str().ok_or_else(error)?;
    if let Ok(timestamp) = text.parse::<Timestamp>() {
        return Ok(Some(timestamp.to_zoned(zone.clone())));
    }
    if let Ok(zoned) = text.parse::<ZonedDateTime>() {
        return Ok(Some(zoned.with_time_zone(zone.clone())));
    }
    if let Ok(datetime) = text.parse::<DateTime>() {
        return datetime
            .to_zoned(zone.clone())
            .map(Some)
            .map_err(|_| error());
    }
    text.parse::<Date>()
        .ok()
        .and_then(|date| date.to_zoned(zone.clone()).ok())
        .map(Some)
        .ok_or_else(error)
}
