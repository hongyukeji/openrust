use super::{
    Span, Timestamp, Unit, Weekday, ZonedDateTime, civil::Date, fmt::strtime, now, today,
    tz::TimeZone,
};

/// 日期判断、运算、差值及展示扩展，读取当前应用时钟。
pub trait Dates: Sized {
    fn is_past(&self) -> bool;
    fn is_future(&self) -> bool;
    fn is_today(&self) -> bool;
    fn is_tomorrow(&self) -> bool;
    fn is_yesterday(&self) -> bool;
    fn is_weekend(&self) -> bool;
    fn is_weekday(&self) -> bool {
        !self.is_weekend()
    }
    fn is_same_day(&self, other: &Self) -> bool;
    fn is_between(&self, start: &Self, end: &Self) -> bool;
    fn plus(&self, span: Span) -> Self;
    fn minus(&self, span: Span) -> Self;
    fn diff_in_days(&self, other: &Self) -> i64;
    fn diff_in_hours(&self, other: &Self) -> i64;
    fn diff_in_minutes(&self, other: &Self) -> i64;
    fn diff_in_seconds(&self, other: &Self) -> i64;
    fn for_humans(&self) -> String;
    fn compact_for_humans(&self) -> String;
    fn format(&self, format: &str) -> String;
}

fn weekend(day: Weekday) -> bool {
    matches!(day, Weekday::Saturday | Weekday::Sunday)
}

fn local_now(value: &ZonedDateTime) -> ZonedDateTime {
    now().with_time_zone(value.time_zone().clone())
}

fn difference(from: &ZonedDateTime, to: &ZonedDateTime, unit: Unit) -> Span {
    let to = to.with_time_zone(from.time_zone().clone());
    from.until((unit, &to)).expect("时间差应在区间范围内")
}

fn relative(value: &ZonedDateTime, current: &ZonedDateTime, compact: bool) -> String {
    let future = value.timestamp() > current.timestamp();
    let (start, end) = if future {
        (current, value)
    } else {
        (value, current)
    };
    let Ok(span) = start.until((Unit::Year, end)) else {
        return String::new();
    };
    format_relative(span, future, compact)
}

fn format_relative(span: Span, future: bool, compact: bool) -> String {
    let units = [
        (i64::from(span.get_years()), "year", "y"),
        (i64::from(span.get_months()), "month", "mo"),
        (i64::from(span.get_days() / 7), "week", "w"),
        (i64::from(span.get_days()), "day", "d"),
        (i64::from(span.get_hours()), "hour", "h"),
        (span.get_minutes(), "minute", "m"),
        (span.get_seconds(), "second", "s"),
    ];
    let Some((count, name, abbreviation)) = units.into_iter().find(|(count, _, _)| *count > 0)
    else {
        return "just now".into();
    };
    let amount = if compact {
        format!("{count}{abbreviation}")
    } else {
        let plural = if count == 1 { "" } else { "s" };
        format!("{count} {name}{plural}")
    };
    if future {
        format!("in {amount}")
    } else {
        format!("{amount} ago")
    }
}

impl Dates for ZonedDateTime {
    fn is_past(&self) -> bool {
        self.timestamp() < now().timestamp()
    }
    fn is_future(&self) -> bool {
        self.timestamp() > now().timestamp()
    }
    fn is_today(&self) -> bool {
        self.date() == local_now(self).date()
    }
    fn is_tomorrow(&self) -> bool {
        self.date()
            .yesterday()
            .is_ok_and(|date| date == local_now(self).date())
    }
    fn is_yesterday(&self) -> bool {
        self.date()
            .tomorrow()
            .is_ok_and(|date| date == local_now(self).date())
    }
    fn is_weekend(&self) -> bool {
        weekend(self.weekday())
    }
    fn is_same_day(&self, other: &Self) -> bool {
        self.date() == other.with_time_zone(self.time_zone().clone()).date()
    }
    fn is_between(&self, start: &Self, end: &Self) -> bool {
        (start.timestamp()..=end.timestamp()).contains(&self.timestamp())
    }
    fn plus(&self, span: Span) -> Self {
        self.checked_add(span).expect("日期运算超出范围")
    }
    fn minus(&self, span: Span) -> Self {
        self.checked_sub(span).expect("日期运算超出范围")
    }
    fn diff_in_days(&self, other: &Self) -> i64 {
        i64::from(difference(self, other, Unit::Day).get_days())
    }
    fn diff_in_hours(&self, other: &Self) -> i64 {
        i64::from(difference(self, other, Unit::Hour).get_hours())
    }
    fn diff_in_minutes(&self, other: &Self) -> i64 {
        difference(self, other, Unit::Minute).get_minutes()
    }
    fn diff_in_seconds(&self, other: &Self) -> i64 {
        difference(self, other, Unit::Second).get_seconds()
    }
    fn for_humans(&self) -> String {
        relative(self, &local_now(self), false)
    }
    fn compact_for_humans(&self) -> String {
        relative(self, &local_now(self), true)
    }
    fn format(&self, format: &str) -> String {
        strtime::format(format, self).expect("无效的日期格式")
    }
}

fn utc(timestamp: Timestamp) -> ZonedDateTime {
    timestamp.to_zoned(TimeZone::UTC)
}

impl Dates for Timestamp {
    fn is_past(&self) -> bool {
        *self < now().timestamp()
    }
    fn is_future(&self) -> bool {
        *self > now().timestamp()
    }
    fn is_today(&self) -> bool {
        utc(*self).is_today()
    }
    fn is_tomorrow(&self) -> bool {
        utc(*self).is_tomorrow()
    }
    fn is_yesterday(&self) -> bool {
        utc(*self).is_yesterday()
    }
    fn is_weekend(&self) -> bool {
        utc(*self).is_weekend()
    }
    fn is_same_day(&self, other: &Self) -> bool {
        utc(*self).is_same_day(&utc(*other))
    }
    fn is_between(&self, start: &Self, end: &Self) -> bool {
        (start..=end).contains(&self)
    }
    fn plus(&self, span: Span) -> Self {
        utc(*self).plus(span).timestamp()
    }
    fn minus(&self, span: Span) -> Self {
        utc(*self).minus(span).timestamp()
    }
    fn diff_in_days(&self, other: &Self) -> i64 {
        utc(*self).diff_in_days(&utc(*other))
    }
    fn diff_in_hours(&self, other: &Self) -> i64 {
        utc(*self).diff_in_hours(&utc(*other))
    }
    fn diff_in_minutes(&self, other: &Self) -> i64 {
        utc(*self).diff_in_minutes(&utc(*other))
    }
    fn diff_in_seconds(&self, other: &Self) -> i64 {
        utc(*self).diff_in_seconds(&utc(*other))
    }
    fn for_humans(&self) -> String {
        utc(*self).for_humans()
    }
    fn compact_for_humans(&self) -> String {
        utc(*self).compact_for_humans()
    }
    fn format(&self, format: &str) -> String {
        utc(*self).format(format)
    }
}

fn date_relative(value: Date, compact: bool) -> String {
    let current = today();
    if value == current {
        return "today".into();
    }
    let future = value > current;
    let (start, end) = if future {
        (current, value)
    } else {
        (value, current)
    };
    let Ok(span) = start.until((Unit::Year, end)) else {
        return String::new();
    };
    format_relative(span, future, compact)
}

impl Dates for Date {
    fn is_past(&self) -> bool {
        *self < today()
    }
    fn is_future(&self) -> bool {
        *self > today()
    }
    fn is_today(&self) -> bool {
        *self == today()
    }
    fn is_tomorrow(&self) -> bool {
        self.yesterday().is_ok_and(|date| date == today())
    }
    fn is_yesterday(&self) -> bool {
        self.tomorrow().is_ok_and(|date| date == today())
    }
    fn is_weekend(&self) -> bool {
        weekend(self.weekday())
    }
    fn is_same_day(&self, other: &Self) -> bool {
        self == other
    }
    fn is_between(&self, start: &Self, end: &Self) -> bool {
        (start..=end).contains(&self)
    }
    fn plus(&self, span: Span) -> Self {
        self.checked_add(span).expect("日期运算超出范围")
    }
    fn minus(&self, span: Span) -> Self {
        self.checked_sub(span).expect("日期运算超出范围")
    }
    fn diff_in_days(&self, other: &Self) -> i64 {
        i64::from(
            self.until((Unit::Day, *other))
                .expect("日期差应在区间范围内")
                .get_days(),
        )
    }
    fn diff_in_hours(&self, other: &Self) -> i64 {
        self.diff_in_days(other) * 24
    }
    fn diff_in_minutes(&self, other: &Self) -> i64 {
        self.diff_in_hours(other) * 60
    }
    fn diff_in_seconds(&self, other: &Self) -> i64 {
        self.diff_in_minutes(other) * 60
    }
    fn for_humans(&self) -> String {
        date_relative(*self, false)
    }
    fn compact_for_humans(&self) -> String {
        date_relative(*self, true)
    }
    fn format(&self, format: &str) -> String {
        strtime::format(format, *self).expect("无效的日期格式")
    }
}
