use indexmap::IndexMap;
use serde_json::Map;

use super::{__private::display_label, Data, Rule, RuleSet, ValidationResult, Value, path};

/// 按字段声明顺序组织规则。重复声明会在已有规则之后追加。
#[must_use]
#[derive(Default)]
pub struct Rules {
    base: RuleSet,
    additions: IndexMap<String, FieldRules>,
}

#[derive(Default)]
struct FieldRules {
    rules: Vec<Rule>,
    label: Option<String>,
}

/// 一个字段的一组规则，可用数组、迭代器或混合规则类型的元组声明。
pub trait IntoRules<Mode> {
    fn into_rules(self) -> impl Iterator<Item = Rule>;
}

#[doc(hidden)]
pub struct List;

#[doc(hidden)]
pub struct Tuple;

impl<I: IntoIterator<Item = R>, R: Into<Rule>> IntoRules<(List, R)> for I {
    fn into_rules(self) -> impl Iterator<Item = Rule> {
        self.into_iter().map(Into::into)
    }
}

macro_rules! rule_tuples {
    ($(($($ty:ident: $value:ident),+)),+ $(,)?) => {
        $(
            impl<$($ty: Into<Rule>),+> IntoRules<(Tuple, $($ty),+)> for ($($ty,)+) {
                fn into_rules(self) -> impl Iterator<Item = Rule> {
                    let ($($value,)+) = self;
                    [$($value.into()),+].into_iter()
                }
            }
        )+
    };
}

rule_tuples!(
    (A: a, B: b),
    (A: a, B: b, C: c),
    (A: a, B: b, C: c, D: d),
    (A: a, B: b, C: c, D: d, E: e),
    (A: a, B: b, C: c, D: d, E: e, F: f),
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g),
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g, H: h),
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g, H: h, I: i),
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g, H: h, I: i, J: j),
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g, H: h, I: i, J: j, K: k),
    (A: a, B: b, C: c, D: d, E: e, F: f, G: g, H: h, I: i, J: j, K: k, L: l),
);

impl Rules {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn field<M>(mut self, name: impl Into<String>, rules: impl IntoRules<M>) -> Self {
        let field = self.additions.entry(name.into()).or_default();
        field.rules.extend(
            rules
                .into_rules()
                .take(65_usize.saturating_sub(field.rules.len())),
        );
        self
    }

    pub fn label(mut self, name: impl Into<String>, label: impl Into<String>) -> Self {
        self.additions.entry(name.into()).or_default().label = Some(label.into());
        self
    }

    pub fn nullable(self, name: impl Into<String>) -> Self {
        self.field(name, [Rule::nullable()])
    }

    pub fn sometimes(self, name: impl Into<String>) -> Self {
        self.field(name, [Rule::sometimes()])
    }

    pub async fn validate(&self, input: &Map<String, Value>) -> ValidationResult<()> {
        let rules = self.base.merged(self.compile_additions()?)?;
        super::declared::validate_declared(
            Data::new(Value::Object(input.clone()))?,
            rules,
            "default",
        )
        .await
    }

    fn compile_additions(&self) -> ValidationResult<RuleSet> {
        let mut declarations = RuleSet::new();
        for (name, field) in &self.additions {
            path::parse(name)?;
            let mut rules = field.rules.clone();
            if let Some(label) = &field.label {
                rules.push(display_label(label));
            }
            if !rules.is_empty() {
                declarations = declarations.field(name, rules)?;
            }
        }
        Ok(declarations)
    }
}

impl From<RuleSet> for Rules {
    fn from(base: RuleSet) -> Self {
        Self {
            base,
            ..Self::default()
        }
    }
}

impl TryFrom<Rules> for RuleSet {
    type Error = super::ValidationError;

    fn try_from(rules: Rules) -> Result<Self, Self::Error> {
        if rules.additions.is_empty() {
            return Ok(rules.base);
        }
        rules.base.merged(rules.compile_additions()?)
    }
}
