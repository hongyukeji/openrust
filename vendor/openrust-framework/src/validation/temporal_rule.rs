use std::{cmp::Ordering, sync::OnceLock};

use jiff::{Timestamp, civil::Date, fmt::strtime::BrokenDownTime, tz::Offset};

use super::{Rule, RuleFailure, Value, rule::Kind};

impl Rule {
    /// 接受年份 0001 至 9999 的 YYYY-MM-DD 日期。
    pub fn calendar_date() -> Self {
        Self::new(Kind::Temporal(TemporalRule::CalendarDate))
    }

    /// 接受包含秒与 UTC 偏移的 RFC 3339 时间戳。
    pub fn datetime() -> Self {
        Self::new(Kind::Temporal(TemporalRule::DateTime))
    }

    /// 使用 strftime 格式验证日期或时间。格式可接受完整日期、时间或两者。
    pub fn date_format(formats: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::new(Kind::Temporal(TemporalRule::Formats(
            formats.into_iter().map(Into::into).collect(),
        )))
    }

    pub fn iana_timezone() -> Self {
        Self::new(Kind::Temporal(TemporalRule::TimeZone))
    }

    pub fn after(field: impl Into<String>) -> Self {
        comparison(DateComparator::After, field)
    }

    pub fn after_or_equal(field: impl Into<String>) -> Self {
        comparison(DateComparator::OnOrAfter, field)
    }

    pub fn before(field: impl Into<String>) -> Self {
        comparison(DateComparator::Before, field)
    }

    pub fn before_or_equal(field: impl Into<String>) -> Self {
        comparison(DateComparator::OnOrBefore, field)
    }

    pub fn date_equals(field: impl Into<String>) -> Self {
        comparison(DateComparator::Equals, field)
    }

    pub fn after_today() -> Self {
        today("after_today", DateComparator::After)
    }

    pub fn today_or_after() -> Self {
        today("today_or_after", DateComparator::OnOrAfter)
    }

    pub fn before_today() -> Self {
        today("before_today", DateComparator::Before)
    }

    pub fn today_or_before() -> Self {
        today("today_or_before", DateComparator::OnOrBefore)
    }
}

#[derive(Clone)]
pub(super) enum TemporalRule {
    CalendarDate,
    DateTime,
    Formats(Vec<String>),
    TimeZone,
    Compare(DateComparator, String),
    Today(&'static str, DateComparator),
}

#[derive(Clone, Copy)]
pub(super) enum DateComparator {
    After,
    OnOrAfter,
    Before,
    OnOrBefore,
    Equals,
}

impl DateComparator {
    const fn name(self) -> &'static str {
        match self {
            Self::After => "after",
            Self::OnOrAfter => "after_or_equal",
            Self::Before => "before",
            Self::OnOrBefore => "before_or_equal",
            Self::Equals => "date_equals",
        }
    }

    const fn matches(self, ordering: Ordering) -> bool {
        match self {
            Self::After => ordering.is_gt(),
            Self::OnOrAfter => ordering.is_ge(),
            Self::Before => ordering.is_lt(),
            Self::OnOrBefore => ordering.is_le(),
            Self::Equals => ordering.is_eq(),
        }
    }
}

fn comparison(comparator: DateComparator, field: impl Into<String>) -> Rule {
    Rule::new(Kind::Temporal(TemporalRule::Compare(
        comparator,
        field.into(),
    )))
}

fn today(name: &'static str, comparator: DateComparator) -> Rule {
    Rule::new(Kind::Temporal(TemporalRule::Today(name, comparator)))
}

fn calendar_date(text: &str) -> Option<Date> {
    let bytes = text.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| matches!(index, 4 | 7) || byte.is_ascii_digit())
    {
        return None;
    }
    text.parse::<Date>().ok().filter(|date| date.year() > 0)
}

fn timestamp(text: &str) -> Option<Timestamp> {
    static FORMAT: OnceLock<regex::Regex> = OnceLock::new();
    let format = FORMAT.get_or_init(|| {
        regex::Regex::new(concat!(
            r"\A[0-9]{4}-[0-9]{2}-[0-9]{2}[Tt]",
            r"(?:[01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9]",
            r"(?:\.[0-9]{1,9})?(?:[Zz]|[+-](?:[01][0-9]|2[0-3]):[0-5][0-9])\z"
        ))
        .expect("固定时间戳格式")
    });
    format.is_match(text).then(|| text.parse().ok()).flatten()
}

enum TemporalValue {
    Day(Date),
    Moment(Timestamp),
}

impl TemporalValue {
    fn parse(value: &Value) -> Option<Self> {
        let text = value.as_str()?;
        if let Some(date) = calendar_date(text) {
            return Some(Self::Day(date));
        }
        timestamp(text).map(Self::Moment)
    }

    fn compare(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Self::Day(date), Self::Day(other)) => Some(date.cmp(other)),
            (Self::Moment(instant), Self::Moment(other)) => Some(instant.cmp(other)),
            _ => None,
        }
    }

    fn utc_day(self) -> Date {
        match self {
            Self::Day(date) => date,
            Self::Moment(timestamp) => Offset::UTC.to_datetime(timestamp).date(),
        }
    }
}

fn matches_format(text: &str, format: &str) -> bool {
    let Ok(parsed) = BrokenDownTime::parse(format, text) else {
        return false;
    };
    let Ok(time) = parsed.to_time() else {
        return false;
    };
    let date_fields = parsed.year().is_some()
        || parsed.month().is_some()
        || parsed.day().is_some()
        || parsed.iso_week_year().is_some()
        || parsed.iso_week().is_some()
        || parsed.day_of_year().is_some()
        || parsed.weekday().is_some();
    let mut canonical = if date_fields {
        let Ok(date) = parsed.to_date() else {
            return false;
        };
        if parsed.offset().is_some() && parsed.to_timestamp().is_err() {
            return false;
        }
        BrokenDownTime::from(jiff::civil::DateTime::from_parts(date, time))
    } else if parsed.hour().is_some() {
        BrokenDownTime::from(time)
    } else {
        return false;
    };
    canonical.set_offset(parsed.offset());
    canonical
        .to_string(format)
        .is_ok_and(|formatted| formatted == text)
        || (1..=9)
            .map_while(|precision| fixed_fraction_precision(format, precision))
            .any(|format| {
                canonical
                    .to_string(&format)
                    .is_ok_and(|formatted| formatted == text)
            })
}

fn fixed_fraction_precision(format: &str, precision: u8) -> Option<String> {
    let mut rest = format;
    let mut fixed = String::with_capacity(format.len() + 1);
    let mut changed = false;
    let digit = char::from(b'0' + precision);
    while let Some(index) = rest.find('%') {
        fixed.push_str(&rest[..index]);
        rest = &rest[index..];
        if let Some(after) = rest.strip_prefix("%f") {
            fixed.extend(['%', digit, 'f']);
            rest = after;
            changed = true;
        } else if let Some(after) = rest.strip_prefix("%.f") {
            fixed.extend(['%', '.', digit, 'f']);
            rest = after;
            changed = true;
        } else {
            // 保留已转义的百分号，%%f 表示字面量。
            let length = rest[1..]
                .chars()
                .next()
                .map_or(1, |next| 1 + next.len_utf8());
            fixed.push_str(&rest[..length]);
            rest = &rest[length..];
        }
    }
    fixed.push_str(rest);
    changed.then_some(fixed)
}

impl TemporalRule {
    pub(super) fn uses_submitted_text(&self) -> bool {
        matches!(
            self,
            Self::CalendarDate | Self::DateTime | Self::Compare(..) | Self::Today(..)
        )
    }

    pub(super) fn failure(
        &self,
        value: &Value,
        other: Option<&Value>,
        other_label: &str,
    ) -> Option<RuleFailure> {
        let text = value.as_str();
        match self {
            Self::CalendarDate => text
                .and_then(calendar_date)
                .is_none()
                .then(|| RuleFailure::new("validation.date")),
            Self::DateTime => text
                .and_then(timestamp)
                .is_none()
                .then(|| RuleFailure::new("validation.datetime")),
            Self::TimeZone => text
                .is_none_or(|text| jiff::tz::TimeZone::get(text).is_err())
                .then(|| RuleFailure::new("validation.timezone")),
            Self::Formats(formats) => text
                .is_none_or(|text| !formats.iter().any(|format| matches_format(text, format)))
                .then(|| {
                    let mut failure = RuleFailure::new("validation.date_format");
                    failure
                        .replacements
                        .insert("format".into(), formats.join(", "));
                    failure
                }),
            Self::Compare(comparator, _) => {
                let Some(value) = TemporalValue::parse(value) else {
                    return Some(RuleFailure::new("validation.date"));
                };
                let passed = other
                    .and_then(TemporalValue::parse)
                    .and_then(|other| value.compare(&other))
                    .is_some_and(|order| comparator.matches(order));
                (!passed).then(|| {
                    let mut failure = RuleFailure::new(format!("validation.{}", comparator.name()));
                    failure
                        .replacements
                        .insert("date".into(), other_label.to_owned());
                    failure
                        .replacements
                        .insert("other".into(), other_label.to_owned());
                    failure
                })
            }
            Self::Today(name, comparator) => {
                let Some(value) = TemporalValue::parse(value) else {
                    return Some(RuleFailure::new("validation.date"));
                };
                let current = crate::support::facades::current_container();
                let utc = crate::support::utc_now_for(current.as_deref());
                let today = Offset::UTC.to_datetime(utc).date();
                (!comparator.matches(value.utc_day().cmp(&today)))
                    .then(|| RuleFailure::new(format!("validation.{name}")))
            }
        }
    }
}
