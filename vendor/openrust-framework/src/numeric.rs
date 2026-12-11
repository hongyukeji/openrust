use std::{
    fmt,
    hash::{Hash, Hasher},
    iter::Sum,
    ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign},
    str::FromStr,
};

use bigdecimal::{BigDecimal, RoundingMode, ToPrimitive as _, Zero as _};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// 解析十进制时允许的最大绝对指数。
pub const MAX_DECIMAL_EXPONENT: i64 = 1_000;
/// 解析十进制时允许的最大有效字面量位数。
pub const MAX_DECIMAL_DIGITS: usize = 1_024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParseDecimalError(&'static str);

impl fmt::Display for ParseDecimalError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl std::error::Error for ParseDecimalError {}

const INVALID: ParseDecimalError = ParseDecimalError("无效的十进制数");
const EXPONENT: ParseDecimalError = ParseDecimalError("十进制指数超出允许范围");
const DIGITS: ParseDecimalError = ParseDecimalError("十进制数的位数超出允许范围");
const FINITE: ParseDecimalError = ParseDecimalError("十进制数需要有限值");

/// 核对十进制拼写和解析上限，之后才能构造任意精度的值。
pub fn validate_decimal_text(text: &str) -> Result<(), ParseDecimalError> {
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let mantissa = if let Some((mantissa, exponent)) = unsigned.split_once(['e', 'E']) {
        let digits = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(INVALID);
        }
        if !exponent.parse::<i64>().is_ok_and(|exponent| {
            (-MAX_DECIMAL_EXPONENT..=MAX_DECIMAL_EXPONENT).contains(&exponent)
        }) {
            return Err(EXPONENT);
        }
        mantissa
    } else {
        unsigned
    };
    let (integer, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = integer.len() + fraction.len();
    if digits == 0 {
        return Err(INVALID);
    }
    if !integer
        .bytes()
        .chain(fraction.bytes())
        .all(|byte| byte.is_ascii_digit())
    {
        return Err(INVALID);
    }
    if digits > MAX_DECIMAL_DIGITS {
        return Err(DIGITS);
    }
    Ok(())
}

/// 保留十进制精度的数值。序列化时使用字符串保留精度和小数位。
#[derive(Clone, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct Decimal(BigDecimal);

impl Decimal {
    pub(crate) fn from_bigdecimal(value: BigDecimal) -> Self {
        Self(value)
    }

    /// 按最接近的值舍入，刚好居中时取末位偶数。
    #[must_use]
    pub fn round(&self, digits: i64) -> Self {
        Self(self.0.with_scale_round(digits, RoundingMode::HalfEven))
    }

    #[must_use]
    pub fn with_scale(&self, scale: i64) -> Self {
        Self(self.0.with_scale(scale))
    }

    #[must_use]
    pub fn abs(&self) -> Self {
        Self(self.0.abs())
    }

    #[must_use]
    pub fn normalized(&self) -> Self {
        Self(self.0.normalized())
    }

    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.0.is_zero()
    }

    #[must_use]
    pub fn is_integer(&self) -> bool {
        self.0.is_integer()
    }

    #[must_use]
    pub fn fractional_digit_count(&self) -> i64 {
        self.0.fractional_digit_count()
    }

    #[must_use]
    pub fn to_i64(&self) -> Option<i64> {
        self.0.to_i64()
    }

    #[must_use]
    pub fn to_f64(&self) -> Option<f64> {
        self.0.to_f64().filter(|number| number.is_finite())
    }
}

impl Hash for Decimal {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let (coefficient, scale) = self.0.as_bigint_and_scale();
        if coefficient.is_zero() {
            0_u8.hash(state);
            return;
        }
        // 相等的十进制值使用相同的尾零和刻度处理，无需扩展巨大指数。
        let (sign, digits) = coefficient.to_radix_be(10);
        let zeros = digits.iter().rev().take_while(|&&digit| digit == 0).count();
        sign.hash(state);
        digits[..digits.len() - zeros].hash(state);
        (i128::from(scale) - zeros as i128).hash(state);
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let scale = self.fractional_digit_count();
        let digits = u128::from(self.0.digits());
        let plain_digits = if scale <= 0 {
            digits + u128::from(scale.unsigned_abs())
        } else {
            digits.max(u128::from(scale.unsigned_abs()) + 1)
        };
        // 仅在普通十进制文本能按公开输入上限读回时展开指数。
        if formatter.precision().is_some()
            || (self.is_zero() && scale <= 0)
            || plain_digits > MAX_DECIMAL_DIGITS as u128
        {
            return self.0.fmt(formatter);
        }
        let plain = self.0.to_plain_string();
        match plain.strip_prefix('-') {
            Some(digits) => formatter.pad_integral(false, "", digits),
            None => formatter.pad_integral(true, "", &plain),
        }
    }
}

impl FromStr for Decimal {
    type Err = ParseDecimalError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        validate_decimal_text(text)?;
        text.parse().map(Self).map_err(|_| INVALID)
    }
}

impl From<Decimal> for BigDecimal {
    fn from(value: Decimal) -> Self {
        value.0
    }
}

impl Serialize for Decimal {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Decimal {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct DecimalVisitor<const RAW_JSON: bool>;

        impl<'de, const RAW_JSON: bool> de::Visitor<'de> for DecimalVisitor<RAW_JSON> {
            type Value = Decimal;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("十进制字符串或数字")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                value.parse().map_err(E::custom)
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
                Ok(value.into())
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
                Ok(value.into())
            }

            fn visit_i128<E: de::Error>(self, value: i128) -> Result<Self::Value, E> {
                Ok(value.into())
            }

            fn visit_u128<E: de::Error>(self, value: u128) -> Result<Self::Value, E> {
                Ok(value.into())
            }

            fn visit_f32<E: de::Error>(self, value: f32) -> Result<Self::Value, E> {
                Decimal::try_from(value).map_err(E::custom)
            }

            fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
                Decimal::try_from(value).map_err(E::custom)
            }

            fn visit_newtype_struct<D: Deserializer<'de>>(
                self,
                deserializer: D,
            ) -> Result<Self::Value, D::Error> {
                deserializer.deserialize_any(DecimalVisitor::<false>)
            }

            fn visit_map<A: de::MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                if !RAW_JSON {
                    return Err(de::Error::invalid_type(de::Unexpected::Map, &self));
                }
                let raw = Box::<serde_json::value::RawValue>::deserialize(
                    de::value::MapAccessDeserializer::new(map),
                )?;
                let text = raw.get().trim();
                if text.starts_with('"') {
                    let value: String = serde_json::from_str(text).map_err(de::Error::custom)?;
                    return self.visit_str(&value);
                }
                if text.starts_with(|c: char| c == '-' || c.is_ascii_digit()) {
                    return self.visit_str(text);
                }
                Err(de::Error::custom("十进制值必须是数字或字符串"))
            }
        }

        // 与锁定版本 RawValue 的透明新类型约定一致，直接读取 JSON 数字原文。
        deserializer
            .deserialize_newtype_struct("$serde_json::private::RawValue", DecimalVisitor::<true>)
    }
}

macro_rules! integer_decimals {
    ($($type:ty),+ $(,)?) => {$(
        impl From<$type> for Decimal {
            fn from(value: $type) -> Self {
                Self(BigDecimal::from(value))
            }
        }
    )+};
}

integer_decimals!(i8, i16, i32, i64, i128, u8, u16, u32, u64, u128);

impl From<isize> for Decimal {
    fn from(value: isize) -> Self {
        Self::from(value as i64)
    }
}

impl From<usize> for Decimal {
    fn from(value: usize) -> Self {
        Self::from(value as u64)
    }
}

macro_rules! finite_decimals {
    ($($type:ty),+ $(,)?) => {$(
        impl TryFrom<$type> for Decimal {
            type Error = ParseDecimalError;

            fn try_from(value: $type) -> Result<Self, Self::Error> {
                if !value.is_finite() {
                    return Err(FINITE);
                }
                BigDecimal::try_from(value).map(Self).map_err(|_| INVALID)
            }
        }
    )+};
}

finite_decimals!(f32, f64);

macro_rules! decimal_operations {
    ($trait:ident, $operation:ident, $assignment:ident, $assign:ident, $operator:tt) => {
        impl $trait for Decimal {
            type Output = Decimal;
            fn $operation(self, other: Decimal) -> Decimal {
                Decimal(self.0 $operator other.0)
            }
        }
        impl $trait<&Decimal> for Decimal {
            type Output = Decimal;
            fn $operation(self, other: &Decimal) -> Decimal {
                Decimal(self.0 $operator &other.0)
            }
        }
        impl $trait<Decimal> for &Decimal {
            type Output = Decimal;
            fn $operation(self, other: Decimal) -> Decimal {
                Decimal(&self.0 $operator other.0)
            }
        }
        impl $trait<&Decimal> for &Decimal {
            type Output = Decimal;
            fn $operation(self, other: &Decimal) -> Decimal {
                Decimal(&self.0 $operator &other.0)
            }
        }
        impl $assignment<Decimal> for Decimal {
            fn $assign(&mut self, other: Decimal) {
                self.0 = &self.0 $operator other.0;
            }
        }
        impl $assignment<&Decimal> for Decimal {
            fn $assign(&mut self, other: &Decimal) {
                self.0 = &self.0 $operator &other.0;
            }
        }
    };
}

decimal_operations!(Add, add, AddAssign, add_assign, +);
decimal_operations!(Sub, sub, SubAssign, sub_assign, -);
decimal_operations!(Mul, mul, MulAssign, mul_assign, *);
decimal_operations!(Div, div, DivAssign, div_assign, /);

impl Neg for Decimal {
    type Output = Self;

    fn neg(self) -> Self {
        Self(-self.0)
    }
}

impl Neg for &Decimal {
    type Output = Decimal;

    fn neg(self) -> Decimal {
        Decimal(-&self.0)
    }
}

impl Sum for Decimal {
    fn sum<I: Iterator<Item = Self>>(values: I) -> Self {
        Self(values.map(|value| value.0).sum())
    }
}

impl<'a> Sum<&'a Decimal> for Decimal {
    fn sum<I: Iterator<Item = &'a Decimal>>(values: I) -> Self {
        Self(values.map(|value| &value.0).sum())
    }
}
