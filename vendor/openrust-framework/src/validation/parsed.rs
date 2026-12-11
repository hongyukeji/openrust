use std::sync::Arc;

use serde::de::DeserializeOwned;

use crate::{
    http::{HttpError, Request},
    support::MessageBag,
};

use super::{
    Data, Validate, ValidationException, decode_probe::InputProbe, decoded_input,
    error_budget::ErrorBudget,
};

impl Request {
    /// 读取类型化请求输入，解码字段而不执行授权或验证规则。
    pub async fn parse<T: DeserializeOwned + Validate>(&mut self) -> Result<T, HttpError> {
        let multipart;
        let mut scalar;
        let json = self.has_json_content_type();
        if json {
            super::json_decimal::prepare::<T>(self).await?;
        }
        let (input, uploads) = if self.media_type()? == "multipart/form-data" {
            multipart = Data::from_request(self).await?;
            (multipart.as_value(), Some(multipart.uploaded_files()))
        } else {
            scalar = Arc::new(self.input(None).await?.unwrap_or_default());
            if json {
                super::json_decimal::preserve::<T>(self, &mut scalar);
            }
            (scalar.as_ref(), None)
        };
        let numbers = super::json_decimal::DeclaredNumbers::for_request::<T>(self, input);
        let lists = super::json_password_trace::ListOrders::default();
        super::secret_paths::remember_input_secrets::<T>(self, input);
        match decoded_input::decode_input(input, json, uploads, &numbers, &lists) {
            Ok(parsed) => Ok(parsed),
            Err(first) => {
                let mut failures =
                    InputProbe::collect::<T>(input, json, first.clone(), uploads, &numbers, &lists);
                super::decode_recovery::diagnose_unknown_fields::<T>(
                    input,
                    json,
                    uploads,
                    &first,
                    &mut failures,
                    &numbers,
                    &lists,
                );
                let mut errors = MessageBag::default();
                let mut budget = ErrorBudget::default();
                for failure in failures {
                    if budget.is_full(&errors) {
                        break;
                    }
                    failure.append_to(&mut errors, &mut budget);
                }
                Err(HttpError::Validation(Box::new(
                    ValidationException::new(errors).render_inline(),
                )))
            }
        }
    }
}
