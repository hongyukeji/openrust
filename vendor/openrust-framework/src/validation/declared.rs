use std::future::Future;

use crate::support::facades::current_container;

use super::{Data, Factory, RuleSet, ValidationResult, facade};

/// 为已经构造的值声明并执行验证规则。
pub trait Validate {
    /// 按声明顺序构造规则。
    fn declared_rules() -> ValidationResult<RuleSet>;

    #[doc(hidden)]
    fn input_presentation(_path: &[String]) -> Option<__private::InputPresentation> {
        None
    }

    #[doc(hidden)]
    fn project_uploads(&self, _files: &mut __private::ProjectedUploads) -> Option<super::Value> {
        None
    }

    #[doc(hidden)]
    fn accepts_upload(_path: &[String]) -> bool {
        false
    }

    #[doc(hidden)]
    fn accepts_decimal(_path: &[String]) -> bool {
        false
    }

    #[doc(hidden)]
    fn accepts_input_number(_path: &[String]) -> bool {
        false
    }

    #[doc(hidden)]
    fn inspect_input(
        _input: &__private::Map<String, super::Value>,
        _probe: &mut __private::InputProbe,
    ) {
    }

    #[doc(hidden)]
    fn normalize_input_aliases(
        _input: &mut __private::Map<String, super::Value>,
        _aliases: &mut __private::InputAliases,
    ) {
    }

    #[doc(hidden)]
    fn inspect_input_secrets(
        _input: &__private::Map<String, super::Value>,
        _secrets: &mut __private::SecretPaths,
    ) {
    }

    #[doc(hidden)]
    fn input_aliases() -> &'static [(&'static str, &'static [&'static str])] {
        &[]
    }

    /// 返回错误所属的表单名称。
    fn form() -> &'static str {
        "default"
    }

    /// 返回供验证器检查的结构化字段。
    fn validation_data(&self) -> ValidationResult<Data>;

    #[doc(hidden)]
    fn project_set_items(&self, _paths: &mut super::__private::JsonProjectionPaths) {}

    #[doc(hidden)]
    fn recovered_validation_data(&self) -> Option<Data> {
        None
    }

    /// 使用当前应用的验证服务，独立调用时使用内置规则。
    fn validate(&self) -> impl Future<Output = ValidationResult<()>> + Send
    where
        Self: Sync,
    {
        async move {
            let mut data = self.validation_data()?;
            let mut files = __private::ProjectedUploads::default();
            if let Some(indices) = self.project_uploads(&mut files) {
                files.attach(&mut data, &indices)?;
            }
            let rules = Self::declared_rules()?;
            validate_declared(data, rules, Self::form()).await
        }
    }
}

pub(super) async fn validate_declared(
    data: Data,
    rules: RuleSet,
    form: &str,
) -> ValidationResult<()> {
    let mut validator = if current_container().is_some() {
        facade::Validator::make(data, rules)?
    } else {
        use crate::contracts::validation::Factory as _;
        Factory::default().make(data, rules, Default::default(), Default::default())?
    };
    validator.validate_with_bag(form).await?;
    Ok(())
}

#[doc(hidden)]
pub mod __private {
    pub use super::super::collection_members::{
        CollectionDistinct, CollectionInput, MemberField, typed_members,
    };
    pub use super::super::data::{JsonProjectionPaths, ProjectedUploads};
    pub use super::super::database_request::route_filter_key;
    pub use super::super::decode_probe::{CheckField, CheckMap, DecodeField, InputProbe};
    pub use super::super::form_value::FormValue;
    pub use super::super::input_aliases::InputAliases;
    pub use super::super::input_shape::InputShape;
    pub use super::super::nested_input::{
        FieldInput, InspectChildren, JsonProjection, NestedInput, ProjectJsonField, ScalarField,
        StructuredField, declared_bail, each_rule, nested_rule,
    };
    pub use super::super::secret_paths::SecretPaths;
    pub use super::super::text_transform::{
        ConfirmationCollection, ConfirmationRule, PlainConfirmationRule, ProjectedConfirmation,
    };
    use std::marker::PhantomData;

    pub use super::super::typed_condition::{ConditionField, ConditionOperand, JsonConditionField};
    pub use super::super::typed_values::ChoiceField;
    pub use serde;
    pub use serde::Serialize;
    pub use serde_json::Map;

    use super::super::{Rule, ValidationError, ValidationResult, Value};

    /// 显式格式规则优先；隐式规则使用字段声明的类型错误提示。
    pub fn declared_child_rule(
        child: Option<Rule>,
        explicit: &[Rule],
        infer_format: bool,
        invalid: Option<&str>,
    ) -> Option<Rule> {
        let rule = child?;
        let Some(format) = native_format(&rule) else {
            return Some(rule);
        };
        if !infer_format
            || explicit
                .iter()
                .any(|rule| native_format(rule) == Some(format))
        {
            return None;
        }
        Some(match invalid {
            Some(template) => rule.message(template),
            None => rule,
        })
    }

    fn native_format(rule: &Rule) -> Option<&'static str> {
        use super::super::{
            format_rule::FormatRule, rule::Kind, scalar_rules::ScalarRule,
            temporal_rule::TemporalRule,
        };
        match &rule.0 {
            Kind::Temporal(TemporalRule::CalendarDate) => Some("date"),
            Kind::Temporal(TemporalRule::DateTime) => Some("datetime"),
            Kind::Scalar(ScalarRule::Ip(name)) => Some(name),
            Kind::Scalar(ScalarRule::Ulid) => Some("ulid"),
            Kind::Format(FormatRule::Uuid(_)) => Some("uuid"),
            _ => None,
        }
    }

    /// 给派生的字段导航器提供类型信息，无需实例化输入值。
    pub struct FieldNav<T: ?Sized>(PhantomData<fn() -> *const T>);

    impl<T: ?Sized> FieldNav<T> {
        pub const NEW: Self = Self(PhantomData);
    }

    impl<T: ValidateFields + ?Sized> FieldNav<T> {
        pub fn next(self) -> T::Fields {
            T::fields()
        }
    }

    pub trait ValidateFields {
        type Fields;
        fn fields() -> Self::Fields;
    }

    impl<T: ValidateFields> ValidateFields for Option<T> {
        type Fields = T::Fields;
        fn fields() -> Self::Fields {
            T::fields()
        }
    }

    impl<T: ValidateFields> ValidateFields for super::super::Sometimes<T> {
        type Fields = T::Fields;
        fn fields() -> Self::Fields {
            T::fields()
        }
    }

    impl<T: ValidateFields + ?Sized> ValidateFields for Box<T> {
        type Fields = T::Fields;
        fn fields() -> Self::Fields {
            T::fields()
        }
    }

    /// 只读解码提示，查询它不执行规则或授权。
    pub struct InputPresentation {
        pub label: Option<&'static str>,
        pub invalid: &'static str,
    }

    pub fn field_value(value: &impl Serialize) -> ValidationResult<Value> {
        serde_json::to_value(value).map_err(|source| ValidationError::Execution {
            source: Box::new(source),
        })
    }

    pub fn data_value(data: super::super::Data) -> Value {
        data.into_parts().0
    }

    pub fn display_label(label: impl Into<String>) -> Rule {
        Rule::new(super::super::rule::Kind::DisplayLabel(label.into()))
    }
}
