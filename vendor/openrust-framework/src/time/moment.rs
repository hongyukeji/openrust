use std::time::{Duration, SystemTime};

use super::{ExactDuration, SignedDuration, Span, Timestamp, ZonedDateTime, clock_timestamp};

/// 相对延迟或绝对时间点。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment(pub(crate) MomentKind);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MomentKind {
    After(Duration),
    At(SystemTime),
}

impl Moment {
    /// 返回剩余时长，已过去的时间点返回零。
    pub fn remaining(self) -> Duration {
        match self.0 {
            MomentKind::After(duration) => duration,
            MomentKind::At(time) => time
                .duration_since(as_system_time(clock_timestamp()))
                .unwrap_or(Duration::ZERO),
        }
    }

    /// 计算相对延迟对应的绝对时间。
    pub fn time(self) -> SystemTime {
        match self.0 {
            MomentKind::At(time) => time,
            MomentKind::After(duration) => as_system_time(clock_timestamp())
                .checked_add(duration)
                .unwrap_or_else(|| as_system_time(Timestamp::MAX)),
        }
    }
}

pub(crate) fn as_system_time(timestamp: Timestamp) -> SystemTime {
    SystemTime::try_from(timestamp).expect("系统时间应能表示该时间戳")
}

impl From<Duration> for Moment {
    fn from(value: Duration) -> Self {
        Self(MomentKind::After(value))
    }
}

impl From<ExactDuration> for Moment {
    fn from(value: ExactDuration) -> Self {
        Duration::from(value).into()
    }
}

impl From<Span> for Moment {
    fn from(value: Span) -> Self {
        ExactDuration::from(value).into()
    }
}

impl From<SignedDuration> for Moment {
    fn from(value: SignedDuration) -> Self {
        ExactDuration::from(value).into()
    }
}

impl From<Timestamp> for Moment {
    fn from(value: Timestamp) -> Self {
        as_system_time(value).into()
    }
}

impl From<SystemTime> for Moment {
    fn from(value: SystemTime) -> Self {
        Self(MomentKind::At(value))
    }
}

impl From<ZonedDateTime> for Moment {
    fn from(value: ZonedDateTime) -> Self {
        value.timestamp().into()
    }
}

impl From<&ZonedDateTime> for Moment {
    fn from(value: &ZonedDateTime) -> Self {
        value.timestamp().into()
    }
}
