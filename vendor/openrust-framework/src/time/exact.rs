use std::{
    cmp::Ordering,
    fmt,
    iter::Sum,
    ops::{Add, AddAssign, Deref, Sub, SubAssign},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use super::{SignedDuration, Span, ZonedDateTimeArithmetic, clock_timestamp, tz::TimeZone};

/// 可与日历区间比较的非负精确时长。
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ExactDuration(Duration);

impl ExactDuration {
    pub const fn new(duration: Duration) -> Self {
        Self(duration)
    }
}

impl Deref for ExactDuration {
    type Target = Duration;
    fn deref(&self) -> &Duration {
        &self.0
    }
}

impl fmt::Debug for ExactDuration {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, formatter)
    }
}

impl fmt::Display for ExactDuration {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(
            &jiff::fmt::friendly::SpanPrinter::new().unsigned_duration_to_string(&self.0),
        )
    }
}

impl From<Duration> for ExactDuration {
    fn from(value: Duration) -> Self {
        Self(value)
    }
}

impl From<Span> for ExactDuration {
    fn from(span: Span) -> Self {
        Self::from(ZonedDateTimeArithmetic::from(span))
    }
}

impl From<ZonedDateTimeArithmetic> for ExactDuration {
    fn from(span: ZonedDateTimeArithmetic) -> Self {
        let start = clock_timestamp().to_zoned(TimeZone::UTC);
        let duration = match start.checked_add(span) {
            Ok(end) => Duration::try_from(end.timestamp().duration_since(start.timestamp()))
                .unwrap_or(Duration::ZERO),
            Err(_) => Duration::MAX,
        };
        Self(duration)
    }
}

impl From<SignedDuration> for ExactDuration {
    fn from(value: SignedDuration) -> Self {
        Self(Duration::try_from(value).unwrap_or(Duration::ZERO))
    }
}

impl From<ExactDuration> for Duration {
    fn from(value: ExactDuration) -> Duration {
        value.0
    }
}

impl From<ExactDuration> for ZonedDateTimeArithmetic {
    fn from(value: ExactDuration) -> Self {
        value.0.into()
    }
}

impl PartialEq<Duration> for ExactDuration {
    fn eq(&self, other: &Duration) -> bool {
        self.0 == *other
    }
}

impl PartialEq<Span> for ExactDuration {
    fn eq(&self, other: &Span) -> bool {
        *self == Self::from(*other)
    }
}

impl PartialEq<SignedDuration> for ExactDuration {
    fn eq(&self, other: &SignedDuration) -> bool {
        SignedDuration::try_from(self.0).is_ok_and(|value| value == *other)
    }
}

impl PartialOrd<Duration> for ExactDuration {
    fn partial_cmp(&self, other: &Duration) -> Option<Ordering> {
        self.0.partial_cmp(other)
    }
}

impl PartialOrd<Span> for ExactDuration {
    fn partial_cmp(&self, other: &Span) -> Option<Ordering> {
        self.partial_cmp(&Self::from(*other))
    }
}

impl Add for ExactDuration {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

impl Add<Duration> for ExactDuration {
    type Output = Self;
    fn add(self, other: Duration) -> Self {
        Self(self.0 + other)
    }
}

impl Add<ExactDuration> for Duration {
    type Output = Self;
    fn add(self, other: ExactDuration) -> Self {
        self + other.0
    }
}

impl Sub for ExactDuration {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self(self.0 - other.0)
    }
}

impl Sub<Duration> for ExactDuration {
    type Output = Self;
    fn sub(self, other: Duration) -> Self {
        Self(self.0 - other)
    }
}

impl Sub<ExactDuration> for Duration {
    type Output = Self;
    fn sub(self, other: ExactDuration) -> Self {
        self - other.0
    }
}

impl AddAssign for ExactDuration {
    fn add_assign(&mut self, other: Self) {
        self.0 += other.0;
    }
}

impl AddAssign<Duration> for ExactDuration {
    fn add_assign(&mut self, other: Duration) {
        self.0 += other;
    }
}

impl AddAssign<ExactDuration> for Duration {
    fn add_assign(&mut self, other: ExactDuration) {
        *self += other.0;
    }
}

impl SubAssign for ExactDuration {
    fn sub_assign(&mut self, other: Self) {
        self.0 -= other.0;
    }
}

impl SubAssign<Duration> for ExactDuration {
    fn sub_assign(&mut self, other: Duration) {
        self.0 -= other;
    }
}

impl SubAssign<ExactDuration> for Duration {
    fn sub_assign(&mut self, other: ExactDuration) {
        *self -= other.0;
    }
}

impl Sum for ExactDuration {
    fn sum<I: Iterator<Item = Self>>(values: I) -> Self {
        Self(values.map(|value| value.0).sum())
    }
}
