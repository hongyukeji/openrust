use std::borrow::Cow;

use serde::de::DeserializeOwned;

use crate::{
    http::{HttpError, Request},
    support::MessageBag,
};

use super::{Validate, ValidationException, decode_probe::InputProbe, decoded_input};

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
        let input = self.input(None).await?.unwrap_or_default();
        super::secret_paths::remember_input_secrets::<T>(self, &input);
        let json = self.has_json_content_type();
        match decoded_input::decode_input(Cow::Owned(input), json) {
            Ok(parsed) => Ok(parsed),
            Err(first) => {
                let input = self.input(None).await?.unwrap_or_default();
                let mut errors = MessageBag::default();
                for failure in InputProbe::collect::<T>(&input, json, first) {
                    failure.append_to(&mut errors);
                }
                Err(HttpError::Validation(Box::new(
                    ValidationException::new(errors).render_inline(),
                )))
            }
        }
    }
}
