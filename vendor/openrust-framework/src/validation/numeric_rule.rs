use std::{borrow::Cow, cmp::Ordering, fmt};

use bigdecimal::BigDecimal;

use super::{Rule, RuleFailure, Value, rule::Kind, standard_rules};

/// 数值规则的阈值。整数保留全部精度，浮点数使用其十进制表示。
#[derive(Clone, Debug)]
pub struct Number {
    text: String,
    decimal: Option<BigDecimal>,
}

impl Number {
    fn from_text(text: String) -> Self {
        let decimal = parse(&text);
        Self { text, decimal }
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl From<BigDecimal> for Number {
    fn from(value: BigDecimal) -> Self {
        let text = value.to_string();
        let decimal = standard_rules::check_numeric_exponent(&text)
            .is_ok()
            .then_some(value);
        Self { text, decimal }
    }
}

macro_rules! from_native_number {
    ($($kind:ty),+ $(,)?) => {$(
        impl From<$kind> for Number {
            fn from(value: $kind) -> Self {
                Self::from_text(value.to_string())
            }
        }
    )+};
}

from_native_number!(
    i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, f32, f64
);

// 旧调用方可继续传入能转换为 BigDecimal 的类型。原生 Number 和浮点阈值
// 走不同的转换分支，避免为非有限数构造伪造的十进制值。
#[doc(hidden)]
pub trait IntoRuleNumber<Mode> {
    fn into_rule_number(self) -> Number;
}

#[doc(hidden)]
pub struct DecimalBound;

#[doc(hidden)]
pub struct NativeBound;

impl<T: Into<BigDecimal>> IntoRuleNumber<DecimalBound> for T {
    fn into_rule_number(self) -> Number {
        self.into().into()
    }
}

macro_rules! native_bounds {
    ($($kind:ty),+ $(,)?) => {$(
        impl IntoRuleNumber<NativeBound> for $kind {
            fn into_rule_number(self) -> Number {
                self.into()
            }
        }
    )+};
}

native_bounds!(Number, f32, f64, usize, isize);

impl Rule {
    /// 验证不小于下限的数值。
    pub fn min_value<Mode>(bound: impl IntoRuleNumber<Mode>) -> Self {
        Self::new(Kind::NumericRule(NumericRule::Minimum(
            bound.into_rule_number(),
        )))
    }

    /// 验证不大于上限的数值。
    pub fn max_value<Mode>(bound: impl IntoRuleNumber<Mode>) -> Self {
        Self::new(Kind::NumericRule(NumericRule::Maximum(
            bound.into_rule_number(),
        )))
    }

    /// 验证闭区间内的数值，支持精确整数和十进制比较。
    pub fn between(min: impl Into<Number>, max: impl Into<Number>) -> Self {
        Self::new(Kind::NumericRule(NumericRule::Between(
            min.into(),
            max.into(),
        )))
    }

    pub fn gt(field: impl Into<String>) -> Self {
        numeric_comparison(Comparison::Gt, field)
    }

    pub fn gte(field: impl Into<String>) -> Self {
        numeric_comparison(Comparison::Gte, field)
    }

    pub fn lt(field: impl Into<String>) -> Self {
        numeric_comparison(Comparison::Lt, field)
    }

    pub fn lte(field: impl Into<String>) -> Self {
        numeric_comparison(Comparison::Lte, field)
    }

    pub fn decimal(places: usize) -> Self {
        Self::new(Kind::NumericRule(NumericRule::Decimal(places, None)))
    }

    pub fn decimal_between(min: usize, max: usize) -> Self {
        Self::new(Kind::NumericRule(NumericRule::Decimal(min, Some(max))))
    }

    pub fn multiple_of(divisor: impl Into<Number>) -> Self {
        Self::new(Kind::NumericRule(NumericRule::MultipleOf(divisor.into())))
    }
}

#[derive(Clone)]
pub(super) enum NumericRule {
    Minimum(Number),
    Maximum(Number),
    Between(Number, Number),
    Compare(Comparison, String),
    Decimal(usize, Option<usize>),
    MultipleOf(Number),
}

#[derive(Clone, Copy)]
pub(super) enum Comparison {
    Gt,
    Gte,
    Lt,
    Lte,
}

impl Comparison {
    const fn name(self) -> &'static str {
        match self {
            Self::Gt => "gt",
            Self::Gte => "gte",
            Self::Lt => "lt",
            Self::Lte => "lte",
        }
    }

    const fn passes(self, order: Ordering) -> bool {
        match self {
            Self::Gt => order.is_gt(),
            Self::Gte => order.is_ge(),
            Self::Lt => order.is_lt(),
            Self::Lte => order.is_le(),
        }
    }
}

fn numeric_comparison(comparison: Comparison, field: impl Into<String>) -> Rule {
    Rule::new(Kind::NumericRule(NumericRule::Compare(
        comparison,
        field.into(),
    )))
}

pub(super) fn number(value: &Value) -> Option<BigDecimal> {
    let raw = number_text(value)?;
    parse(&raw)
}

fn parse(raw: &str) -> Option<BigDecimal> {
    standard_rules::check_numeric_exponent(raw).ok()?;
    if raw.contains('_') {
        return None;
    }
    raw.parse().ok()
}

fn number_text(value: &Value) -> Option<Cow<'_, str>> {
    match value {
        Value::String(text) => Some(Cow::Borrowed(text.trim())),
        Value::Number(number) => Some(Cow::Owned(number.to_string())),
        _ => None,
    }
}

fn written_places(value: &Value) -> Option<usize> {
    let raw = number_text(value)?;
    let unsigned = raw.strip_prefix(['+', '-']).unwrap_or(&raw);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    whole
        .bytes()
        .chain(fraction.bytes())
        .all(|byte| byte.is_ascii_digit())
        .then_some(fraction.len())
}

impl NumericRule {
    pub(super) fn failure(
        &self,
        value: &Value,
        other: Option<&Value>,
        other_label: &str,
    ) -> Option<RuleFailure> {
        match self {
            Self::Minimum(bound) | Self::Maximum(bound) => {
                let Some(value) = number(value) else {
                    return Some(RuleFailure::new("validation.numeric"));
                };
                let minimum = matches!(self, Self::Minimum(_));
                let valid = bound.decimal.as_ref().is_some_and(|bound| {
                    if minimum {
                        value >= *bound
                    } else {
                        value <= *bound
                    }
                });
                let (name, parameter) = if minimum {
                    ("validation.min.numeric", "min")
                } else {
                    ("validation.max.numeric", "max")
                };
                (!valid).then(|| failure(name, [(parameter, bound.to_string())]))
            }
            Self::Between(min, max) => {
                let Some(value) = number(value) else {
                    return Some(RuleFailure::new("validation.numeric"));
                };
                let valid = min
                    .decimal
                    .as_ref()
                    .zip(max.decimal.as_ref())
                    .is_some_and(|(min, max)| value >= *min && value <= *max);
                (!valid).then(|| {
                    failure(
                        "validation.between.numeric",
                        [("min", min.to_string()), ("max", max.to_string())],
                    )
                })
            }
            Self::Compare(operator, _) => {
                let Some(value) = number(value) else {
                    return Some(RuleFailure::new("validation.numeric"));
                };
                let compared = other.and_then(number);
                let valid = compared
                    .as_ref()
                    .is_some_and(|other| operator.passes(value.cmp(other)));
                (!valid).then(|| {
                    let display = if compared.is_some() {
                        other
                            .and_then(number_text)
                            .map_or_else(|| other_label.to_owned(), Cow::into_owned)
                    } else {
                        other_label.to_owned()
                    };
                    let name = format!("validation.{}.numeric", operator.name());
                    failure(
                        name,
                        [("value", display), ("other", other_label.to_owned())],
                    )
                })
            }
            Self::Decimal(min, max) => {
                let valid = written_places(value)
                    .is_some_and(|places| (*min..=max.unwrap_or(*min)).contains(&places));
                (!valid).then(|| {
                    failure(
                        "validation.decimal",
                        [(
                            "decimal",
                            max.map_or_else(|| min.to_string(), |max| format!("{min}-{max}")),
                        )],
                    )
                })
            }
            Self::MultipleOf(divisor) => {
                let valid = number(value)
                    .zip(divisor.decimal.as_ref())
                    .is_some_and(|(number, divisor)| *divisor != 0 && number % divisor == 0);
                (!valid)
                    .then(|| failure("validation.multiple_of", [("value", divisor.to_string())]))
            }
        }
    }
}

fn failure<const N: usize>(
    message: impl Into<String>,
    replacements: [(&str, String); N],
) -> RuleFailure {
    let mut failure = RuleFailure::new(message);
    failure
        .replacements
        .extend(replacements.map(|(name, value)| (name.to_owned(), value)));
    failure
}
