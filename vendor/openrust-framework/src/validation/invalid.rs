/// 为一个或多个字段添加业务错误，并沿验证错误管线返回。
///
/// 字段支持标识符和字符串表达式。多个消息按声明顺序加入同一字段。
#[macro_export]
macro_rules! invalid {
    (@entries $errors:ident;) => {};
    (@entries $errors:ident; $field:ident => $($tail:tt)+) => {
        $crate::invalid!(@messages $errors; stringify!($field); $($tail)+)
    };
    (@entries $errors:ident; $field:expr => $($tail:tt)+) => {
        $crate::invalid!(@messages $errors; $field; $($tail)+)
    };
    (@messages $errors:ident; $field:expr; [$($message:expr),+ $(,)?] $(, $($tail:tt)*)?) => {
        {
            let field: ::std::string::String = ($field).into();
            $($errors.add(field.as_str(), $message);)+
        }
        $($crate::invalid!(@entries $errors; $($tail)*);)?
    };
    (@messages $errors:ident; $field:expr; $message:expr $(, $($tail:tt)*)?) => {
        $errors.add($field, $message);
        $($crate::invalid!(@entries $errors; $($tail)*);)?
    };
    ($($entry:tt)+) => {{
        let mut errors = $crate::validation::InvalidInput::new();
        $crate::invalid!(@entries errors; $($entry)+);
        return Err(errors.into());
    }};
}
use std::fmt;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    contracts::support::MessageProvider,
    http::{HttpError, Request},
    support::MessageBag,
};

use super::{ValidationError, ValidationException};

/// 在业务校验中按字段收集错误，保留消息顺序。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct InvalidInput {
    errors: MessageBag,
    #[serde(skip)]
    form: Option<String>,
}

impl InvalidInput {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, field: impl Into<String>, message: impl Into<String>) -> &mut Self {
        self.errors.append(field, message);
        self
    }

    pub fn with(mut self, field: impl Into<String>, message: impl Into<String>) -> Self {
        self.add(field, message);
        self
    }

    pub fn errors(&self) -> &IndexMap<String, Vec<String>> {
        self.errors.messages()
    }

    pub fn is_empty(&self) -> bool {
        self.errors().is_empty()
    }

    pub fn for_form(mut self, form: impl Into<String>) -> Self {
        self.form = Some(form.into());
        self
    }

    pub fn form(&self) -> &str {
        self.form.as_deref().unwrap_or("default")
    }

    pub(crate) fn page_form(&self) -> String {
        if let Some(form) = &self.form {
            return form.clone();
        }
        crate::http::request_context::page_form().unwrap_or_else(|| "default".to_owned())
    }

    pub(crate) fn explicit_form(&self) -> Option<&str> {
        self.form.as_deref()
    }

    pub(crate) async fn request_form(request: &mut Request) -> Result<String, HttpError> {
        let submitted = request.input(Some("_form")).await?;
        Ok(submitted
            .as_ref()
            .and_then(form_name)
            .or_else(|| request.validated_form())
            .unwrap_or("default")
            .to_owned())
    }
}

pub(crate) fn submitted_form(input: &Value) -> Option<&str> {
    input.get("_form").and_then(form_name)
}

fn form_name(value: &Value) -> Option<&str> {
    value.as_str().filter(|form| !form.is_empty())
}

impl fmt::Display for InvalidInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&ValidationException::summarize(&self.errors, None))
    }
}

impl std::error::Error for InvalidInput {}

impl MessageProvider for InvalidInput {
    fn get_message_bag(&self) -> &MessageBag {
        &self.errors
    }
}

impl From<InvalidInput> for ValidationException {
    fn from(value: InvalidInput) -> Self {
        Self::new(value.errors).with_input_form(value.form)
    }
}

impl From<InvalidInput> for ValidationError {
    fn from(value: InvalidInput) -> Self {
        Self::Invalid(Box::new(value.into()))
    }
}

impl From<InvalidInput> for HttpError {
    fn from(value: InvalidInput) -> Self {
        ValidationError::from(value).into()
    }
}
