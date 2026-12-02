use std::borrow::Cow;

use serde::de::DeserializeOwned;

use crate::http::{HttpError, Request};

use super::{Validate, ValidationException, decoded_input};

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
        decoded_input::decode_input(Cow::Owned(input), self.has_json_content_type()).map_err(
            |failure| {
                HttpError::Validation(Box::new(
                    ValidationException::new(failure.into_errors()).render_inline(),
                ))
            },
        )
    }
}
