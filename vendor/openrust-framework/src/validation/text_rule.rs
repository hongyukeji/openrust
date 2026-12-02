use std::sync::OnceLock;

use super::{Rule, Value, rule::Kind, scalar_rules::ScalarRule};

impl Rule {
    /// 接受 Unicode 字母和组合标记。
    pub fn alpha() -> Self {
        static RULE: OnceLock<Rule> = OnceLock::new();
        RULE.get_or_init(|| Self::parse("alpha").expect("固定字母规则"))
            .clone()
    }

    /// 接受 Unicode 字母、组合标记和数字。
    pub fn alpha_num() -> Self {
        static RULE: OnceLock<Rule> = OnceLock::new();
        RULE.get_or_init(|| Self::parse("alpha_num").expect("固定字母数字规则"))
            .clone()
    }

    /// 接受 Unicode 字母、组合标记、数字及连字符和下划线。
    pub fn alpha_dash() -> Self {
        static RULE: OnceLock<Rule> = OnceLock::new();
        RULE.get_or_init(|| Self::parse("alpha_dash").expect("固定标识符规则"))
            .clone()
    }

    /// 接受 ASCII 字符，包括控制字符。
    pub fn ascii() -> Self {
        Self::new(Kind::Scalar(ScalarRule::Ascii { all: true }))
    }

    pub fn lowercase() -> Self {
        Self::new(Kind::Scalar(ScalarRule::Case("lowercase")))
    }

    pub fn uppercase() -> Self {
        Self::new(Kind::Scalar(ScalarRule::Case("uppercase")))
    }

    pub fn starts_with(values: impl IntoIterator<Item = impl Into<String>>) -> Self {
        text_affix("starts_with", values)
    }

    pub fn ends_with(values: impl IntoIterator<Item = impl Into<String>>) -> Self {
        text_affix("ends_with", values)
    }

    pub fn doesnt_start_with(values: impl IntoIterator<Item = impl Into<String>>) -> Self {
        text_affix("doesnt_start_with", values)
    }

    pub fn doesnt_end_with(values: impl IntoIterator<Item = impl Into<String>>) -> Self {
        text_affix("doesnt_end_with", values)
    }

    pub fn digits(count: usize) -> Self {
        digit_rule("digits", Some(count), Some(count), vec![count])
    }

    pub fn digits_between(min: usize, max: usize) -> Self {
        digit_rule("digits_between", Some(min), Some(max), vec![min, max])
    }

    pub fn min_digits(min: usize) -> Self {
        digit_rule("min_digits", Some(min), None, vec![min])
    }

    pub fn max_digits(max: usize) -> Self {
        digit_rule("max_digits", None, Some(max), vec![max])
    }

    pub fn same(field: impl Into<String>) -> Self {
        Self::new(Kind::Relation {
            same: true,
            relative: true,
            fields: vec![field.into()],
        })
    }

    pub fn different(field: impl Into<String>) -> Self {
        Self::new(Kind::Relation {
            same: false,
            relative: true,
            fields: vec![field.into()],
        })
    }

    /// 拒绝与候选值类型和值一致的字段。
    pub fn not_one_of<T: Into<Value>>(values: impl IntoIterator<Item = T>) -> Self {
        super::typed_values::Choices::exact(values.into_iter().map(Into::into).collect(), true)
    }
}

fn text_affix(name: &'static str, values: impl IntoIterator<Item = impl Into<String>>) -> Rule {
    Rule::new(Kind::Scalar(ScalarRule::Affix {
        name,
        parameters: values.into_iter().map(Into::into).collect(),
    }))
}

fn digit_rule(
    name: &'static str,
    min: Option<usize>,
    max: Option<usize>,
    parameters: Vec<usize>,
) -> Rule {
    let bound =
        |length| bigdecimal::BigDecimal::from(u64::try_from(length).expect("位数可表示为 u64"));
    Rule::new(Kind::Scalar(ScalarRule::Digits {
        name,
        minimum: min.map(bound),
        maximum: max.map(bound),
        parameters: parameters.iter().map(ToString::to_string).collect(),
        decimal: None,
    }))
}
