use std::{
    borrow::Cow,
    future::Future,
    ops::{Deref, DerefMut},
};

use serde::de::DeserializeOwned;

use crate::{
    contracts::validation::Factory as _,
    foundation::Precognition,
    http::{Body, HttpError, Request, native_rejection},
    support::{MessageBag, facades::Validator},
};

use super::{
    Data, RuleSet, Rules, Validate, ValidationError, ValidationException, ValidationFuture,
    decode_probe::InputProbe,
    decode_recovery,
    decoded_input::{self, DecodeFailure},
    submitted_form,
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

    /// 可用流式构造器追加规则，同时保留已有的 RuleSet 请求钩子。
    fn fluent_rules(
        &self,
        request: &mut Request,
        declared: Rules,
    ) -> impl Future<Output = Result<Rules, HttpError>> + Send {
        let rules = RuleSet::try_from(declared);
        let pending = rules.map(|rules| self.rules(request, rules));
        async move { Ok(pending?.await?.into()) }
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

impl<S: Send + Sync, T: DeserializeOwned + ValidatesRequest + Send> axum::extract::FromRequest<S>
    for Valid<T>
{
    type Rejection = axum::response::Response;

    async fn from_request(request: ::http::Request<Body>, _: &S) -> Result<Self, Self::Rejection> {
        Request::from(request)
            .validate_input::<T>()
            .await
            .map(Self)
            .map_err(native_rejection)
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

/// 已验证的输入及其按值持有的请求。
pub struct ValidRequest<T: ValidatesRequest> {
    input: T,
    request: Request,
}

impl<T: ValidatesRequest> ValidRequest<T> {
    pub const fn request(&self) -> &Request {
        &self.request
    }

    pub fn into_parts(self) -> (T, Request) {
        (self.input, self.request)
    }
}

impl<T: ValidatesRequest> Deref for ValidRequest<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.input
    }
}

impl<T: ValidatesRequest> DerefMut for ValidRequest<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.input
    }
}

impl<T: DeserializeOwned + ValidatesRequest + Send + 'static> crate::http::FromRequest
    for ValidRequest<T>
{
    const VALIDATES: bool = true;

    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        let input = request.validate_input::<T>().await?;
        let request = <Request as crate::http::FromRequest>::from_request(request).await?;
        Ok(Self { input, request })
    }
}

impl<S: Send + Sync, T: DeserializeOwned + ValidatesRequest + Send> axum::extract::FromRequest<S>
    for ValidRequest<T>
{
    type Rejection = axum::response::Response;

    async fn from_request(request: ::http::Request<Body>, _: &S) -> Result<Self, Self::Rejection> {
        let mut request = Request::from(request);
        let input = request
            .validate_input::<T>()
            .await
            .map_err(native_rejection)?;
        Ok(Self { input, request })
    }
}

/// 验证输入后保留对当前请求的独占借用。
pub struct BorrowedValidRequest<'a, T: ValidatesRequest> {
    input: T,
    request: &'a mut Request,
}

impl<'a, T: ValidatesRequest> BorrowedValidRequest<'a, T> {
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

impl<T: ValidatesRequest> Deref for BorrowedValidRequest<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.input
    }
}

impl<T: ValidatesRequest> DerefMut for BorrowedValidRequest<'_, T> {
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
        super::secret_paths::inspect_secrets_for::<T>(self);
        if !T::authorize(self).await? {
            return Err(HttpError::AuthorizationDenied(String::new()));
        }
        let declared = T::declared_rules()?;
        let json = self.has_json_content_type();
        if json {
            super::json_decimal::prepare::<T>(self).await?;
        }
        let mut data = Data::from_request(self).await?;
        if json {
            data.preserve_json_decimals::<T>(self);
        }
        let numbers = super::json_decimal::DeclaredNumbers::for_request::<T>(self, data.as_value());
        let lists = super::json_password_trace::ListOrders::default();
        super::secret_paths::remember_input_secrets::<T>(self, data.as_value());
        let form = submitted_form(data.as_value()).map_or_else(
            || Cow::Borrowed(T::form()),
            |form| Cow::Owned(form.to_owned()),
        );
        if self.is_precognitive() && self.headers().contains_key("precognition-validate-only") {
            let rules = self.filter_precognitive_rules(declared)?;
            let failures = match rules.precognitive.last() {
                Some((_, patterns)) => InputProbe::collect_selected::<T>(
                    &data,
                    json,
                    patterns.clone(),
                    &numbers,
                    &lists,
                )?,
                None => Vec::new(),
            };
            data.normalize_aliases::<T>(false);
            let errors = decode_errors(self, data, rules, &form, failures).await?;
            if !errors.is_empty() {
                let error =
                    ValidationException::new(errors).with_input_form(Some(form.into_owned()));
                return Err(HttpError::Validation(Box::new(error)));
            }
            return Err(Precognition::success().throw_response());
        }
        let input = decoded_input::decode_input::<T>(
            data.as_value(),
            json,
            Some(data.uploaded_files()),
            &numbers,
            &lists,
        );
        match input {
            Ok(input) => {
                let rules: RuleSet = input
                    .fluent_rules(self, declared.into())
                    .await?
                    .try_into()?;
                if rules
                    .fields
                    .iter()
                    .flat_map(|(_, rules)| rules)
                    .any(|rule| matches!(rule.0, super::rule::Kind::Confirmed(_)))
                {
                    data.enable_plain_confirmations();
                }
                data.normalize_decoded(&input);
                // 规则读取已解码的已提交字段，同时保留确认字段等辅助输入及缺失语义。
                data.overlay_projection(input.validation_data()?)?;
                run(self, data, rules, &form).await?;
                Precognition::abort(self)?;
                self.extensions_mut()
                    .insert(ValidatedForm(form.into_owned()));
                crate::http::request_context::refresh_page_form(self);
                Ok(input)
            }
            Err(failure) => {
                let mut unknown = Vec::new();
                let partial = decode_recovery::recover::<T>(
                    data.as_value(),
                    json,
                    Some(data.uploaded_files()),
                    &failure,
                    &mut unknown,
                    &numbers,
                    &lists,
                );
                let mut failures = InputProbe::collect::<T>(
                    data.as_value(),
                    json,
                    failure,
                    Some(data.uploaded_files()),
                    &numbers,
                    &lists,
                );
                failures.extend(unknown);
                // 恢复投影使用类型化键，规则路径仍映射到原始提交键。
                data.normalize_aliases::<T>(partial.is_some());
                if let Some(partial) = partial {
                    // 解码未完成时，只从动态规则读取应当隐藏的密码路径。
                    if let Ok(rules) = partial
                        .value
                        .fluent_rules(self, declared.clone().into())
                        .await
                        && let Ok(rules) = RuleSet::try_from(rules)
                    {
                        let _ = super::secret_paths::remember_rule_secrets(self, &rules, &data);
                    }
                    partial.overlay_projection(&mut data, &failures);
                }
                let errors = decode_errors(self, data, declared, &form, failures).await?;
                let error =
                    ValidationException::new(errors).with_input_form(Some(form.into_owned()));
                Err(HttpError::Validation(Box::new(error)))
            }
        }
    }
}

#[derive(Clone)]
struct ValidatedForm(String);

async fn decode_errors(
    request: &mut Request,
    data: Data,
    rules: RuleSet,
    form: &str,
    failures: Vec<DecodeFailure>,
) -> Result<MessageBag, HttpError> {
    let mut validator = request_validator(data, rules)?;
    validator.remember_decode_failures(&failures);
    let mut errors = match run_validator(request, &mut validator, form).await {
        Ok(()) => MessageBag::default(),
        Err(HttpError::Validation(error)) => error.errors().clone(),
        Err(error) => return Err(error),
    };
    validator.merge_decode_errors(&mut errors, failures);
    Ok(errors)
}

async fn run(
    request: &mut Request,
    data: Data,
    rules: RuleSet,
    form: &str,
) -> Result<(), HttpError> {
    let mut validator = request_validator(data, rules)?;
    run_validator(request, &mut validator, form).await
}

async fn run_validator(
    request: &mut Request,
    validator: &mut super::Validator,
    form: &str,
) -> Result<(), HttpError> {
    let validation: ValidationFuture<'_, _> = Box::pin(validator.validate_request(request));
    validation.await.map_err(|mut error| {
        if let ValidationError::Invalid(exception) = &mut error {
            exception.set_input_form(Some(form.to_owned()));
        }
        HttpError::from(error)
    })?;
    Ok(())
}

pub(super) fn request_validator(
    data: Data,
    rules: RuleSet,
) -> super::ValidationResult<super::Validator> {
    // 密码等嵌套验证器复用相同数据，只由请求验证器报告映射键冲突。
    let collisions = data.map_collisions().cloned().collect();
    let mut validator = if crate::support::facades::current_container().is_some() {
        Validator::make(data, rules)
    } else {
        super::Factory::default().make(data, rules, Default::default(), Default::default())
    }?;
    validator.map_collisions = collisions;
    Ok(validator)
}
