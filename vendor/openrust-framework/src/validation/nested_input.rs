use std::{
    collections::{BTreeMap, HashMap},
    marker::PhantomData,
};

use indexmap::IndexMap;
use serde::Serialize;

use super::{
    __private::{
        InputAliases, InputPresentation, InputProbe, JsonProjectionPaths, ProjectedUploads,
        SecretPaths,
    },
    Rule, RuleSet, Sometimes, ValidationResult, Value,
    validator::json_condition_matches,
};

/// 供派生结构体和容器提供子字段规则及投影。
pub trait NestedInput {
    const NORMALIZE_COMPARISON: bool = false;
    fn order_confirmation(_value: &mut Value) {}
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
    fn accepts_input_number(_path: &[String]) -> bool {
        false
    }
    fn project_uploads(&self, _files: &mut ProjectedUploads) -> Option<Value> {
        None
    }
    fn collect_json_fields(&self, _paths: &mut JsonProjectionPaths) {}
    fn inspect_secrets(_value: Option<&Value>, _paths: &mut SecretPaths) {}

    fn nested_rules() -> ValidationResult<RuleSet>;
    fn nested_value(&self) -> ValidationResult<Option<Value>>;
    fn nested_presentation(_path: &[String]) -> Option<InputPresentation> {
        None
    }
    fn inspect_nested(_value: &Value, _probe: &mut InputProbe) {}
    // 派生宏无法展开类型别名，集合自身负责逐个检查成员。
    fn inspect_member(value: &Value, probe: &mut InputProbe) {
        Self::inspect_nested(value, probe);
    }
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
    fn inspect_member(value: &Value, probe: &mut InputProbe) {
        if !value.is_null() {
            T::inspect_member(value, probe);
        }
    }

    const NORMALIZE_COMPARISON: bool = T::NORMALIZE_COMPARISON;
    fn order_confirmation(value: &mut Value) {
        T::order_confirmation(value);
    }
    const NULLABLE_ITEM: bool = true;
    fn accepts_decimal(path: &[String]) -> bool {
        T::accepts_decimal(path)
    }

    fn accepts_input_number(path: &[String]) -> bool {
        T::accepts_input_number(path)
    }

    fn project_uploads(&self, files: &mut ProjectedUploads) -> Option<Value> {
        self.as_ref().and_then(|value| value.project_uploads(files))
    }

    fn collect_json_fields(&self, paths: &mut JsonProjectionPaths) {
        if let Some(value) = self {
            value.collect_json_fields(paths);
        }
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
    fn inspect_member(value: &Value, probe: &mut InputProbe) {
        T::inspect_member(value, probe);
    }

    const NORMALIZE_COMPARISON: bool = T::NORMALIZE_COMPARISON;
    fn order_confirmation(value: &mut Value) {
        T::order_confirmation(value);
    }
    const NULLABLE_ITEM: bool = T::NULLABLE_ITEM;
    fn accepts_decimal(path: &[String]) -> bool {
        T::accepts_decimal(path)
    }

    fn accepts_input_number(path: &[String]) -> bool {
        T::accepts_input_number(path)
    }

    fn project_uploads(&self, files: &mut ProjectedUploads) -> Option<Value> {
        self.present()
            .and_then(|value| value.project_uploads(files))
    }

    fn collect_json_fields(&self, paths: &mut JsonProjectionPaths) {
        if let Some(value) = self.present() {
            value.collect_json_fields(paths);
        }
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
    fn inspect_member(value: &Value, probe: &mut InputProbe) {
        T::inspect_member(value, probe);
    }

    const NORMALIZE_COMPARISON: bool = T::NORMALIZE_COMPARISON;
    fn order_confirmation(value: &mut Value) {
        T::order_confirmation(value);
    }
    const NULLABLE_ITEM: bool = T::NULLABLE_ITEM;
    fn accepts_decimal(path: &[String]) -> bool {
        T::accepts_decimal(path)
    }

    fn accepts_input_number(path: &[String]) -> bool {
        T::accepts_input_number(path)
    }

    fn project_uploads(&self, files: &mut ProjectedUploads) -> Option<Value> {
        self.as_ref().project_uploads(files)
    }

    fn collect_json_fields(&self, paths: &mut JsonProjectionPaths) {
        self.as_ref().collect_json_fields(paths);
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
    const NORMALIZE_COMPARISON: bool = T::NORMALIZE_COMPARISON;
    fn order_confirmation(value: &mut Value) {
        if let Value::Array(items) = value {
            items.iter_mut().for_each(T::order_confirmation);
        }
    }
    fn collect_json_fields(&self, paths: &mut JsonProjectionPaths) {
        paths.include_ordered_sequence();
        let keys = paths.sequence_keys(self.len());
        for (index, value) in self.iter().enumerate() {
            let key = keys
                .as_ref()
                .map_or_else(|| index.to_string(), |keys| keys[index].clone());
            paths.under(&key, |paths| value.collect_json_fields(paths));
        }
    }

    fn accepts_decimal(path: &[String]) -> bool {
        path.split_first()
            .is_some_and(|(_, rest)| T::accepts_decimal(rest))
    }

    fn accepts_input_number(path: &[String]) -> bool {
        path.split_first()
            .is_some_and(|(_, rest)| T::accepts_input_number(rest))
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
        probe.sequence(value, T::inspect_member);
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

// 仅支持能按标准文本形式投影到输入路径的键，不假定自定义 Display 等同于 Serde 名称。
pub(super) trait InputMapKey: ToString + std::str::FromStr + Eq + std::hash::Hash {
    const CHECK_COLLISIONS: bool = true;

    fn decode_key(key: &str) -> Option<Self> {
        key.parse().ok()
    }

    fn valid_key(key: &str, _: bool) -> bool {
        !Self::CHECK_COLLISIONS || Self::decode_key(key).is_some()
    }
}

impl InputMapKey for bool {
    fn valid_key(key: &str, json: bool) -> bool {
        if json {
            matches!(key, "true" | "false")
        } else {
            Self::decode_key(key).is_some()
        }
    }

    fn decode_key(key: &str) -> Option<Self> {
        super::form_value::parse_bool(key)
    }
}

impl InputMapKey for String {
    const CHECK_COLLISIONS: bool = false;
}

macro_rules! input_map_keys {
    ($($key:ty),+ $(,)?) => {$(impl InputMapKey for $key {})+};
}

macro_rules! integer_inputs {
    ($apply:ident) => {
        $apply!(
            i8,
            i16,
            i32,
            i64,
            i128,
            isize,
            u8,
            u16,
            u32,
            u64,
            u128,
            usize,
            std::num::NonZeroI8,
            std::num::NonZeroI16,
            std::num::NonZeroI32,
            std::num::NonZeroI64,
            std::num::NonZeroI128,
            std::num::NonZeroIsize,
            std::num::NonZeroU8,
            std::num::NonZeroU16,
            std::num::NonZeroU32,
            std::num::NonZeroU64,
            std::num::NonZeroU128,
            std::num::NonZeroUsize
        );
    };
}

pub(super) use integer_inputs;

macro_rules! integer_map_keys {
    ($($key:ty),+ $(,)?) => {$(
        impl InputMapKey for $key {
            fn decode_key(key: &str) -> Option<Self> {
                if !super::input_key::canonical_integer(key) {
                    return None;
                }
                key.parse().ok()
            }
        }
    )+};
}

integer_inputs!(integer_map_keys);
input_map_keys!(
    uuid::Uuid,
    ulid::Ulid,
    std::net::IpAddr,
    std::net::Ipv4Addr,
    std::net::Ipv6Addr,
    char,
    jiff::Timestamp,
    jiff::civil::Date,
    jiff::civil::DateTime,
    jiff::civil::Time,
    jiff::SignedDuration,
);

macro_rules! nested_map_values {
    ($(($map:ident $(, $hasher:ident)?)),+ $(,)?) => {$(
        impl<K: InputMapKey, T: NestedInput $(, $hasher)?> NestedInput for $map<K, T $(, $hasher)?> {
            const NORMALIZE_COMPARISON: bool = T::NORMALIZE_COMPARISON;
            fn order_confirmation(value: &mut Value) {
                if let Value::Object(items) = value {
                    items.values_mut().for_each(T::order_confirmation);
                }
            }
            fn collect_json_fields(&self, paths: &mut JsonProjectionPaths) {
                for (key, value) in self {
                    paths.under(&key.to_string(), |paths| value.collect_json_fields(paths));
                }
            }

            fn accepts_decimal(path: &[String]) -> bool {
                path.split_first().is_some_and(|(_, rest)| T::accepts_decimal(rest))
            }

            fn accepts_input_number(path: &[String]) -> bool {
                path.split_first().is_some_and(|(_, rest)| T::accepts_input_number(rest))
            }

            fn project_uploads(&self, files: &mut ProjectedUploads) -> Option<Value> {
                let indices: serde_json::Map<String, Value> = self
                    .iter()
                    .filter_map(|(key, value)| {
                        value.project_uploads(files).map(|index| (key.to_string(), index))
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
                if K::CHECK_COLLISIONS && let Some(fields) = value.as_object_mut() {
                    aliases.normalize_map_keys::<K>(fields);
                }
                aliases.map(value, T::normalize_nested_aliases);
            }
            fn inspect_nested(value: &Value, probe: &mut InputProbe) {
                probe.typed_map::<K>(value, T::inspect_member);
            }
            const HAS_CHILD_RULES: bool = T::HAS_CHILD_RULES;
            fn nested_rules() -> ValidationResult<RuleSet> {
                item_rules::<T>()
            }

            fn nested_value(&self) -> ValidationResult<Option<Value>> {
                let values = self.iter()
                    .map(|(key, value)| value.nested_value().map(|value| (key.to_string(), value.unwrap_or_default())))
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

// 集合按转换后的值查找成员，映射键与提交位置保持原样。
fn transform_set_item(item: &mut Value, transform: super::TextTransform) {
    match item {
        Value::String(text) => super::TransformText::transform_text(text, transform),
        Value::Array(items) => {
            for item in items {
                transform_set_item(item, transform);
            }
        }
        Value::Object(entries) => {
            for value in entries.values_mut() {
                transform_set_item(value, transform);
            }
        }
        _ => {}
    }
}

macro_rules! nested_sets {
    ($(($set:path, $bound:path $(, $hasher:ident)?)),+ $(,)?) => {$(
        impl<T: NestedInput + serde::de::DeserializeOwned + Eq + $bound $(, $hasher: std::hash::BuildHasher)?> NestedInput for $set {
            const NORMALIZE_COMPARISON: bool = true;
            fn order_confirmation(value: &mut Value) {
                if let Value::Array(items) = value {
                    for item in items.iter_mut() {
                        T::order_confirmation(item);
                        item.sort_all_objects();
                    }
                    items.sort_by_cached_key(Value::to_string);
                }
            }
            const HAS_CHILD_RULES: bool = T::HAS_CHILD_RULES;

            fn collect_json_fields(&self, paths: &mut JsonProjectionPaths) {
                // 自定义相等可能只比较主键，规则应读取集合保留的成员。
                paths.visit_set_items(|paths, item| {
                    if let Ok(key) = T::deserialize(super::form_value::FormValue::new(item.clone()))
                        && let Some(stored) = self.get(&key)
                        && let Ok(Some(mut projected)) = stored.nested_value()
                    {
                        stored.collect_json_fields(paths);
                        paths.restore_set_item_positions(&mut projected);
                        *item = projected;
                    }
                });
            }

            fn nested_rules() -> ValidationResult<RuleSet> {
                item_rules::<T>()
            }

            fn nested_value(&self) -> ValidationResult<Option<Value>> {
                let values = self.iter()
                    .map(|item| item.nested_value().map(Option::unwrap_or_default))
                    .collect::<ValidationResult<_>>()?;
                Ok(Some(Value::Array(values)))
            }

            fn inspect_secrets(value: Option<&Value>, paths: &mut SecretPaths) {
                paths.each(value, T::inspect_secrets);
            }

            fn inspect_nested(value: &Value, probe: &mut InputProbe) {
                probe.sequence(value, T::inspect_member);
            }

            fn nested_presentation(path: &[String]) -> Option<InputPresentation> {
                T::nested_presentation(path.split_first()?.1)
            }

            fn normalize_nested_aliases(value: &mut Value, aliases: &mut InputAliases) {
                let mut items = value.clone();
                let transform = aliases.set_transform();
                let decode = |item: &mut Value| {
                    if let Some(transform) = transform {
                        transform_set_item(item, transform);
                    }
                    if !aliases.has_decoded_value
                        && let Ok(decoded) = T::deserialize(super::form_value::FormValue::new(item.clone()))
                        && let Ok(Some(projected)) = decoded.nested_value()
                    {
                        *item = projected;
                    }
                };
                match &mut items {
                    Value::Array(list) => list.iter_mut().for_each(decode),
                    Value::Object(map) => map.values_mut().for_each(decode),
                    _ => return,
                }
                aliases.sequence(value, T::normalize_nested_aliases);
                aliases.record_set_items(items);
            }
        }
    )+};
}

nested_sets!(
    (std::collections::BTreeSet<T>, Ord),
    (std::collections::HashSet<T, S>, std::hash::Hash, S),
    (indexmap::IndexSet<T, S>, std::hash::Hash, S)
);

macro_rules! inspect_scalar_member {
    () => {
        fn inspect_member(value: &Value, probe: &mut InputProbe) {
            probe.collect_value::<Self>(value, Self::inspect_nested);
        }
    };
}

// 标量本身没有子规则，但外层映射仍需检查解码后的键是否唯一。
macro_rules! scalar_input {
    (@value $value:expr) => { super::__private::field_value($value).map(Some) };
    (@value $value:expr, $fmt:literal) => { Ok(Some(Value::String(format!($fmt, $value)))) };
    ($($ty:ty $(=> $fmt:literal)?),+ $(,)?) => {$(
        impl NestedInput for $ty {
            inspect_scalar_member!();

            const HAS_CHILD_RULES: bool = false;

            fn nested_rules() -> ValidationResult<RuleSet> {
                Ok(RuleSet::new())
            }

            fn nested_value(&self) -> ValidationResult<Option<Value>> {
                scalar_input!(@value self $(, $fmt)?)
            }
        }
    )+};
}

integer_inputs!(scalar_input);
scalar_input!(String, bool, char);

macro_rules! json_input {
    ($($ty:ty),+ $(,)?) => {$(
        impl NestedInput for $ty {
            const HAS_CHILD_RULES: bool = false;

            fn nested_rules() -> ValidationResult<RuleSet> {
                Ok(RuleSet::new())
            }

            fn collect_json_fields(&self, paths: &mut JsonProjectionPaths) {
                paths.include_current(json_condition_matches);
            }

            fn nested_value(&self) -> ValidationResult<Option<Value>> {
                Ok(Some(Value::from(self.clone())))
            }
        }
    )+};
}

json_input!(Value, serde_json::Map<String, Value>);

scalar_input!(
    jiff::civil::DateTime => "{}",
    jiff::civil::Time => "{}",
    jiff::Zoned => "{}",
    jiff::SignedDuration => "{}",
    crate::time::ExactDuration => "{:?}",
);

macro_rules! scalar_format {
    ($($ty:ty => $rule:expr),+ $(,)?) => {$(
        impl NestedInput for $ty {
            inspect_scalar_member!();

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
    inspect_scalar_member!();

    const NORMALIZE_COMPARISON: bool = true;
    const HAS_CHILD_RULES: bool = false;

    fn order_confirmation(value: &mut Value) {
        if let Some(number) = super::numeric_rule::number(value) {
            *value = Value::String(number.normalized().to_string());
        }
    }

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

// 保留超范围 JSON 数字原文，让目标浮点类型在字段路径上报告错误。
macro_rules! float_input {
    ($($ty:ty),+) => {$(
        impl NestedInput for $ty {
            inspect_scalar_member!();

            const HAS_CHILD_RULES: bool = false;

            fn accepts_input_number(path: &[String]) -> bool {
                path.is_empty()
            }

            fn nested_rules() -> ValidationResult<RuleSet> {
                Ok(RuleSet::new())
            }

            fn nested_value(&self) -> ValidationResult<Option<Value>> {
                Ok(Some(Value::from(*self)))
            }
        }
    )+};
}

float_input!(f32, f64);

impl NestedInput for super::InputNumber {
    inspect_scalar_member!();

    const HAS_CHILD_RULES: bool = false;

    fn accepts_input_number(path: &[String]) -> bool {
        path.is_empty()
    }

    fn nested_rules() -> ValidationResult<RuleSet> {
        Ok(RuleSet::new())
    }

    fn nested_value(&self) -> ValidationResult<Option<Value>> {
        Ok(Some(self.json_value()))
    }
}

impl NestedInput for crate::http::UploadedFile {
    inspect_scalar_member!();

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
    inspect_scalar_member!();

    fn field_rule() -> Option<Rule> {
        Some(Rule::password_bytes())
    }

    fn inspect_secrets(_: Option<&Value>, paths: &mut SecretPaths) {
        paths.mark_typed_password();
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
    fn confirmation_order(&self, rule: Rule) -> Rule;
    fn child_rule(&self) -> Option<Rule>;
    fn field_value(&self, value: &T) -> ValidationResult<Option<Value>>;
    fn child_presentation(&self, path: &[String]) -> Option<InputPresentation>;
    fn collect_child_json_fields(&self, _value: &T, _paths: &mut JsonProjectionPaths) {}
    fn project_child_uploads(&self, _value: &T, _files: &mut ProjectedUploads) -> Option<Value> {
        None
    }
}

impl<T: NestedInput> StructuredField<T> for FieldInput<T> {
    fn confirmation_order(&self, mut rule: Rule) -> Rule {
        if let super::rule::Kind::TypedConfirmation(confirmation) = &mut rule.0 {
            confirmation.order = Some(T::order_confirmation);
        }
        rule
    }
    fn child_rule(&self) -> Option<Rule> {
        T::field_rule()
    }

    fn field_value(&self, value: &T) -> ValidationResult<Option<Value>> {
        value.nested_value()
    }

    fn collect_child_json_fields(&self, value: &T, paths: &mut JsonProjectionPaths) {
        value.collect_json_fields(paths);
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
    fn confirmation_order(&self, rule: Rule) -> Rule {
        rule
    }
    fn child_rule(&self) -> Option<Rule>;
    fn field_value(&self, value: &T) -> ValidationResult<Option<Value>>;
    fn child_presentation(&self, path: &[String]) -> Option<InputPresentation>;
    fn collect_child_json_fields(&self, _value: &T, _paths: &mut JsonProjectionPaths) {}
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

/// 标记应按 Serde 序列化结果整体投影的已解码 JSON 类型。
pub trait JsonProjection: Serialize {
    fn matches_json_condition(actual: &Value, expected: &Value) -> bool {
        json_condition_matches(actual, expected)
    }
}

#[doc(hidden)]
pub type JsonConditionMatcher = fn(&Value, &Value) -> bool;

macro_rules! json_wrappers {
    ($($wrapper:ident),* $(,)?) => {$(
        impl<T: JsonProjection> JsonProjection for $wrapper<T> {
            fn matches_json_condition(actual: &Value, expected: &Value) -> bool {
                T::matches_json_condition(actual, expected)
            }
        }
    )*};
}

json_wrappers!(Option, Sometimes, Box);

fn ordered_json_matches<T: JsonProjection>(actual: &Value, expected: &Value) -> bool {
    let (Some(actual), Some(expected)) = (actual.as_array(), expected.as_array()) else {
        return json_condition_matches(actual, expected);
    };
    actual.len() == expected.len()
        && actual
            .iter()
            .zip(expected)
            .all(|(actual, expected)| T::matches_json_condition(actual, expected))
}

impl<T: JsonProjection> JsonProjection for Vec<T> {
    fn matches_json_condition(actual: &Value, expected: &Value) -> bool {
        ordered_json_matches::<T>(actual, expected)
    }
}

impl<T: JsonProjection, const N: usize> JsonProjection for [T; N]
where
    [T; N]: Serialize,
{
    fn matches_json_condition(actual: &Value, expected: &Value) -> bool {
        ordered_json_matches::<T>(actual, expected)
    }
}

fn keyed_json_matches<T: JsonProjection>(actual: &Value, expected: &Value) -> bool {
    let (Some(actual), Some(expected)) = (actual.as_object(), expected.as_object()) else {
        return json_condition_matches(actual, expected);
    };
    actual.len() == expected.len()
        && actual.iter().all(|(key, actual)| {
            expected
                .get(key)
                .is_some_and(|expected| T::matches_json_condition(actual, expected))
        })
}

macro_rules! json_maps {
    ($(($map:ident $(, $hasher:ident)?)),+ $(,)?) => {$(
        impl<T: JsonProjection $(, $hasher)?> JsonProjection for $map<String, T $(, $hasher)?>
        where
            Self: Serialize,
        {
            fn matches_json_condition(actual: &Value, expected: &Value) -> bool {
                keyed_json_matches::<T>(actual, expected)
            }
        }
    )+};
}

json_maps!((BTreeMap), (HashMap, S), (IndexMap, S));

pub trait ProjectJsonField<T> {
    fn json_projection(self, value: &T) -> Option<Option<Value>>;
    fn json_matcher(self) -> Option<JsonConditionMatcher>;
}

// 按解引用顺序选取声明式子字段、整体 JSON 或普通字段。
impl<T: NestedInput> ProjectJsonField<T> for &&&FieldInput<T> {
    fn json_projection(self, _: &T) -> Option<Option<Value>> {
        None
    }

    fn json_matcher(self) -> Option<JsonConditionMatcher> {
        None
    }
}

impl<T: JsonProjection> ProjectJsonField<T> for &&FieldInput<T> {
    fn json_projection(self, value: &T) -> Option<Option<Value>> {
        Some(serde_json::to_value(value).ok())
    }

    fn json_matcher(self) -> Option<JsonConditionMatcher> {
        Some(T::matches_json_condition)
    }
}

impl<T> ProjectJsonField<T> for &FieldInput<T> {
    fn json_projection(self, _: &T) -> Option<Option<Value>> {
        None
    }

    fn json_matcher(self) -> Option<JsonConditionMatcher> {
        None
    }
}

pub trait InspectChildren {
    fn register_comparison(&self, _aliases: &mut InputAliases, _name: &str) {}

    fn distinct_projection(&self, rule: Rule) -> Rule {
        rule
    }

    fn order_child_confirmation(&self, _value: &mut Value) {}

    fn accepts_child_decimal(&self, _path: &[String]) -> bool {
        false
    }
    fn accepts_child_input_number(&self, _path: &[String]) -> bool {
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
    fn register_comparison(&self, aliases: &mut InputAliases, name: &str) {
        use super::input_aliases::Comparison;
        if T::accepts_decimal(&[]) {
            aliases.field_comparison(name, Comparison::Decimal);
        } else if T::NORMALIZE_COMPARISON {
            aliases.field_comparison(name, Comparison::Normalize(T::order_confirmation));
        }
    }

    fn distinct_projection(&self, mut rule: Rule) -> Rule {
        if T::NORMALIZE_COMPARISON
            && let super::rule::Kind::CollectionDistinct {
                normalize,
                set: false,
            } = &mut rule.0
        {
            *normalize = Some(T::order_confirmation);
        }
        rule
    }

    fn order_child_confirmation(&self, value: &mut Value) {
        T::order_confirmation(value);
    }

    fn accepts_child_decimal(&self, path: &[String]) -> bool {
        T::accepts_decimal(path)
    }

    fn accepts_child_input_number(&self, path: &[String]) -> bool {
        T::accepts_input_number(path)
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
