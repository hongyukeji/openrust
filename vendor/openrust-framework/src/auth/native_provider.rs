use std::{
    future::Future,
    marker::PhantomData,
    sync::{Arc, Weak},
};

use crate::{
    container::Container,
    contracts::{
        auth::{Authenticatable as LegacyUser, UserProvider as LegacyProvider},
        container::Container as _,
        hashing::Hasher,
    },
    database::Value,
    hash::{HashOptions, PasswordHash},
};

use super::{
    AuthError, AuthFuture, AuthIdentifier, AuthResult, Authenticatable, Credentials,
    authenticated::typed_user, providers,
};

/// 为会话守卫读取用户并保存凭据的类型化应用服务。
pub trait UserProvider: Send + Sync + 'static {
    type User: Authenticatable + LegacyUser;

    fn find(
        &self,
        id: &<Self::User as Authenticatable>::Id,
    ) -> impl Future<Output = AuthResult<Option<Self::User>>> + Send;

    fn find_for_login(
        &self,
        login: &str,
    ) -> impl Future<Output = AuthResult<Option<Self::User>>> + Send;

    /// 按邮箱查找可重置密码的用户。使用其他登录字段的提供器须实现邮箱查找。
    fn find_by_email(
        &self,
        email: &str,
    ) -> impl Future<Output = AuthResult<Option<Self::User>>> + Send {
        async move {
            if Self::User::LOGIN_FIELD != "email" {
                return Err(AuthError::Configuration(
                    "使用非邮箱登录字段的用户提供器须实现 find_by_email",
                ));
            }
            self.find_for_login(email).await
        }
    }

    /// 按旧用户凭据有条件地保存新哈希，防止覆盖已完成的其他凭据更新。
    fn update_password(
        &self,
        user: &Self::User,
        password: &PasswordHash,
    ) -> impl Future<Output = AuthResult<()>> + Send;

    fn update_remember_token(
        &self,
        user: &Self::User,
        token: &str,
    ) -> impl Future<Output = AuthResult<()>> + Send;

    /// 仅在存储中的邮箱仍与给定用户一致时写入。已验证记录应保持原状态。
    fn mark_email_as_verified(
        &self,
        _user: &Self::User,
    ) -> impl Future<Output = AuthResult<()>> + Send {
        std::future::ready(Err(AuthError::Configuration(
            "用户提供器未实现邮箱验证写入",
        )))
    }

    #[doc(hidden)]
    fn __resolve(container: Arc<Container>) -> impl Future<Output = AuthResult<Arc<Self>>> + Send
    where
        Self: Sized,
    {
        async move { Ok(container.make_async::<Self>().await?) }
    }
}

/// 擦除具体服务类型后保留用户类型的提供器接口。
pub trait Provider<U: Authenticatable>: Send + Sync {
    fn find<'a>(&'a self, id: &'a U::Id) -> AuthFuture<'a, AuthResult<Option<U>>>;
    fn find_for_login<'a>(&'a self, login: &'a str) -> AuthFuture<'a, AuthResult<Option<U>>>;
    fn find_by_email<'a>(&'a self, email: &'a str) -> AuthFuture<'a, AuthResult<Option<U>>> {
        Box::pin(async move {
            if U::LOGIN_FIELD != "email" {
                return Err(AuthError::Configuration(
                    "使用非邮箱登录字段的用户提供器须实现 find_by_email",
                ));
            }
            self.find_for_login(email).await
        })
    }
    fn update_password<'a>(
        &'a self,
        user: &'a U,
        password: &'a PasswordHash,
    ) -> AuthFuture<'a, AuthResult<()>>;
    fn update_remember_token<'a>(
        &'a self,
        user: &'a U,
        token: &'a str,
    ) -> AuthFuture<'a, AuthResult<()>>;
    fn mark_email_as_verified<'a>(&'a self, user: &'a U) -> AuthFuture<'a, AuthResult<()>>;
}

impl<P: UserProvider> Provider<P::User> for P {
    fn find<'a>(
        &'a self,
        id: &'a <P::User as Authenticatable>::Id,
    ) -> AuthFuture<'a, AuthResult<Option<P::User>>> {
        Box::pin(UserProvider::find(self, id))
    }

    fn find_for_login<'a>(&'a self, login: &'a str) -> AuthFuture<'a, AuthResult<Option<P::User>>> {
        Box::pin(UserProvider::find_for_login(self, login))
    }

    fn find_by_email<'a>(&'a self, email: &'a str) -> AuthFuture<'a, AuthResult<Option<P::User>>> {
        Box::pin(UserProvider::find_by_email(self, email))
    }

    fn update_password<'a>(
        &'a self,
        user: &'a P::User,
        password: &'a PasswordHash,
    ) -> AuthFuture<'a, AuthResult<()>> {
        Box::pin(UserProvider::update_password(self, user, password))
    }

    fn update_remember_token<'a>(
        &'a self,
        user: &'a P::User,
        token: &'a str,
    ) -> AuthFuture<'a, AuthResult<()>> {
        Box::pin(UserProvider::update_remember_token(self, user, token))
    }

    fn mark_email_as_verified<'a>(&'a self, user: &'a P::User) -> AuthFuture<'a, AuthResult<()>> {
        Box::pin(UserProvider::mark_email_as_verified(self, user))
    }
}

pub(super) struct NativeProvider<P> {
    owner: Weak<Container>,
    service: PhantomData<fn() -> P>,
}

impl<P: UserProvider> NativeProvider<P> {
    pub(super) fn new(owner: Weak<Container>) -> Self {
        Self {
            owner,
            service: PhantomData,
        }
    }

    fn container(&self) -> AuthResult<Arc<Container>> {
        self.owner
            .upgrade()
            .ok_or(AuthError::Configuration("用户提供器的应用作用域"))
    }

    async fn provider(&self) -> AuthResult<Arc<dyn Provider<P::User>>> {
        Ok(P::__resolve(self.container()?).await?)
    }

    async fn find(
        provider: &dyn Provider<P::User>,
        id: &AuthIdentifier,
    ) -> AuthResult<Option<Box<dyn LegacyUser>>> {
        let Ok(typed_id) = serde_json::from_value(serde_json::to_value(id)?) else {
            return Ok(None);
        };
        Ok(provider
            .find(&typed_id)
            .await?
            .filter(|user| providers::same_identity(id, &user.get_auth_identifier()))
            .map(|user| Box::new(user) as Box<dyn LegacyUser>))
    }
}

impl<P: UserProvider> LegacyProvider for NativeProvider<P> {
    fn password_reset_email_field(&self) -> Option<&'static str> {
        P::User::password_reset_email_field()
    }

    fn find_by_email<'a>(
        &'a self,
        email: &'a str,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn LegacyUser>>>> {
        Box::pin(async move {
            Ok(self
                .provider()
                .await?
                .find_by_email(email)
                .await?
                .map(|user| Box::new(user) as Box<dyn LegacyUser>))
        })
    }

    fn retrieve_by_id<'a>(
        &'a self,
        id: &'a AuthIdentifier,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn LegacyUser>>>> {
        Box::pin(async move { Self::find(self.provider().await?.as_ref(), id).await })
    }

    fn retrieve_by_token<'a>(
        &'a self,
        id: &'a AuthIdentifier,
        token: &'a str,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn LegacyUser>>>> {
        Box::pin(async move {
            Ok(self
                .retrieve_by_id(id)
                .await?
                .filter(|user| providers::matches_token(user.as_ref(), token)))
        })
    }

    fn update_remember_token<'a>(
        &'a self,
        user: &'a mut dyn LegacyUser,
        token: &'a str,
    ) -> AuthFuture<'a, AuthResult<()>> {
        Box::pin(async move {
            self.provider()
                .await?
                .update_remember_token(typed_user::<P::User>(user)?, token)
                .await?;
            user.set_remember_token(Some(token.to_owned()));
            Ok(())
        })
    }

    fn retrieve_by_credentials<'a>(
        &'a self,
        credentials: &'a Credentials,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn LegacyUser>>>> {
        Box::pin(async move {
            if credentials.fields().len() != 1 {
                return Ok(None);
            }
            let Some(Value::Text(login)) = credentials.fields().get(P::User::LOGIN_FIELD) else {
                return Ok(None);
            };
            Ok(self
                .provider()
                .await?
                .find_for_login(login)
                .await?
                .map(|user| Box::new(user) as Box<dyn LegacyUser>))
        })
    }

    fn validate_credentials<'a>(
        &'a self,
        user: &'a dyn LegacyUser,
        credentials: &'a Credentials,
    ) -> AuthFuture<'a, AuthResult<bool>> {
        Box::pin(async move {
            let hasher = self.container()?.make::<dyn Hasher>()?;
            providers::validate(hasher.as_ref(), user, credentials).await
        })
    }

    fn rehash_password_if_required<'a>(
        &'a self,
        user: &'a mut dyn LegacyUser,
        credentials: &'a Credentials,
        force: bool,
    ) -> AuthFuture<'a, AuthResult<()>> {
        Box::pin(async move {
            let Some(old) = user.get_auth_password() else {
                return Ok(());
            };
            let hasher = self.container()?.make::<dyn Hasher>()?;
            let options = HashOptions::default();
            if force || hasher.needs_rehash(old, &options)? {
                let hash = hasher
                    .make(credentials.password().as_bytes(), &options)
                    .await?;
                self.provider()
                    .await?
                    .update_password(typed_user::<P::User>(user)?, &PasswordHash::from(hash))
                    .await?;
            }
            Ok(())
        })
    }

    fn update_password_hash<'a>(
        &'a self,
        user: &'a dyn LegacyUser,
        hash: &'a str,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn LegacyUser>>>> {
        Box::pin(async move {
            let provider = self.provider().await?;
            provider
                .update_password(typed_user::<P::User>(user)?, &PasswordHash::from(hash))
                .await?;
            Self::find(provider.as_ref(), &user.get_auth_identifier()).await
        })
    }

    fn verify_email<'a>(
        &'a self,
        user: &'a dyn LegacyUser,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn LegacyUser>>>> {
        Box::pin(async move {
            let provider = self.provider().await?;
            provider
                .mark_email_as_verified(typed_user::<P::User>(user)?)
                .await?;
            Self::find(provider.as_ref(), &user.get_auth_identifier()).await
        })
    }
}
