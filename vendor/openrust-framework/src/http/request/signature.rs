use crate::{
    http::HttpError,
    routing::{
        SignatureMode, SignatureQueryFilter,
        signed::{self, InvalidSignature},
    },
    support::facades::Url,
};

use super::Request;

impl Request {
    /// 校验绝对链接的签名及有效期。
    pub fn has_valid_signature(&self) -> bool {
        self.validate_signature(&[]).is_ok()
    }

    #[doc(hidden)]
    pub fn validate_signature(&self, ignore: &[String]) -> Result<(), InvalidSignature> {
        signed::validate(self, ignore, &[])
    }

    /// 显式选择绝对或相对模式，返回应用验签错误。
    pub fn try_has_valid_signature(&self, absolute: bool) -> Result<bool, HttpError> {
        self.has_valid_signature_while_ignoring(&[], absolute)
    }

    /// 校验不包含域名的相对 URL 签名。
    pub fn has_valid_relative_signature(&self) -> Result<bool, HttpError> {
        self.try_has_valid_signature(false)
    }

    /// 忽略指定查询参数后校验相对签名；被忽略的值不受签名保护。
    pub fn has_valid_relative_signature_while_ignoring<'a>(
        &self,
        ignore: impl Into<SignatureQueryFilter<'a>>,
    ) -> Result<bool, HttpError> {
        self.has_valid_signature_while_ignoring(ignore, false)
    }

    /// 仅使用当前请求的 URL 查询串验签，不将请求正文当作已签名输入。
    pub fn has_valid_signature_while_ignoring<'a>(
        &self,
        ignore: impl Into<SignatureQueryFilter<'a>>,
        absolute: bool,
    ) -> Result<bool, HttpError> {
        Url::has_valid_signature(
            self,
            if absolute {
                SignatureMode::Absolute
            } else {
                SignatureMode::Relative
            },
            ignore.into(),
        )
        .map_err(HttpError::from)
    }
}
