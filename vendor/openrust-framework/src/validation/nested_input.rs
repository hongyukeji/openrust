use std::{
    collections::{BTreeMap, HashMap},
    marker::PhantomData,
};

use indexmap::IndexMap;
use serde::Serialize;

use super::{
    __private::{InputAliases, InputPresentation, InputProbe, ProjectedUploads, SecretPaths},
    Rule, RuleSet, Sometimes, ValidationResult, Value,
};

/// 供派生结构体和容器提供子字段规则及投影。
pub trait NestedInput {
    const HAS_CHILD_RULES: bool = true;
    const NULLABLE_ITEM: bool = false;
    fn field_rule() -> Option<Rule>
    where
        Self: Sized,
    {
        Self::HAS_CHILD_RULES.then(nested_rule::<Self>)
    }
    fn accepts_upload(_path: &[String]) -> bool {
        false
    }
    fn accepts_decimal(_path: &[String]) -> bool {
        false
    }
    fn project_uploads(&self, _files: &mut ProjectedUploads) -> Option<Value> {
        None
    }
    fn inspect_secrets(_value: Option<&Value>, _paths: &mut SecretPaths) {}

    fn nested_rules() -> ValidationResult<RuleSet>;
    fn nested_value(&self) -> ValidationResult<Option<Value>>;
    fn nested_presentation(_path: &[String]) -> Option<InputPresentation> {
        None
    }
    fn inspect_nested(_value: &Value, _probe: &mut InputProbe) {}
    fn normalize_nested_aliases(_value: &mut Value, _aliases: &mut InputAliases) {}
}

pub fn nested_rule<T: NestedInput>() -> Rule {
    collection_rule(T::nested_rules as fn() -> ValidationResult<RuleSet>)
}

pub fn declared_bail() -> Rule {
    Rule::new(super::rule::Kind::DeclaredBail)
}

pub fn each_rule(rules: Vec<Rule>) -> Rule {
    collection_rule(move || RuleSet::new().field("*", rules.clone()))
}

fn collection_rule(rules: impl Fn() -> ValidationResult<RuleSet> + Send + Sync + 'static) -> Rule {
    Rule::for_each_context(move |context| {
        // 声明规则使用原输入的实际路径。旧 ForEach 仍保留其字面键与扁平作用域。
        let value = context
            .data
            .attributes(context.attribute)?
            .into_iter()
            .next()
            .and_then(|(_, value)| value);
        if value.is_some_and(|value| value.is_object() || value.is_array()) {
            rules()
        } else {
            Ok(RuleSet::new())
        }
    })
    .into()
}

impl<T: NestedInput> NestedInput for Option<T> {
    const NULLABLE_ITEM: bool = true;
    fn accepts_decimal(path: &[String]) -> bool {
        T::accepts_decimal(path)
    }

    fn project_uploads(&self, files: &mut ProjectedUploads) -> Option<Value> {
        self.as_ref().and_then(|value| value.project_uploads(files))
    }

    fn field_rule() -> Option<Rule> {
        T::field_rule()
    }
    fn accepts_upload(path: &[String]) -> bool {
        T::accepts_upload(path)
    }
    fn inspect_secrets(value: Option<&Value>, paths: &mut SecretPaths) {
        T::inspect_secrets(value, paths);
    }

    fn normalize_nested_aliases(value: &mut Value, aliases: &mut InputAliases) {
        T::normalize_nested_aliases(value, aliases);
    }
    fn inspect_nested(value: &Value, probe: &mut InputProbe) {
        T::inspect_nested(value, probe);
    }
    const HAS_CHILD_RULES: bool = T::HAS_CHILD_RULES;
    fn nested_rules() -> ValidationResult<RuleSet> {
        T::nested_rules()
    }

    fn nested_value(&self) -> ValidationResult<Option<Value>> {
        match self {
            Some(value) => value.nested_value(),
            None => Ok(Some(Value::Null)),
        }
    }

    fn nested_presentation(path: &[String]) -> Option<InputPresentation> {
        T::nested_presentation(path)
    }
}

impl<T: NestedInput> NestedInput for Sometimes<T> {
    const NULLABLE_ITEM: bool = T::NULLABLE_ITEM;
    fn accepts_decimal(path: &[String]) -> bool {
        T::accepts_decimal(path)
    }

    fn project_uploads(&self, files: &mut ProjectedUploads) -> Option<Value> {
        self.present()
            .and_then(|value| value.project_uploads(files))
    }

    fn field_rule() -> Option<Rule> {
        T::field_rule()
    }
    fn accepts_upload(path: &[String]) -> bool {
        T::accepts_upload(path)
    }
    fn inspect_secrets(value: Option<&Value>, paths: &mut SecretPaths) {
        T::inspect_secrets(value, paths);
    }

    fn normalize_nested_aliases(value: &mut Value, aliases: &mut InputAliases) {
        T::normalize_nested_aliases(value, aliases);
    }
    fn inspect_nested(value: &Value, probe: &mut InputProbe) {
        T::inspect_nested(value, probe);
    }
    const HAS_CHILD_RULES: bool = T::HAS_CHILD_RULES;
    fn nested_rules() -> ValidationResult<RuleSet> {
        T::nested_rules()
    }

    fn nested_value(&self) -> ValidationResult<Option<Value>> {
        self.present().map_or(Ok(None), NestedInput::nested_value)
    }

    fn nested_presentation(path: &[String]) -> Option<InputPresentation> {
        T::nested_presentation(path)
    }
}

impl<T: NestedInput> NestedInput for Box<T> {
    const NULLABLE_ITEM: bool = T::NULLABLE_ITEM;
    fn accepts_decimal(path: &[String]) -> bool {
        T::accepts_decimal(path)
    }

    fn project_uploads(&self, files: &mut ProjectedUploads) -> Option<Value> {
        self.as_ref().project_uploads(files)
    }

    fn field_rule() -> Option<Rule> {
        T::field_rule()
    }
    fn accepts_upload(path: &[String]) -> bool {
        T::accepts_upload(path)
    }
    fn inspect_secrets(value: Option<&Value>, paths: &mut SecretPaths) {
        T::inspect_secrets(value, paths);
    }

    fn normalize_nested_aliases(value: &mut Value, aliases: &mut InputAliases) {
        T::normalize_nested_aliases(value, aliases);
    }
    fn inspect_nested(value: &Value, probe: &mut InputProbe) {
        T::inspect_nested(value, probe);
    }
    const HAS_CHILD_RULES: bool = T::HAS_CHILD_RULES;
    fn nested_rules() -> ValidationResult<RuleSet> {
        T::nested_rules()
    }

    fn nested_value(&self) -> ValidationResult<Option<Value>> {
        self.as_ref().nested_value()
    }

    fn nested_presentation(path: &[String]) -> Option<InputPresentation> {
        T::nested_presentation(path)
    }
}

fn item_rules<T: NestedInput>() -> ValidationResult<RuleSet> {
    let Some(rule) = T::field_rule() else {
        return Ok(RuleSet::new());
    };
    RuleSet::new().field(
        "*",
        T::NULLABLE_ITEM
            .then(Rule::nullable)
            .into_iter()
            .chain([rule]),
    )
}

impl<T: NestedInput> NestedInput for Vec<T> {
    fn accepts_decimal(path: &[String]) -> bool {
        path.split_first()
            .is_some_and(|(_, rest)| T::accepts_decimal(rest))
    }

    fn project_uploads(&self, files: &mut ProjectedUploads) -> Option<Value> {
        let mut indices = Vec::new();
        for (index, value) in self.iter().enumerate() {
            if let Some(file) = value.project_uploads(files) {
                indices.resize(index, Value::Null);
                indices.push(file);
            }
        }
        (!indices.is_empty()).then_some(Value::Array(indices))
    }

    fn accepts_upload(path: &[String]) -> bool {
        path.split_first()
            .is_some_and(|(_, rest)| T::accepts_upload(rest))
    }
    fn inspect_secrets(value: Option<&Value>, paths: &mut SecretPaths) {
        paths.each(value, T::inspect_secrets);
    }

    fn normalize_nested_aliases(value: &mut Value, aliases: &mut InputAliases) {
        aliases.sequence(value, T::normalize_nested_aliases);
    }
    fn inspect_nested(value: &Value, probe: &mut InputProbe) {
        probe.sequence(value, T::inspect_nested);
    }
    const HAS_CHILD_RULES: bool = T::HAS_CHILD_RULES;
    fn nested_rules() -> ValidationResult<RuleSet> {
        item_rules::<T>()
    }

    fn nested_value(&self) -> ValidationResult<Option<Value>> {
        let values = self
            .iter()
            .map(|value| value.nested_value().map(Option::unwrap_or_default))
            .collect::<ValidationResult<_>>()?;
        Ok(Some(Value::Array(values)))
    }

    fn nested_presentation(path: &[String]) -> Option<InputPresentation> {
        T::nested_presentation(path.split_first()?.1)
    }
}

macro_rules! nested_map_values {
    ($(($map:ident $(, $hasher:ident)?)),+ $(,)?) => {$(
        impl<T: NestedInput $(, $hasher)?> NestedInput for $map<String, T $(, $hasher)?> {
            fn accepts_decimal(path: &[String]) -> bool {
                path.split_first().is_some_and(|(_, rest)| T::accepts_decimal(rest))
            }

            fn project_uploads(&self, files: &mut ProjectedUploads) -> Option<Value> {
                let indices: serde_json::Map<String, Value> = self
                    .iter()
                    .filter_map(|(key, value)| {
                        value.project_uploads(files).map(|index| (key.clone(), index))
                    })
                    .collect();
                (!indices.is_empty()).then_some(Value::Object(indices))
            }

            fn accepts_upload(path: &[String]) -> bool {
                path.split_first().is_some_and(|(_, rest)| T::accepts_upload(rest))
            }

            fn inspect_secrets(value: Option<&Value>, paths: &mut SecretPaths) {
                paths.each(value, T::inspect_secrets);
            }

            fn normalize_nested_aliases(value: &mut Value, aliases: &mut InputAliases) {
                aliases.map(value, T::normalize_nested_aliases);
            }
            fn inspect_nested(value: &Value, probe: &mut InputProbe) {
                probe.map(value, T::inspect_nested);
            }
            const HAS_CHILD_RULES: bool = T::HAS_CHILD_RULES;
            fn nested_rules() -> ValidationResult<RuleSet> {
                item_rules::<T>()
            }

            fn nested_value(&self) -> ValidationResult<Option<Value>> {
                let values = self.iter()
                    .map(|(key, value)| value.nested_value().map(|value| (key.clone(), value.unwrap_or_default())))
                    .collect::<ValidationResult<_>>()?;
                Ok(Some(Value::Object(values)))
            }

            fn nested_presentation(path: &[String]) -> Option<InputPresentation> {
                T::nested_presentation(path.split_first()?.1)
            }
        }
    )+};
}

nested_map_values!((BTreeMap), (HashMap, S), (IndexMap, S));

macro_rules! scalar_format {
    ($($ty:ty => $rule:expr),+ $(,)?) => {$(
        impl NestedInput for $ty {
            fn field_rule() -> Option<Rule> {
                Some($rule)
            }

            fn nested_rules() -> ValidationResult<RuleSet> {
                Ok(RuleSet::new())
            }

            fn nested_value(&self) -> ValidationResult<Option<Value>> {
                Ok(Some(Value::String(self.to_string())))
            }
        }
    )+};
}

scalar_format!(
    jiff::civil::Date => Rule::calendar_date(),
    jiff::Timestamp => Rule::datetime(),
    std::net::IpAddr => Rule::parse("ip").expect("固定 IP 规则"),
    std::net::Ipv4Addr => Rule::ipv4(),
    std::net::Ipv6Addr => Rule::ipv6(),
    uuid::Uuid => Rule::uuid_version(None),
    ulid::Ulid => Rule::ulid(),
);

impl NestedInput for crate::numeric::Decimal {
    const HAS_CHILD_RULES: bool = false;

    fn accepts_decimal(path: &[String]) -> bool {
        path.is_empty()
    }

    fn nested_rules() -> ValidationResult<RuleSet> {
        Ok(RuleSet::new())
    }

    fn nested_value(&self) -> ValidationResult<Option<Value>> {
        Ok(Some(Value::String(self.to_string())))
    }
}

impl NestedInput for crate::http::UploadedFile {
    fn project_uploads(&self, files: &mut ProjectedUploads) -> Option<Value> {
        Some(files.push(self))
    }

    fn accepts_upload(path: &[String]) -> bool {
        path.is_empty()
    }

    fn field_rule() -> Option<Rule> {
        Some(Rule::uploaded_file())
    }

    fn nested_rules() -> ValidationResult<RuleSet> {
        Ok(RuleSet::new())
    }

    fn nested_value(&self) -> ValidationResult<Option<Value>> {
        Ok(Some(Value::Null))
    }
}

impl NestedInput for crate::hash::Password {
    fn field_rule() -> Option<Rule> {
        Some(Rule::password_bytes())
    }

    fn inspect_secrets(_: Option<&Value>, paths: &mut SecretPaths) {
        paths.mark_password();
    }

    fn nested_rules() -> ValidationResult<RuleSet> {
        Ok(RuleSet::new())
    }

    fn nested_value(&self) -> ValidationResult<Option<Value>> {
        Ok(Some(Value::String(self.as_str().to_owned())))
    }
}

pub struct FieldInput<T>(PhantomData<fn() -> T>);

impl<T> FieldInput<T> {
    pub const NEW: Self = Self(PhantomData);
}

/// 派生宏优先使用具备子字段规则的类型。
pub trait StructuredField<T> {
    fn child_rule(&self) -> Option<Rule>;
    fn field_value(&self, value: &T) -> ValidationResult<Option<Value>>;
    fn child_presentation(&self, path: &[String]) -> Option<InputPresentation>;
    fn project_child_uploads(&self, _value: &T, _files: &mut ProjectedUploads) -> Option<Value> {
        None
    }
}

impl<T: NestedInput> StructuredField<T> for FieldInput<T> {
    fn child_rule(&self) -> Option<Rule> {
        T::field_rule()
    }

    fn field_value(&self, value: &T) -> ValidationResult<Option<Value>> {
        value.nested_value()
    }

    fn project_child_uploads(&self, value: &T, files: &mut ProjectedUploads) -> Option<Value> {
        value.project_uploads(files)
    }

    fn child_presentation(&self, path: &[String]) -> Option<InputPresentation> {
        T::nested_presentation(path)
    }
}

/// 普通可序列化字段继续使用既有投影。
pub trait ScalarField<T> {
    fn child_rule(&self) -> Option<Rule>;
    fn field_value(&self, value: &T) -> ValidationResult<Option<Value>>;
    fn child_presentation(&self, path: &[String]) -> Option<InputPresentation>;
    fn project_child_uploads(&self, _value: &T, _files: &mut ProjectedUploads) -> Option<Value> {
        None
    }
}

impl<T: Serialize> ScalarField<T> for &FieldInput<T> {
    fn child_rule(&self) -> Option<Rule> {
        None
    }

    fn field_value(&self, value: &T) -> ValidationResult<Option<Value>> {
        super::__private::field_value(value).map(Some)
    }

    fn child_presentation(&self, _: &[String]) -> Option<InputPresentation> {
        None
    }
}

pub trait InspectChildren {
    fn accepts_child_decimal(&self, _path: &[String]) -> bool {
        false
    }
    fn accepts_child_upload(&self, _path: &[String]) -> bool {
        false
    }
    fn inspect_children(&self, value: &Value, probe: &mut InputProbe);
    fn normalize_child_aliases(&self, value: &mut Value, aliases: &mut InputAliases);
    fn inspect_child_secrets(&self, _value: Option<&Value>, _paths: &mut SecretPaths) {}
}

impl<T: NestedInput> InspectChildren for FieldInput<T> {
    fn accepts_child_decimal(&self, path: &[String]) -> bool {
        T::accepts_decimal(path)
    }

    fn accepts_child_upload(&self, path: &[String]) -> bool {
        T::accepts_upload(path)
    }

    fn inspect_child_secrets(&self, value: Option<&Value>, paths: &mut SecretPaths) {
        T::inspect_secrets(value, paths);
    }

    fn inspect_children(&self, value: &Value, probe: &mut InputProbe) {
        T::inspect_nested(value, probe);
    }

    fn normalize_child_aliases(&self, value: &mut Value, aliases: &mut InputAliases) {
        T::normalize_nested_aliases(value, aliases);
    }
}

impl<T> InspectChildren for &FieldInput<T> {
    fn inspect_children(&self, _: &Value, _: &mut InputProbe) {}
    fn normalize_child_aliases(&self, _: &mut Value, _: &mut InputAliases) {}
}
