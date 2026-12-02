use indexmap::IndexMap;
use serde_json::Map;

use super::{
    __private::display_label, Data, Rule, RuleFailure, RuleSet, Validate, ValidationError,
    ValidationResult, Value, path, rule::Kind,
};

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
    invalid: Option<String>,
    aliases: Vec<String>,
    children: Option<Children>,
    item_rules: Vec<Rule>,
    has_each_values: bool,
    item_label: Option<String>,
    item_invalid: Option<String>,
    keyed: bool,
    nullable_items: bool,
}

type ChildRules = fn() -> ValidationResult<RuleSet>;

#[derive(Clone, Copy)]
enum Children {
    Object(ChildRules),
    Each(ChildRules),
}

#[derive(Clone, Copy)]
pub(super) enum Shape {
    Object,
    List,
}

impl Shape {
    fn accepts(self, value: &Value) -> bool {
        match self {
            Self::Object => value.is_object(),
            Self::List => {
                value.is_array()
                    || value.as_object().is_some_and(|fields| {
                        fields.keys().all(|key| {
                            key.parse::<usize>()
                                .is_ok_and(|index| index.to_string() == *key)
                        })
                    })
            }
        }
    }

    fn rule(self, invalid: Option<&str>) -> Rule {
        Rule::new(Kind::DeclaredShape(self, invalid.map(std::sync::Arc::from)))
    }

    pub(super) fn failure(
        self,
        value: Option<&Value>,
        nullable: bool,
        invalid: Option<&str>,
    ) -> Option<RuleFailure> {
        let value = value?;
        if value.is_null() {
            return (!nullable).then(|| RuleFailure::new("validation.required"));
        }
        (!self.accepts(value)).then(|| {
            let mut failure = RuleFailure::new(invalid.unwrap_or("validation.array"));
            failure.translated = invalid.is_some();
            failure
        })
    }
}

impl FieldRules {
    fn child_rules(&self) -> ValidationResult<Vec<Rule>> {
        if let Some(Children::Object(rules)) = self.children {
            if self.nullable_items || self.item_label.is_some() || self.item_invalid.is_some() {
                return Err(ValidationError::InvalidRule);
            }
            return Ok(vec![
                Shape::Object.rule(self.invalid.as_deref()),
                object_rules(rules),
            ]);
        }
        let item_schema = match self.children {
            Some(Children::Each(schema)) => Some(schema),
            _ => None,
        };
        if !self.has_each_values && item_schema.is_none() {
            if self.nullable_items || self.item_label.is_some() || self.item_invalid.is_some() {
                return Err(ValidationError::InvalidRule);
            }
            return Ok(Vec::new());
        }
        let mut rules = self.item_rules.clone();
        if self.nullable_items {
            rules.push(Rule::nullable());
        }
        if let Some(label) = &self.item_label {
            rules.push(display_label(label));
        }
        if let Some(schema) = item_schema {
            rules.push(Shape::Object.rule(self.item_invalid.as_deref()));
            rules.push(object_rules(schema));
        }
        let shape = if self.keyed {
            Shape::Object
        } else {
            Shape::List
        };
        if rules.is_empty() {
            return Ok(vec![shape.rule(self.invalid.as_deref())]);
        }
        include_descendants_in_bail(&mut rules);
        let each = Rule::for_each_context(move |context| {
            // ForEach 在验证前编译，集合形状不符时不展开子规则。
            if lookup_shape(context, shape)? {
                RuleSet::new().field("*", rules.clone())
            } else {
                Ok(RuleSet::new())
            }
        });
        Ok(vec![shape.rule(self.invalid.as_deref()), each.into()])
    }
}

fn object_rules(rules: ChildRules) -> Rule {
    Rule::for_each_context(move |context| {
        if lookup_shape(context, Shape::Object)? {
            rules()
        } else {
            Ok(RuleSet::new())
        }
    })
    .into()
}

fn lookup_shape(context: &super::NestedRuleContext<'_>, shape: Shape) -> ValidationResult<bool> {
    Ok(context
        .data
        .attributes(context.attribute)?
        .into_iter()
        .next()
        .and_then(|(_, value)| value)
        .is_some_and(|value| shape.accepts(value)))
}

fn include_descendants_in_bail(rules: &mut [Rule]) {
    for rule in rules {
        if matches!(rule.0, Kind::Bail) {
            rule.0 = Kind::DeclaredBail;
        }
    }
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

    pub fn alias(mut self, name: impl Into<String>, alias: impl Into<String>) -> Self {
        self.additions
            .entry(name.into())
            .or_default()
            .aliases
            .push(alias.into());
        self
    }

    /// 为对象或集合的形状错误指定消息。
    pub fn invalid(mut self, name: impl Into<String>, message: impl Into<String>) -> Self {
        self.additions.entry(name.into()).or_default().invalid = Some(message.into());
        self
    }

    /// 为集合中的对象项指定形状错误消息。
    pub fn item_invalid(mut self, name: impl Into<String>, message: impl Into<String>) -> Self {
        self.additions.entry(name.into()).or_default().item_invalid = Some(message.into());
        self
    }

    pub fn nullable(self, name: impl Into<String>) -> Self {
        self.field(name, [Rule::nullable()])
    }

    pub fn sometimes(self, name: impl Into<String>) -> Self {
        self.field(name, [Rule::sometimes()])
    }

    pub fn nested<T: Validate + ?Sized>(mut self, name: impl Into<String>) -> Self {
        let field = self.additions.entry(name.into()).or_default();
        field.children = Some(Children::Object(T::declared_rules));
        field.item_rules.clear();
        field.has_each_values = false;
        self
    }

    pub fn each<T: Validate + ?Sized>(mut self, name: impl Into<String>) -> Self {
        self.additions.entry(name.into()).or_default().children =
            Some(Children::Each(T::declared_rules));
        self
    }

    pub fn each_value<M>(mut self, name: impl Into<String>, rules: impl IntoRules<M>) -> Self {
        let field = self.additions.entry(name.into()).or_default();
        if matches!(field.children, Some(Children::Object(_))) {
            field.children = None;
        }
        field.has_each_values = true;
        field.item_rules.extend(
            rules
                .into_rules()
                .take(65_usize.saturating_sub(field.item_rules.len())),
        );
        self
    }

    pub fn keyed(mut self, name: impl Into<String>) -> Self {
        self.additions.entry(name.into()).or_default().keyed = true;
        self
    }

    pub fn nullable_items(mut self, name: impl Into<String>) -> Self {
        self.additions
            .entry(name.into())
            .or_default()
            .nullable_items = true;
        self
    }

    pub fn item_label(mut self, name: impl Into<String>, label: impl Into<String>) -> Self {
        self.additions.entry(name.into()).or_default().item_label = Some(label.into());
        self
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
            let segments = path::parse(name)?;
            if !field.aliases.is_empty() {
                if segments
                    .iter()
                    .any(|segment| matches!(segment, path::Segment::Any))
                {
                    return Err(ValidationError::InvalidPath);
                }
                declarations
                    .aliases
                    .push((name.clone(), field.aliases.clone()));
            }
            let mut rules = field.rules.clone();
            rules.extend(field.child_rules()?);
            include_descendants_in_bail(&mut rules);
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
