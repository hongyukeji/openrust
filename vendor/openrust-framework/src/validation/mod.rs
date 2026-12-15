//! Validation rules, results, and error reporting.

mod active_url;
mod collection_members;
mod current_password;
mod custom_rule;
mod data;
mod database_presence_verifier;
mod database_request;
mod date_rules;
mod declared;
mod decode_probe;
mod decode_recovery;
pub(crate) mod decoded_input;
mod email_address;
mod error_budget;
mod extensions;
pub(crate) mod facade;
mod factory;
mod fluent;
mod form_value;
mod input_aliases;
mod input_key;
mod input_number;
mod input_shape;
mod invalid;
mod json_decimal;
mod json_password_trace;
pub(crate) use json_decimal::{
    decode_exact_json, decode_json_with_passwords, has_wide_json_numbers, json_key_budget_exceeded,
    project_wide_json_numbers, request_input_numbers,
};
mod message_catalog;
mod message_positions;
mod nested_input;
mod nested_rules;
mod parsed;
mod path;
mod query;
mod rule;
mod rule_compiler;
mod rule_parameters;
mod rule_set;
mod rule_value;
pub mod rules;
mod scalar_rules;
pub(crate) mod secret_paths;
mod sometimes;
mod text_transform;
mod typed_condition;
pub(crate) mod unknown_fields;
mod valid;
mod validated_input;
mod validation_exception;
mod validation_service_provider;
mod validator;

use std::{error::Error, future::Future, pin::Pin};

pub use crate::invalid;
#[doc(hidden)]
pub use custom_rule::{ContextRuleMode, FieldRuleMode, IntoCustomRule};
pub use custom_rule::{Field, InputValue, Message, RuleError, RuleInput, ValidationRule};
pub use data::Data;
pub use database_presence_verifier::DatabasePresenceVerifier;
pub(crate) use database_request::RequestRuleError;
#[doc(hidden)]
pub use declared::__private;
pub use declared::Validate;
pub use email_address::valid_email;
pub use extensions::{ValidationExtension, ValidationReplacer, ValidatorResolver};
pub use factory::Factory;
pub use fluent::{IntoRules, Rules};
pub use input_number::InputNumber;
pub use input_shape::FromInput;
pub use invalid::InvalidInput;
pub(crate) use invalid::submitted_form;
pub use nested_rules::{NestedRuleContext, NestedRuleSet, NestedRules};
pub use openrust_routing_macros::Validate;
pub use query::{Query, QueryInput};
pub use rule::{DatabaseRules, Rule};
pub use rule_set::RuleSet;
pub use rule_value::RuleValue;
pub use rules::{Exists, PasswordRule, Unique};
pub use sometimes::Sometimes;
pub use text_transform::{TextTransform, TransformText};
pub use valid::{BorrowedValidRequest, Valid, ValidRequest, ValidatesRequest};
pub use validated_input::{ValidatedInput, ValidatedInputIter};
pub use validation_exception::ValidationException;
pub use validation_service_provider::ValidationServiceProvider;
pub use validator::{ValidationExceptionFactory, Validator};

/// A validation operation that may perform asynchronous I/O.
pub type ValidationFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The result of a validation operation.
pub type ValidationResult<T> = Result<T, ValidationError>;

/// Invalid user input or a failure while running validation.
#[derive(Debug)]
pub enum ValidationError {
    Invalid(Box<ValidationException>),
    InvalidPath,
    InvalidRule,
    NotValidated,
    LimitsExceeded,
    Execution {
        source: Box<dyn Error + Send + Sync>,
    },
}

/// A validation input value. Missing input is represented separately.
pub type Value = serde_json::Value;

/// The data available to a custom validation rule.
pub struct RuleContext<'a> {
    pub data: &'a Data,
    pub(crate) original_data: Option<&'a Data>,
    pub(crate) request: Option<&'a crate::http::Request>,
    pub(crate) localizer: Option<&'a crate::localization::Localizer>,
    pub(crate) attribute: &'a str,
    pub(crate) messages: &'a std::collections::BTreeMap<String, String>,
    pub(crate) attributes: &'a std::collections::BTreeMap<String, String>,
}

impl RuleContext<'_> {
    /// 与传入规则的原始值对应的文件句柄，即使setter替换了当前字段也保留。
    pub fn file(&self) -> Option<&crate::http::UploadedFile> {
        self.original_data.unwrap_or(self.data).file(self.attribute)
    }
}

/// A custom rule failure with a translation key or literal message.
pub struct RuleFailure {
    pub message: String,
    pub replacements: std::collections::BTreeMap<String, String>,
    /// 已显式翻译的消息不再经过通用规则消息覆盖。
    pub translated: bool,
}

impl RuleFailure {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            replacements: Default::default(),
            translated: false,
        }
    }

    /// 当场借用验证器的翻译器，不改变应用或请求语言。
    pub fn translate(
        mut self,
        context: &RuleContext<'_>,
        replacements: std::collections::BTreeMap<String, String>,
        locale: Option<&str>,
    ) -> Self {
        self.message = context
            .localizer
            .and_then(|localizer| localizer.string(&self.message, &replacements, locale).ok())
            .unwrap_or_else(|| validator::replace(&self.message, &replacements));
        // 参数已在翻译阶段替换，最终只处理验证器字段占位符，避免二次展开。
        self.replacements.clear();
        self.translated = true;
        self
    }

    /// 当场选择复数分支，复用语言模块的选择与替换规则。
    pub fn translate_choice(
        mut self,
        context: &RuleContext<'_>,
        count: impl Into<crate::localization::PluralCount>,
        replacements: std::collections::BTreeMap<String, String>,
        locale: Option<&str>,
    ) -> Self {
        self.message = context
            .localizer
            .and_then(|localizer| {
                localizer
                    .choose(&self.message, count, &replacements, locale)
                    .ok()
            })
            .unwrap_or_else(|| validator::replace(&self.message, &replacements));
        // 参数已在翻译阶段替换，最终只处理验证器字段占位符，避免二次展开。
        self.replacements.clear();
        self.translated = true;
        self
    }
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(exception) => exception.fmt(f),
            Self::InvalidPath => f.write_str("invalid validation field path"),
            Self::InvalidRule => f.write_str("invalid validation rule"),
            Self::NotValidated => f.write_str("validation has not completed"),
            Self::LimitsExceeded => f.write_str("validation input exceeds its limits"),
            Self::Execution { .. } => f.write_str("validation could not be executed"),
        }
    }
}

impl Error for ValidationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Invalid(source) => Some(source),
            Self::Execution { source } => Some(source.as_ref()),
            _ => None,
        }
    }
}

mod format_rule;
mod numeric_rule;
pub use numeric_rule::Number;
#[doc(hidden)]
pub use numeric_rule::{DecimalBound, IntoRuleNumber, NativeBound};
mod standard_rules;
mod temporal_rule;
mod text_rule;
mod typed_values;
pub(crate) use standard_rules::regex as compile_regex;

/// 拥有回调的 Rust 适配，避免表单在验证期间的重复可变借用。
pub type AfterValidation = Box<dyn Fn(&mut Validator) -> ValidationResult<()> + Send + Sync>;

mod rule_builder;
pub use rule_builder::RuleBuilder;

mod conditional_rules;
pub use conditional_rules::{ConditionalRules, RuleCondition};

mod aware_rule;
mod validator_handle;
pub use validator_handle::ValidatorHandle;

mod not_pwned_verifier;
pub use not_pwned_verifier::NotPwnedVerifier;

mod after_validation_rule;
pub use after_validation_rule::AfterValidationRule;

mod validation_attributes;
pub use validation_attributes::ValidationAttributes;
