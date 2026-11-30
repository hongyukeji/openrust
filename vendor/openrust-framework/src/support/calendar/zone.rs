//! 显式时区身份、历史 transition 与 RFC 8536 POSIX 尾规则。
//! 固定来源与 MIT 许可见同目录 SOURCES.md / LICENSE.timelib。

use super::Result;
use super::civil::Civil;
use super::posix::{self, Tail, TailRecord};
use super::{CalendarInstant, calendar_error};
use jiff::tz::{AmbiguousOffset, TimeZone};

#[derive(Clone, Debug, PartialEq, Eq)]
enum ZoneKind {
    Native(TimeZone),
    Fixed(i32),
    Named {
        zone: Option<TimeZone>,
        record: &'static TailRecord,
        tail: Tail,
    },
}

/// 已解析的 IANA、固定偏移或缩写时区；保留原始时区身份。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTimezone {
    name: String,
    kind: ZoneKind,
}
impl Default for ResolvedTimezone {
    fn default() -> Self {
        Self::utc()
    }
}
impl ResolvedTimezone {
    pub(super) fn from_jiff(zone: TimeZone, timestamp: jiff::Timestamp) -> Self {
        let name = zone.iana_name().map_or_else(
            || offset_name(zone.to_offset(timestamp).seconds()),
            str::to_owned,
        );
        let kind = if zone.iana_name().is_none() {
            zone.to_fixed_offset().map_or_else(
                |_| ZoneKind::Native(zone),
                |offset| ZoneKind::Fixed(offset.seconds()),
            )
        } else {
            ZoneKind::Native(zone)
        };
        Self { name, kind }
    }
    pub(super) fn jiff_zone(&self) -> Option<TimeZone> {
        match &self.kind {
            ZoneKind::Native(zone) => Some(zone.clone()),
            ZoneKind::Named { zone, .. } => zone.clone(),
            ZoneKind::Fixed(_) => None,
        }
    }
    pub(super) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn is_named_format_zone(&self) -> bool {
        matches!(self.kind, ZoneKind::Named { .. }) || self.name == "UTC"
    }

    pub(super) fn parse_format_zone(name: &str) -> Result<Self> {
        if name.starts_with(['+', '-']) {
            let seconds = parse_format_offset(name)
                .ok_or_else(|| calendar_error("input_timezone_invalid"))?;
            return Ok(Self {
                name: offset_name(seconds),
                kind: ZoneKind::Fixed(seconds),
            });
        }
        // 格式输入优先识别缩写，UTC 在上游按时区标识处理。
        if !name.eq_ignore_ascii_case("UTC")
            && let Some(zone) = Self::parse_abbreviation(name)
        {
            return Ok(zone);
        }
        Self::parse(name)
    }

    /// 构造 UTC 时区。
    pub fn utc() -> Self {
        Self {
            name: "UTC".into(),
            kind: ZoneKind::Fixed(0),
        }
    }
    /// 解析固定 IANA 2025b 名称、固定偏移和 PHP 支持的时区缩写。
    pub fn parse(name: &str) -> Result<Self> {
        if name.len() > super::MAX_CALENDAR_BYTES {
            return Err(super::limit_error());
        }
        if name.eq_ignore_ascii_case("UTC") || name.eq_ignore_ascii_case("GMT") {
            return Ok(Self {
                name: name.to_ascii_uppercase(),
                kind: ZoneKind::Fixed(0),
            });
        }
        if let Some(seconds) = parse_offset(name) {
            return Ok(Self {
                name: offset_name(seconds),
                kind: ZoneKind::Fixed(seconds),
            });
        }
        if let Some(record) = posix::record(name) {
            let tail = Tail::parse(record.rule)?;
            return Ok(Self {
                name: record.name.into(),
                kind: ZoneKind::Named {
                    zone: crate::support::Date::timezone(record.name).ok(),
                    record,
                    tail,
                },
            });
        }
        Self::parse_abbreviation(name).ok_or_else(|| calendar_error("input_timezone_invalid"))
    }

    fn parse_abbreviation(name: &str) -> Option<Self> {
        super::abbreviations::ABBREVIATIONS
            .iter()
            .find(|(key, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, seconds)| Self {
                name: name.to_ascii_uppercase(),
                kind: ZoneKind::Fixed(*seconds),
            })
    }
    /// 查询指定时刻的 UTC 偏移秒数，包含历史 LMT 和无限期 POSIX 尾规则。
    pub fn offset_seconds(&self, instant: CalendarInstant) -> Result<i32> {
        match &self.kind {
            ZoneKind::Native(zone) => Ok(zone.to_offset(instant.try_timestamp()?).seconds()),
            ZoneKind::Fixed(offset) => Ok(*offset),
            ZoneKind::Named { zone, record, tail } => {
                if instant.epoch_seconds >= record.from_epoch {
                    return Ok(tail.state(instant)?.offset);
                }
                if record
                    .first_epoch
                    .is_some_and(|first| instant.epoch_seconds < first)
                {
                    return Ok(record.first_offset);
                }
                let zone = zone
                    .as_ref()
                    .ok_or_else(|| calendar_error("input_timezone_invalid"))?;
                let utc = instant.try_timestamp()?;
                Ok(zone.to_offset(utc).seconds())
            }
        }
    }
    pub(super) fn abbreviation(&self, instant: CalendarInstant) -> Result<String> {
        match &self.kind {
            ZoneKind::Native(zone) => Ok(zone
                .to_offset_info(instant.try_timestamp()?)
                .abbreviation()
                .to_owned()),
            ZoneKind::Fixed(offset) => {
                if self.name.starts_with(['+', '-']) {
                    let absolute = i64::from(*offset).abs();
                    Ok(format!(
                        "GMT{}{:02}{:02}",
                        if *offset < 0 { '-' } else { '+' },
                        absolute / 3600,
                        absolute / 60 % 60
                    ))
                } else {
                    Ok(self.name.clone())
                }
            }
            ZoneKind::Named { zone, record, tail } => {
                if instant.epoch_seconds >= record.from_epoch {
                    return Ok(tail.state(instant)?.abbreviation.into());
                }
                if record
                    .first_epoch
                    .is_some_and(|first| instant.epoch_seconds < first)
                {
                    return Ok(record.first_abbreviation.into());
                }
                let zone = zone
                    .as_ref()
                    .ok_or_else(|| calendar_error("input_timezone_invalid"))?;
                let utc = instant.try_timestamp()?;
                Ok(zone.to_offset_info(utc).abbreviation().to_owned())
            }
        }
    }
    pub(super) fn is_dst(&self, instant: CalendarInstant) -> Result<bool> {
        match &self.kind {
            ZoneKind::Native(zone) => {
                Ok(zone.to_offset_info(instant.try_timestamp()?).dst().is_dst())
            }
            ZoneKind::Fixed(_) => Ok(false),
            ZoneKind::Named { zone, record, tail } => {
                if instant.epoch_seconds >= record.from_epoch {
                    return Ok(tail.state(instant)?.is_dst);
                }
                if record
                    .first_epoch
                    .is_some_and(|first| instant.epoch_seconds < first)
                {
                    return Ok(record.first_is_dst);
                }
                let zone = zone
                    .as_ref()
                    .ok_or_else(|| calendar_error("input_timezone_invalid"))?;
                let utc = instant.try_timestamp()?;
                Ok(zone.to_offset_info(utc).dst().is_dst())
            }
        }
    }

    pub(super) fn civil(&self, instant: CalendarInstant) -> Result<Civil> {
        Civil::from_instant(instant, self.offset_seconds(instant)?)
    }
    pub(super) fn resolve(
        &self,
        civil: Civil,
        prefer_dst: Option<bool>,
    ) -> Result<CalendarInstant> {
        let civil = civil.normalize()?;
        match &self.kind {
            ZoneKind::Native(zone) => self.resolve_jiff(zone, civil, prefer_dst),
            ZoneKind::Fixed(offset) => civil.instant(*offset),
            ZoneKind::Named { zone, record, tail } => {
                let early = civil.instant(record.first_offset)?;
                if record
                    .first_epoch
                    .is_some_and(|first| early.epoch_seconds < first)
                {
                    return Ok(early);
                }
                if let Some(instant) = tail.resolve(civil, record.from_epoch, prefer_dst)? {
                    return Ok(instant);
                }
                let zone = zone
                    .as_ref()
                    .ok_or_else(|| calendar_error("input_timezone_invalid"))?;
                self.resolve_jiff(zone, civil, prefer_dst)
            }
        }
    }
    fn resolve_jiff(
        &self,
        zone: &TimeZone,
        civil: Civil,
        prefer_dst: Option<bool>,
    ) -> Result<CalendarInstant> {
        let naive = civil.naive()?;
        let ambiguous = zone.to_ambiguous_timestamp(naive);
        let instant = match ambiguous.offset() {
            AmbiguousOffset::Unambiguous { offset } => offset.to_timestamp(naive),
            AmbiguousOffset::Fold { before, after } => {
                // timelib 暂按 UTC 查询本地分量的偏移；东西半球回拨选择因此不同。
                let guess = self.offset_seconds(civil.instant(0)?)?;
                let first = before
                    .to_timestamp(naive)
                    .map_err(|_| calendar_error("input_timezone_invalid"))?;
                let second = after
                    .to_timestamp(naive)
                    .map_err(|_| calendar_error("input_timezone_invalid"))?;
                let first_is_dst = zone.to_offset_info(first).dst().is_dst();
                let second_is_dst = zone.to_offset_info(second).dst().is_dst();
                let use_first = match prefer_dst {
                    Some(preferred) if first_is_dst != second_is_dst => first_is_dst == preferred,
                    _ => before.seconds() == guess,
                };
                Ok(if use_first { first } else { second })
            }
            AmbiguousOffset::Gap { before, .. } => before.to_timestamp(naive),
        }
        .map_err(|_| calendar_error("input_timezone_invalid"))?;
        CalendarInstant::from_timestamp(instant)
    }
}

fn parse_format_offset(name: &str) -> Option<i32> {
    let digits = name.get(1..)?;
    let prefix = |offset: usize| {
        digits[offset..]
            .split(':')
            .next()
            .and_then(|part| part.parse::<i32>().ok())
            .unwrap_or(0)
    };
    let bytes = digits.as_bytes();
    let (hours, minutes, seconds) = match bytes.len() {
        1 | 2 => (prefix(0), 0, 0),
        3 | 4 if bytes[1] == b':' => (prefix(0), prefix(2), 0),
        3..=5 if bytes[2] == b':' => (prefix(0), prefix(3), 0),
        3 | 4 => (prefix(0) / 100, prefix(0) % 100, 0),
        6 => (prefix(0) / 10_000, prefix(0) / 100 % 100, prefix(0) % 100),
        8 if bytes[2] == b':' && bytes[5] == b':' => (prefix(0), prefix(3), prefix(6)),
        _ => return None,
    };
    let sign = if name.starts_with('-') { -1 } else { 1 };
    Some(sign * (hours * 3600 + minutes * 60 + seconds))
}

fn parse_offset(name: &str) -> Option<i32> {
    let bytes = name.as_bytes();
    let sign = match bytes.first()? {
        b'+' => 1i32,
        b'-' => -1,
        _ => return None,
    };
    let digits = name.get(1..)?;
    let parts: Vec<_> = digits.split(':').collect();
    if parts
        .iter()
        .any(|part| !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    let integer = |value: &str| {
        if value.is_empty() {
            Some(0)
        } else {
            value.parse::<i32>().ok()
        }
    };
    let (hours, minutes, seconds) = if parts.len() > 1 {
        if parts.len() > 3 || parts[0].is_empty() {
            return None;
        }
        if parts.len() == 3 && (parts[1].is_empty() || parts[2].is_empty()) {
            // PHP 8.5 parse_zone 的三段空字段兼容行为；始终拒绝嵌入符号。
            (0, 0, integer(parts[0])?)
        } else {
            (
                integer(parts[0])?,
                integer(parts[1])?,
                parts.get(2).map_or(Some(0), |part| integer(part))?,
            )
        }
    } else {
        match digits.len() {
            1 | 2 => (integer(digits)?, 0, 0),
            3 => (integer(digits.get(..1)?)?, integer(digits.get(1..)?)?, 0),
            4 => (integer(digits.get(..2)?)?, integer(digits.get(2..)?)?, 0),
            6 => (
                integer(digits.get(..2)?)?,
                integer(digits.get(2..4)?)?,
                integer(digits.get(4..)?)?,
            ),
            _ => return None,
        }
    };
    if minutes > 99 || seconds > 99 || hours > 99 {
        return None;
    }
    let offset = hours
        .checked_mul(3600)?
        .checked_add(minutes.checked_mul(60)?)?
        .checked_add(seconds)?;
    if offset >= 360_000 {
        return None;
    }
    offset.checked_mul(sign)
}

pub(super) fn display_offset(offset: i32) -> String {
    let abs = i64::from(offset).abs();
    format!(
        "{}{:02}:{:02}",
        if offset < 0 { '-' } else { '+' },
        abs / 3600,
        abs / 60 % 60
    )
}
pub(super) fn offset_name(offset: i32) -> String {
    let displayed = display_offset(offset);
    let seconds = i64::from(offset).abs() % 60;
    if seconds == 0 {
        displayed
    } else {
        format!("{displayed}:{seconds:02}")
    }
}
