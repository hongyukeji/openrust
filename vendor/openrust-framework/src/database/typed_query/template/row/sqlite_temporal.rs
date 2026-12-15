// 改编自 Laravel Rust Framework 7837d40d8 db/neutral/temporal.rs，见 LICENSE-UPSTREAM.md。
use jiff::{
    Span, Timestamp,
    civil::{Date, DateTime, Time},
    tz::Offset,
};

use super::Value;

pub(super) fn date(value: Value) -> Option<Date> {
    let Value::Text(text) = value else {
        return None;
    };
    let mut parser = Parser(text.as_bytes());
    let result = parser.date()?;
    parser.0.is_empty().then_some(result)
}

pub(super) fn time(value: Value) -> Option<Time> {
    let Value::Text(text) = value else {
        return None;
    };
    let mut parser = Parser(text.as_bytes());
    let result = parser.time()?;
    let _ = parser.offset()?;
    Some(result)
}

pub(super) fn datetime(value: Value) -> Option<DateTime> {
    if let Value::Text(text) = value {
        return parse(&text).map(|(date, _)| date);
    }
    // 民用日期可表示的范围比 Timestamp 更大，按天和秒分别转换。
    let (seconds, nanos) = number(value)?;
    let days = Span::new().try_days(seconds.div_euclid(86_400)).ok()?;
    let seconds = seconds.rem_euclid(86_400);
    let time = Time::new(
        (seconds / 3_600) as i8,
        (seconds / 60 % 60) as i8,
        (seconds % 60) as i8,
        nanos,
    )
    .ok()?;
    Some(
        Date::constant(1970, 1, 1)
            .checked_add(days)
            .ok()?
            .to_datetime(time),
    )
}

pub(super) fn timestamp(value: Value) -> Option<Timestamp> {
    if let Value::Text(text) = value {
        let (datetime, offset) = parse(&text)?;
        return offset.unwrap_or(Offset::UTC).to_timestamp(datetime).ok();
    }
    let (seconds, nanos) = number(value)?;
    Timestamp::new(seconds, nanos).ok()
}

fn number(value: Value) -> Option<(i64, i32)> {
    let day = match value {
        Value::Integer(seconds) => return Some((seconds, 0)),
        Value::Real(day) => day,
        _ => return None,
    };
    let instant = (day - 2_440_587.5) * 86_400.0;
    let seconds = instant.floor();
    if !(i64::MIN as f64..-(i64::MIN as f64)).contains(&seconds) {
        return None;
    }
    let nanos = ((instant - seconds) * 1_000_000_000.0) as i32;
    let seconds = (seconds as i64).checked_add(i64::from(nanos / 1_000_000_000))?;
    Some((seconds, nanos % 1_000_000_000))
}

fn parse(text: &str) -> Option<(DateTime, Option<Offset>)> {
    let mut parser = Parser(text.as_bytes());
    let date = parser.date()?;
    parser.byte(b"T ")?;
    let time = parser.time()?;
    Some((date.to_datetime(time), parser.offset()?))
}

struct Parser<'a>(&'a [u8]);

impl Parser<'_> {
    fn date(&mut self) -> Option<Date> {
        let negative = self.byte(b"-+") == Some(b'-');
        let year = i16::try_from(self.number(1, 5)?).ok()?;
        self.byte(b"-")?;
        let month = self.number(1, 2)? as i8;
        self.byte(b"-")?;
        let day = self.number(1, 2)? as i8;

        Date::new(if negative { -year } else { year }, month, day).ok()
    }

    fn time(&mut self) -> Option<Time> {
        let hour = self.number(1, 2)? as i8;
        self.byte(b":")?;
        let minute = self.number(1, 2)? as i8;
        let (mut second, mut nanos) = (0, 0);
        if self.byte(b":").is_some() {
            second = self.number(1, 2)? as i8;
            if self.byte(b".").is_some() {
                let fraction = self
                    .0
                    .iter()
                    .take_while(|byte| byte.is_ascii_digit())
                    .count();
                if fraction == 0 {
                    return None;
                }
                let kept = fraction.min(9);
                nanos = self.digits(kept)? * 10_u32.pow(9 - kept as u32);
                self.0 = &self.0[fraction - kept..];
            }
        }

        Time::new(hour, minute, second, nanos as i32).ok()
    }

    fn offset(&mut self) -> Option<Option<Offset>> {
        let offset = match self.byte(b"Zz+-") {
            None => None,
            Some(b'Z' | b'z') => Some(Offset::UTC),
            Some(sign) => {
                let hours = self.digits(2).filter(|hours| *hours < 24)? as i32;
                self.byte(b":");
                let minutes = self.digits(2).filter(|minutes| *minutes < 60)? as i32;
                let seconds = hours * 3_600 + minutes * 60;
                Some(Offset::from_seconds(if sign == b'-' { -seconds } else { seconds }).ok()?)
            }
        };

        self.0.is_empty().then_some(offset)
    }

    fn byte(&mut self, allowed: &[u8]) -> Option<u8> {
        let (&byte, rest) = self.0.split_first()?;
        allowed.contains(&byte).then(|| {
            self.0 = rest;
            byte
        })
    }

    fn number(&mut self, min: usize, max: usize) -> Option<u32> {
        let count = self
            .0
            .iter()
            .take(max)
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        if count < min {
            return None;
        }

        self.digits(count)
    }

    fn digits(&mut self, count: usize) -> Option<u32> {
        let digits = self.0.get(..count)?;
        if !digits.iter().all(u8::is_ascii_digit) {
            return None;
        }
        self.0 = &self.0[count..];

        Some(
            digits
                .iter()
                .fold(0, |value, digit| value * 10 + u32::from(digit - b'0')),
        )
    }
}
