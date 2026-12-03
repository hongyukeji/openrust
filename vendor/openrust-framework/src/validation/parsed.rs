use std::sync::Arc;

use serde::de::DeserializeOwned;

use crate::{
    http::{HttpError, Request},
    support::MessageBag,
};

use super::{Data, Validate, ValidationException, decode_probe::InputProbe, decoded_input};

/// 可用于类型化请求读取的结构化输入。
#[diagnostic::on_unimplemented(
    message = "`{Self}` 未声明为类型化请求输入",
    note = "使用 #[openrust::input]，或派生 Deserialize 和 Validate"
)]
pub trait FromInput: DeserializeOwned + Validate {}

impl<T: DeserializeOwned + Validate> FromInput for T {}

impl Request {
    /// 读取类型化请求输入，解码字段而不执行授权或验证规则。
    pub async fn parse<T: FromInput>(&mut self) -> Result<T, HttpError> {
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
        super::secret_paths::remember_input_secrets::<T>(self, input);
        match decoded_input::decode_input(input, json, uploads) {
            Ok(parsed) => Ok(parsed),
            Err(first) => {
                let mut unknown = Vec::new();
                let _ = super::decode_recovery::recover::<T>(
                    input,
                    json,
                    uploads,
                    &first,
                    &mut unknown,
                );
                let mut errors = MessageBag::default();
                for failure in InputProbe::collect::<T>(input, json, first, uploads)
                    .into_iter()
                    .chain(unknown)
                {
                    failure.append_to(&mut errors);
                }
                Err(HttpError::Validation(Box::new(
                    ValidationException::new(errors).render_inline(),
                )))
            }
        }
    }
}
