use jiff::{
    Timestamp, Unit, Zoned,
    civil::{Date, DateTime},
    tz::TimeZone,
};
use minijinja::{
    Error, Value,
    value::{Kwargs, ValueKind},
};

use super::template_error;

#[expect(clippy::needless_pass_by_value, reason = "MiniJinja 按值传递模板参数")]
pub(super) fn date(value: &Value, format: Option<&str>, options: Kwargs) -> Result<Value, Error> {
    let zone = options
        .get::<Option<&str>>("tz")?
        .map_or(Ok(TimeZone::UTC), |name| {
            crate::support::Date::timezone(name).map_err(|error| {
                template_error(format!("无效的时区 {name:?}。")).with_source(error)
            })
        })?;
    options.assert_all_used()?;
    let Some(date) = read(value, &zone)? else {
        return Ok(Value::from(()));
    };
    jiff::fmt::strtime::format(format.unwrap_or("%B %-d, %Y"), &date)
        .map(Value::from)
        .map_err(super::helper_error)
}

pub(super) fn relative(value: &Value, compact: bool) -> Result<Value, Error> {
    let Some(mut then) = read(value, &TimeZone::UTC)? else {
        return Ok(Value::from(()));
    };
    let owner = crate::support::facades::current_container();
    let mut now = crate::support::utc_now_for(owner.as_deref()).to_zoned(TimeZone::UTC);
    let date_only = value
        .as_str()
        .is_some_and(|text| text == then.date().to_string());
    if date_only {
        if then.date() == now.date() {
            return Ok(Value::from("today"));
        }
        then = then.start_of_day().map_err(super::helper_error)?;
        now = now.start_of_day().map_err(super::helper_error)?;
    }
    let future = then > now;
    let (earlier, later) = if future { (&now, &then) } else { (&then, &now) };
    let span = earlier
        .until((Unit::Year, later))
        .map_err(super::helper_error)?;
    let Some((count, unit, short)) = [
        (i64::from(span.get_years()), "year", "y"),
        (i64::from(span.get_months()), "month", "mo"),
        (i64::from(span.get_days()) / 7, "week", "w"),
        (i64::from(span.get_days()), "day", "d"),
        (i64::from(span.get_hours()), "hour", "h"),
        (span.get_minutes(), "minute", "m"),
        (span.get_seconds(), "second", "s"),
    ]
    .into_iter()
    .find(|(count, _, _)| *count > 0) else {
        return Ok(Value::from("just now"));
    };
    let distance = if compact {
        format!("{count}{short}")
    } else {
        let plural = if count == 1 { "" } else { "s" };
        format!("{count} {unit}{plural}")
    };
    Ok(Value::from(if future {
        format!("in {distance}")
    } else {
        format!("{distance} ago")
    }))
}

fn read(value: &Value, zone: &TimeZone) -> Result<Option<Zoned>, Error> {
    if value.is_none() || value.is_undefined() {
        return Ok(None);
    }
    let invalid = || template_error(format!("无法将 {value} 读取为日期或 Unix 时间戳。"));
    if value.kind() == ValueKind::Number {
        return i64::try_from(value.clone())
            .ok()
            .and_then(|seconds| Timestamp::from_second(seconds).ok())
            .map(|timestamp| Some(timestamp.to_zoned(zone.clone())))
            .ok_or_else(invalid);
    }
    let text = value.as_str().ok_or_else(invalid)?;
    if let Ok(timestamp) = text.parse::<Timestamp>() {
        return Ok(Some(timestamp.to_zoned(zone.clone())));
    }
    if let Ok(date) = text.parse::<Zoned>() {
        return Ok(Some(date.with_time_zone(zone.clone())));
    }
    let local = text
        .parse::<DateTime>()
        .or_else(|_| text.parse::<Date>().map(|date| date.at(0, 0, 0, 0)))
        .map_err(|_| invalid())?;
    local
        .to_zoned(zone.clone())
        .map(Some)
        .map_err(|_| invalid())
}
