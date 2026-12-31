use std::{
    any::{Any, TypeId},
    marker::PhantomData,
    sync::Arc,
};

use subtle::ConstantTimeEq as _;

use crate::{
    http::HttpError,
    mail::{
        Address, Mail, MailError, MailResult, Mailable,
        mailables::{Content, Envelope},
    },
    support::facades::{Lang, RequestHandle},
};

use super::{
    __private::DerivedMustVerifyEmail,
    Authenticatable,
    guard::session_for,
    notifications::{email_hash, verification_url},
};

const VERIFICATION_MINUTES: u64 = 60;
const VERIFICATION_VIEW: &str = "auth::verify-email";

pub(crate) const VIEWS: &[(&str, &str)] = &[
    (
        "verify-email",
        include_str!("resources/views/verify-email.blade.html"),
    ),
    (
        "reset-password",
        include_str!("resources/views/reset-password.blade.html"),
    ),
];

/// 需要验证邮箱的用户。使用派生将类型登记到认证管线。
pub trait MustVerifyEmail: Authenticatable + DerivedMustVerifyEmail {
    fn email_for_verification(&self) -> &str;
    fn has_verified_email(&self) -> bool;
}

#[doc(hidden)]
pub struct __VerifiedUser {
    pub user: fn() -> TypeId,
    pub verified: fn(&dyn Any) -> bool,
    pub verify: fn(&mut dyn Any),
}

inventory::collect!(__VerifiedUser);

fn registration(user_type: TypeId) -> Option<&'static __VerifiedUser> {
    inventory::iter::<__VerifiedUser>
        .into_iter()
        .find(|entry| (entry.user)() == user_type)
}

pub(super) fn verified(user: &dyn crate::contracts::auth::Authenticatable) -> bool {
    if let Some(legacy) = user.as_email_verification() {
        return legacy.has_verified_email();
    }
    let user = user.wrapped_auth_user().unwrap_or(user);
    registration(user.type_id()).is_none_or(|entry| (entry.verified)(user))
}

pub(super) fn verifies_email<U: 'static>() -> bool {
    registration(TypeId::of::<U>()).is_some()
}

/// 取得写回该类型内存验证状态的操作。数据持久化由用户提供器负责。
pub fn verify_of<U: 'static>() -> Option<fn(&mut dyn Any)> {
    registration(TypeId::of::<U>()).map(|entry| entry.verify)
}

/// 当前登录身份与签名链接中的标识或邮箱不匹配。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidVerificationLink;

impl InvalidVerificationLink {
    pub(crate) const MESSAGE: &'static str = "此邮箱验证链接不适用于当前用户。";
}

impl std::fmt::Display for InvalidVerificationLink {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(Self::MESSAGE)
    }
}

impl std::error::Error for InvalidVerificationLink {}

impl From<InvalidVerificationLink> for HttpError {
    fn from(error: InvalidVerificationLink) -> Self {
        Self::InvalidVerificationLink(error)
    }
}

/// Web 路由的处理器参数，用于发送和核验当前应用中的类型化邮箱验证链接。
pub struct EmailVerification<U: MustVerifyEmail> {
    request: Arc<RequestHandle>,
    user: PhantomData<fn() -> U>,
}

impl<U: MustVerifyEmail> std::fmt::Debug for EmailVerification<U> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EmailVerification")
            .finish_non_exhaustive()
    }
}

impl<U: MustVerifyEmail> EmailVerification<U> {
    pub(crate) fn current() -> Result<Self, HttpError> {
        Ok(Self::for_request(RequestHandle::for_current_request()?))
    }

    pub(super) fn for_request(request: Arc<RequestHandle>) -> Self {
        Self {
            request,
            user: PhantomData,
        }
    }

    /// 向尚未验证的用户发送验证邮件，使用应用的默认邮件队列。
    pub async fn send_link(&self, user: &U) -> Result<(), HttpError>
    where
        for<'a> &'a U: Into<Address>,
    {
        if !user.has_verified_email() {
            Mail::to(user)?
                .queue(
                    &VerificationEmail {
                        url: self.url(user)?,
                    },
                    Default::default(),
                    None,
                )
                .await?;
        }
        Ok(())
    }

    /// 生成指向 verify_email 标记处理器、有效期为 60 分钟的绝对签名链接。
    pub fn url(&self, user: &U) -> Result<String, HttpError> {
        let id = super::id_string(&user.auth_id())?;
        Ok(self.request.with(|_| {
            verification_url(
                id,
                user.email_for_verification(),
                VERIFICATION_MINUTES,
                true,
            )
        })??)
    }

    /// 校验当前请求，调用会话用户提供器并返回刷新后的用户。
    pub async fn verify(&self) -> Result<U, HttpError> {
        self.request
            .with_async(|request| {
                Box::pin(async move { session_for::<U>(request)?.verify_email::<U>().await })
            })
            .await
    }
}

pub(super) fn matches_link(request: &crate::http::Request, id: &str, email: &str) -> bool {
    let matches = |name, expected: &str| {
        let actual = request.route(name).unwrap_or_default();
        bool::from(actual.as_bytes().ct_eq(expected.as_bytes()))
    };
    matches("id", id) & matches("hash", &email_hash(email))
}

/// 邮箱验证邮件，可使用独立的邮件投递接口发送。
#[derive(Debug, Clone)]
pub struct VerificationEmail {
    pub url: String,
}

impl Mailable for VerificationEmail {
    fn envelope(&self) -> MailResult<Envelope> {
        let subject = Lang::get("Verify your email address", &Default::default(), None).map_err(
            |source| MailError::Composition {
                source: Box::new(source),
            },
        )?;
        Ok(Envelope {
            subject,
            ..Default::default()
        })
    }

    fn content(&self) -> MailResult<Content> {
        Ok(Content {
            markdown: Some(VERIFICATION_VIEW.into()),
            with: [
                ("url".to_owned(), self.url.clone().into()),
                ("minutes".to_owned(), VERIFICATION_MINUTES.into()),
            ]
            .into(),
            ..Default::default()
        })
    }
}
