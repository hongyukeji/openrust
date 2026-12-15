//! Authentication drivers, user providers, and authorization.

#[doc(hidden)]
#[path = "derive_support.rs"]
pub mod __private;
pub mod access;
mod auth_manager;
mod auth_service_provider;
mod authenticated;
mod basic;
pub(crate) mod configuration;
pub(crate) mod console;
mod credential_scope;
mod database_user_provider;
mod eloquent_user_provider;
pub mod email_verification;
pub mod events;
pub mod guard;
pub mod listeners;
pub mod middleware;
mod model_class;
mod model_users;
pub use model_users::Users;
mod native_authenticatable;
pub(crate) mod native_email_verification;
mod native_passwords;
mod native_provider;
mod native_request_guard;
pub mod notifications;
pub(crate) mod pages;
pub mod passwords;
#[doc(hidden)]
pub mod policy_method;
mod remember_token;
mod request_guard;
pub(crate) mod session_fingerprint;
mod session_guard;
pub mod social;
mod token_guard;

use std::{future::Future, pin::Pin};

/// Configuration class reference with a compiled Eloquent authentication factory.
/// `model!(crate::app::models::User)` corresponds to PHP's `User::class`.
pub use crate::__auth_model as model;
pub use crate::session::USER_ID_KEY;
pub use auth_manager::AuthManager;
pub use auth_service_provider::AuthServiceProvider;
pub use authenticated::Authenticated;
pub use configuration::{AuthConfig, Registry, SessionUsers};
pub use database_user_provider::{DatabaseUser, DatabaseUserProvider};
pub use eloquent_user_provider::EloquentUserProvider;
pub use guard::{AuthCache, AuthenticateVia, PendingAttempt, PendingLogin, RequestUser};
#[doc(hidden)]
pub use inventory as __inventory;
pub use middleware::{Authenticate, RedirectIfAuthenticated, RequireVerifiedEmail};
#[doc(hidden)]
pub use model_class::ModelClass as __ModelClass;
pub use native_authenticatable::{Authenticatable, id_string};
#[doc(hidden)]
pub use native_email_verification::__VerifiedUser;
pub use native_email_verification::{
    EmailVerification, InvalidVerificationLink, MustVerifyEmail, VerificationEmail, verify_of,
};
pub use native_passwords::{Passwords, ResetPasswordEmail};
pub use native_provider::{Provider, UserProvider};
#[doc(hidden)]
pub use native_request_guard::__authenticated;
pub(crate) use native_request_guard::insert_test_actor;
pub use native_request_guard::user_id;
pub use openrust_routing_macros::auth_page as page;
pub use openrust_routing_macros::policy;
pub use openrust_routing_macros::{Authenticatable, MustVerifyEmail};
#[doc(hidden)]
pub use pages::{__Page, __PageKind};
pub use pages::{Page, Pages};
pub use policy_method::{Ability, Access, Authorizable, Decision};
pub use remember_token::RememberToken;
pub use request_guard::RequestGuard;
pub use session_guard::SessionGuard;
pub use token_guard::TokenGuard;

/// An asynchronous authentication or authorization operation.
pub type AuthFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub use identity::{AuthError, AuthIdentifier, Credentials};

/// An authentication operation's result.
pub type AuthResult<T> = Result<T, AuthError>;

mod facade;
mod identity;
mod providers;
pub use facade::Auth;

/// 拒绝访客。浏览器可跳转到已登记的登录页，JSON 请求保留 401。
#[track_caller]
pub fn unauthenticated() -> crate::Error {
    crate::Error::new(
        crate::http::StatusCode::UNAUTHORIZED,
        crate::http::HttpError::Unauthenticated,
    )
}

/// 用当前密钥或轮换前的密钥校验完整的十六进制 HMAC-SHA256 签名。
pub fn signed(encrypter: &crate::encryption::Encrypter, value: &[u8], signature: &str) -> bool {
    let mut tag = [0_u8; 32];
    hex::decode_to_slice(signature, &mut tag).is_ok() && signed_bytes(encrypter, value, &tag)
}

fn signed_bytes(encrypter: &crate::encryption::Encrypter, value: &[u8], tag: &[u8]) -> bool {
    use aws_lc_rs::hmac;

    encrypter.keys().any(|secret| {
        let key = hmac::Key::new(hmac::HMAC_SHA256, secret);
        hmac::verify(&key, value, tag).is_ok()
    })
}

pub(crate) fn logged_user(
    attributes: &crate::http::RequestAttributes,
    default: &str,
) -> Option<std::sync::Arc<dyn crate::contracts::auth::Authenticatable>> {
    session_guard::AuthContext::logged_user(attributes, default)
}

pub(crate) fn reset_request(request: &mut crate::http::Request) {
    request
        .attributes()
        .remove(std::any::type_name::<session_guard::AuthContext>());
    #[cfg(feature = "sanctum")]
    request
        .parts_mut()
        .extensions
        .remove::<crate::sanctum::RequestTokens>();
    request
        .parts_mut()
        .extensions
        .remove::<session_guard::AuthContext>();
}
