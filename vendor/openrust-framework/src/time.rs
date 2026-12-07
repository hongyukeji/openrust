//! 应用时钟和框架使用的原生日期时间类型。

mod dates;
mod exact;
mod moment;
pub use dates::Dates;
pub use exact::ExactDuration;
pub use jiff::civil::Weekday;
pub use jiff::{
    Error, RoundMode, SignedDuration, SignedDurationRound, Span, SpanArithmetic, SpanCompare,
    SpanFieldwise, SpanRelativeTo, SpanRound, SpanTotal, Timestamp, TimestampArithmetic,
    TimestampDifference, TimestampDisplayWithOffset, TimestampRound, TimestampSeries, ToSpan, Unit,
    Zoned as ZonedDateTime, ZonedArithmetic as ZonedDateTimeArithmetic,
    ZonedDifference as ZonedDateTimeDifference, ZonedRound as ZonedDateTimeRound,
    ZonedSeries as ZonedDateTimeSeries, ZonedWith as ZonedDateTimeWith, civil, fmt, tz,
};
pub use moment::Moment;
pub(crate) use moment::{MomentKind, as_system_time};

/// 当前应用时钟的 UTC 时间。
#[track_caller]
#[must_use]
pub fn now() -> ZonedDateTime {
    let owner = crate::support::facades::current_container().expect("now() 需要应用作用域");
    crate::support::utc_now_for(Some(&owner)).to_zoned(tz::TimeZone::UTC)
}

/// 当前应用时钟的 UTC 日期。
#[track_caller]
#[must_use]
pub fn today() -> civil::Date {
    now().date()
}

pub(crate) fn clock_timestamp() -> Timestamp {
    crate::support::facades::current_container()
        .as_deref()
        .map_or_else(Timestamp::now, |owner| {
            crate::support::utc_now_for(Some(owner))
        })
}
