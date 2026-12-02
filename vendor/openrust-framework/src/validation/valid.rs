use std::{
    borrow::Cow,
    future::Future,
    ops::{Deref, DerefMut},
};

use serde::de::DeserializeOwned;

use crate::{
    foundation::Precognition,
    http::{HttpError, Request},
    support::{MessageBag, facades::Validator},
};

use super::{
    Data, RuleSet, Validate, ValidationError, ValidationException, ValidationFuture, decoded_input,
};

/// 声明哪些请求可以提交当前输入，及需要根据请求追加的规则。
#[diagnostic::on_unimplemented(
    message = "`{Self}` 没有声明提交授权",
    note = "实现 ValidatesRequest，或使用 #[validate(anyone)] 或 #[validate(authenticated)]"
)]
pub trait ValidatesRequest: Validate {
    fn authorize(request: &mut Request) -> impl Future<Output = Result<bool, HttpError>> + Send;

    fn rules(
        &self,
        request: &mut Request,
        declared: RuleSet,
    ) -> impl Future<Output = Result<RuleSet, HttpError>> + Send {
        let _ = (self, request);
        std::future::ready(Ok(declared))
    }
}

/// 通过授权、解码和规则验证的请求输入。
#[derive(Debug)]
pub struct Valid<T: ValidatesRequest>(pub T);

impl<T: ValidatesRequest> Valid<T> {
    pub fn into_inner(self) -> T {
        self.0
    }
}

impl<T: ValidatesRequest> Deref for Valid<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: ValidatesRequest> DerefMut for Valid<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

/// 验证输入后保留对当前请求的独占借用。
pub struct ValidRequest<'a, T: ValidatesRequest> {
    input: T,
    request: &'a mut Request,
}

impl<'a, T: ValidatesRequest> ValidRequest<'a, T> {
    pub(crate) async fn from_request(request: &'a mut Request) -> Result<Self, HttpError>
    where
        T: DeserializeOwned + Send,
    {
        let input = request.validate_input().await?;
        Ok(Self { input, request })
    }

    pub fn request(&self) -> &Request {
        self.request
    }

    pub fn request_mut(&mut self) -> &mut Request {
        self.request
    }

    pub fn into_parts(self) -> (T, &'a mut Request) {
        (self.input, self.request)
    }
}

impl<T: ValidatesRequest> Deref for ValidRequest<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.input
    }
}

impl<T: ValidatesRequest> DerefMut for ValidRequest<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.input
    }
}

impl Request {
    pub(crate) fn validated_form(&self) -> Option<&str> {
        self.extensions()
            .get::<ValidatedForm>()
            .map(|form| form.0.as_str())
    }

    /// 先授权，再从当前请求解码并验证类型声明的输入。
    pub async fn validate_input<T: DeserializeOwned + ValidatesRequest + Send>(
        &mut self,
    ) -> Result<T, HttpError> {
        if !T::authorize(self).await? {
            return Err(HttpError::AuthorizationDenied(String::new()));
        }
        let declared = T::declared_rules()?;
        let mut data = Data::from_request(self).await?;
        let form = data
            .as_value()
            .get("_form")
            .and_then(serde_json::Value::as_str)
            .filter(|form| !form.is_empty())
            .map_or_else(
                || Cow::Borrowed(T::form()),
                |form| Cow::Owned(form.to_owned()),
            );
        if self.is_precognitive() && self.headers().contains_key("precognition-validate-only") {
            let rules = self.filter_precognitive_rules(declared)?;
            run(self, data, rules, &form).await?;
            return Err(Precognition::success().throw_response());
        }
        let input: Result<T, MessageBag> = decoded_input::decode_request(
            Cow::Borrowed(data.as_value()),
            self.has_json_content_type(),
        );
        match input {
            Ok(input) => {
                let rules = input.rules(self, declared).await?;
                // 规则读取已解码的已提交字段，同时保留确认字段等辅助输入及缺失语义。
                if let Some(submitted) = data.as_value().as_object() {
                    let projection = input.validation_data()?;
                    if let Some(fields) = projection.as_value().as_object() {
                        let mut values = submitted.clone();
                        for (key, value) in fields {
                            if let Some(submitted) = values.get_mut(key) {
                                *submitted = value.clone();
                            }
                        }
                        data.replace(serde_json::Value::Object(values))?;
                    }
                }
                run(self, data, rules, &form).await?;
                Precognition::abort(self)?;
                self.extensions_mut()
                    .insert(ValidatedForm(form.into_owned()));
                Ok(input)
            }
            Err(errors) => {
                let mut output = match run(self, data, declared, &form).await {
                    Ok(()) => MessageBag::default(),
                    Err(HttpError::Validation(error)) => error.errors().clone(),
                    Err(error) => return Err(error),
                };
                for (key, messages) in errors.messages() {
                    if !output.has(key.as_str()) {
                        for message in messages {
                            output.add(key, message);
                        }
                    }
                }
                let error = ValidationException::new(output).for_form(form);
                Err(HttpError::Validation(Box::new(error)))
            }
        }
    }
}

#[derive(Clone)]
struct ValidatedForm(String);

async fn run(
    request: &mut Request,
    data: Data,
    rules: RuleSet,
    form: &str,
) -> Result<(), HttpError> {
    let mut validator = Validator::make(data, rules)?;
    let validation: ValidationFuture<'_, _> = Box::pin(validator.validate_request(request));
    validation.await.map_err(|mut error| {
        if let ValidationError::Invalid(exception) = &mut error {
            exception.error_bag(form);
        }
        HttpError::from(error)
    })?;
    Ok(())
}
