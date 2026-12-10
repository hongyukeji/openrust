use crate::hash::PasswordHash;

use super::{AuthIdentifier, RememberToken};

#[diagnostic::on_unimplemented(
    message = "`{Self}` 无法转换为现有守卫的身份类型",
    label = "使用字符串、64 位以内整数、UUID 或 ULID 标识"
)]
pub trait AuthId {
    fn identifier(self) -> AuthIdentifier;
}

macro_rules! integer_identifiers {
    ($variant:ident, $wide:ty, $($source:ty),+ $(,)?) => {$(
        impl AuthId for $source {
            fn identifier(self) -> AuthIdentifier {
                AuthIdentifier::$variant(<$wide>::from(self))
            }
        }
    )+};
}

integer_identifiers!(Integer, i64, i8, i16, i32, i64);
integer_identifiers!(UnsignedInteger, u64, u8, u16, u32, u64);

impl AuthId for String {
    fn identifier(self) -> AuthIdentifier {
        AuthIdentifier::String(self)
    }
}

impl AuthId for uuid::Uuid {
    fn identifier(self) -> AuthIdentifier {
        AuthIdentifier::String(self.to_string())
    }
}

impl AuthId for ulid::Ulid {
    fn identifier(self) -> AuthIdentifier {
        AuthIdentifier::String(self.to_string())
    }
}

impl AuthId for AuthIdentifier {
    fn identifier(self) -> AuthIdentifier {
        self
    }
}

/// 派生得到的模型登录字段和凭据访问。
pub trait DerivedAuthenticatable {
    const USERNAME: Option<&'static str>;
    const EMAIL: Option<&'static str> = None;

    fn set_password(&mut self, password: PasswordHash);
    fn set_remember_token(&mut self, token: String);
}

#[diagnostic::on_unimplemented(
    message = "`{Self}` 无法作为认证密码字段",
    label = "使用 PasswordHash 或 Option<PasswordHash>"
)]
pub trait PasswordField {
    fn password(&self) -> Option<&PasswordHash>;
    fn set_password(&mut self, password: PasswordHash);
}

impl PasswordField for PasswordHash {
    fn password(&self) -> Option<&PasswordHash> {
        Some(self)
    }

    fn set_password(&mut self, password: PasswordHash) {
        *self = password;
    }
}

impl PasswordField for Option<PasswordHash> {
    fn password(&self) -> Option<&PasswordHash> {
        self.as_ref()
    }

    fn set_password(&mut self, password: PasswordHash) {
        *self = Some(password);
    }
}

#[diagnostic::on_unimplemented(
    message = "`{Self}` 无法作为记住登录令牌字段",
    label = "使用 RememberToken 或 Option<RememberToken>"
)]
pub trait RememberTokenField {
    fn token(&self) -> Option<&str>;
    fn set_token(&mut self, token: Option<String>);
}

impl RememberTokenField for RememberToken {
    fn token(&self) -> Option<&str> {
        Some(self.as_str())
    }

    fn set_token(&mut self, token: Option<String>) {
        *self = token.unwrap_or_default().into();
    }
}

impl RememberTokenField for Option<RememberToken> {
    fn token(&self) -> Option<&str> {
        self.as_ref().map(RememberToken::as_str)
    }

    fn set_token(&mut self, token: Option<String>) {
        *self = token.map(RememberToken::from);
    }
}

/// 由邮箱验证派生实现，并由会话守卫发现。
pub trait DerivedMustVerifyEmail {}

#[diagnostic::on_unimplemented(
    message = "`{Self}` 无法作为邮箱验证状态字段",
    label = "使用 bool 或可选的 Timestamp、civil::DateTime、ZonedDateTime"
)]
pub trait EmailVerifiedField {
    fn verified(&self) -> bool;
    fn verify(&mut self);
}

impl EmailVerifiedField for bool {
    fn verified(&self) -> bool {
        *self
    }

    fn verify(&mut self) {
        *self = true;
    }
}

fn verification_time() -> jiff::Zoned {
    crate::support::Date::now(None)
        .map(|date| date.as_date_time().clone())
        .unwrap_or_else(|_| {
            let owner = crate::support::facades::current_container();
            crate::support::utc_now_for(owner.as_deref()).to_zoned(jiff::tz::TimeZone::UTC)
        })
}

macro_rules! optional_verification_time {
    ($($time:ty => $value:expr),+ $(,)?) => {$(
        impl EmailVerifiedField for Option<$time> {
            fn verified(&self) -> bool {
                self.is_some()
            }

            fn verify(&mut self) {
                *self = Some(($value)(verification_time()));
            }
        }
    )+};
}

optional_verification_time!(
    jiff::Timestamp => |time: jiff::Zoned| time.timestamp(),
    jiff::civil::DateTime => |time: jiff::Zoned| time.datetime(),
    jiff::Zoned => |time| time,
);
