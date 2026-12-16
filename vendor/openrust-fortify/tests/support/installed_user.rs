// 用户套件安装器生成的模型字段，生产骨架不带扩展列。
use openrust::{
    auth::{
        AuthFuture, AuthIdentifier, AuthResult, RememberToken,
        notifications::{ResetPassword, VerifyEmail},
    },
    contracts::auth::{Authenticatable, CanResetPassword, MustVerifyEmail},
    database::{Value, eloquent::casts::AttributeCast},
    hash::PasswordHash,
    model::{Model, model},
    time::Timestamp,
};

#[model(
    fillable = ["name", "email", "password"],
    casts = [
        ("email_verified_at", AttributeCast::DateTime),
        ("password", AttributeCast::Hashed),
    ],
 hidden = ["two_factor_secret", "two_factor_recovery_codes"],)]
#[derive(openrust::auth::Authenticatable)]
#[auth(manual_contract)]
pub struct User {
    #[serde(skip)]
    pub two_factor_secret: Option<String>,
    #[serde(skip)]
    pub two_factor_recovery_codes: Option<String>,
    #[serde(skip)]
    pub two_factor_confirmed_at: Option<openrust::time::Timestamp>,
    #[serde(skip)]
    pub credential_version: Option<u64>,
    #[serde(skip)]
    pub profile_photo_path: Option<String>,
    #[serde(skip)]
    pub profile_photo_disk: Option<String>,
    pub id: u64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: Option<PasswordHash>,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl From<&User> for openrust::mail::Address {
    fn from(user: &User) -> Self {
        Self {
            address: user.email.clone(),
            name: Some(user.name.clone()),
        }
    }
}

impl openrust::notification::ReceivesMail for User {
    fn mail_address(&self) -> Option<openrust::mail::Address> {
        (!self.email.trim().is_empty()).then(|| self.into())
    }
}

impl Authenticatable for User {
    fn get_auth_identifier_name(&self) -> &str {
        self.get_key_name()
    }
    fn get_auth_identifier(&self) -> AuthIdentifier {
        self.get_key()
            .and_then(|value| value.try_into().ok())
            .unwrap_or_else(|| AuthIdentifier::String(String::new()))
    }
    fn get_auth_password_name(&self) -> &str {
        User::PASSWORD.name()
    }
    fn get_auth_password(&self) -> Option<&str> {
        text(self.get_attribute(User::PASSWORD.name()))
    }
    fn get_remember_token(&self) -> Option<&str> {
        text(self.get_attribute(User::REMEMBER_TOKEN.name()))
    }
    fn set_remember_token(&mut self, token: Option<String>) {
        self.set_attribute(
            User::REMEMBER_TOKEN.name(),
            token.map_or(Value::Null, Value::Text),
        );
    }
    fn get_remember_token_name(&self) -> &str {
        User::REMEMBER_TOKEN.name()
    }
    fn get_auth_attribute(&self, name: &str) -> AuthResult<Option<Value>> {
        self.get_attribute_value(name).map_err(Into::into)
    }
    fn as_password_reset(&self) -> Option<&dyn CanResetPassword> {
        Some(self)
    }
    fn as_password_reset_mut(&mut self) -> Option<&mut dyn CanResetPassword> {
        Some(self)
    }
    fn as_email_verification(&self) -> Option<&dyn MustVerifyEmail> {
        Some(self)
    }
}

impl CanResetPassword for User {
    fn get_email_for_password_reset(&self) -> &str {
        text(self.get_attribute(Self::EMAIL.name())).unwrap_or_default()
    }

    fn send_password_reset_notification<'a>(
        &'a self,
        token: &'a str,
    ) -> AuthFuture<'a, AuthResult<()>> {
        Box::pin(async move { ResetPassword::new(token).send_to(self).await })
    }
}

impl MustVerifyEmail for User {
    fn get_email_verification_identifier(&self) -> AuthResult<AuthIdentifier> {
        self.get_key()
            .ok_or(openrust::auth::AuthError::InvalidIdentity)?
            .try_into()
    }
    fn has_verified_email(&self) -> bool {
        self.get_attribute(Self::EMAIL_VERIFIED_AT.name())
            .is_some_and(|value| *value != Value::Null)
    }

    fn mark_email_as_verified(&mut self) -> AuthFuture<'_, AuthResult<bool>> {
        Box::pin(self.set_verification(true))
    }

    fn mark_email_as_unverified(&mut self) -> AuthFuture<'_, AuthResult<bool>> {
        Box::pin(self.set_verification(false))
    }

    fn send_email_verification_notification(&self) -> AuthFuture<'_, AuthResult<()>> {
        Box::pin(VerifyEmail::send(self))
    }

    fn get_email_for_verification(&self) -> &str {
        self.get_email_for_password_reset()
    }
}

impl User {
    async fn set_verification(&mut self, verified: bool) -> AuthResult<bool> {
        openrust::auth::email_verification::set_verification(
            self,
            verified,
            Self::EMAIL.name(),
            Self::EMAIL_VERIFIED_AT.name(),
            Self::UPDATED_AT.name(),
        )
        .await
    }
}

fn text(value: Option<&Value>) -> Option<&str> {
    match value {
        Some(Value::Text(value)) => Some(value),
        _ => None,
    }
}
