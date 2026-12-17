use std::sync::Arc;

use crate::{
    container::Container,
    contracts::{
        auth::{Authenticatable as LegacyUser, UserProvider as LegacyProvider},
        container::Container as _,
        hashing::Hasher,
    },
    database::{DatabaseManager, eloquent::Model},
    hash::PasswordHash,
};

use super::{
    __private::DerivedAuthenticatable, AuthError, AuthManager, Authenticatable,
    EloquentUserProvider, UserProvider, authenticated::typed_user,
};

/// 使用模型查询和受保护的凭据更新提供类型化会话用户。
///
/// 认证标识的类型必须与模型主键一致。下面的模型以字符串为主键，
/// 但将数字字段指定为认证标识，因此无法注册为会话提供器。
///
/// ```compile_fail,E0271
/// use openrust::{auth::{AuthConfig, Authenticatable, RememberToken}, hash::PasswordHash, model::{model, Users}};
///
/// #[model(table = "members")]
/// #[derive(Authenticatable)]
/// struct Member {
///     #[key]
///     code: String,
///     #[auth(id)]
///     number: u64,
///     email: String,
///     #[serde(skip)]
///     password: PasswordHash,
///     #[serde(skip)]
///     remember_token: Option<RememberToken>,
/// }
///
/// AuthConfig::default().session::<Users<Member>>();
/// ```
pub struct Users<M>(EloquentUserProvider<M>);

impl<M> std::fmt::Debug for Users<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Users<{}>", std::any::type_name::<M>())
    }
}

impl<M> UserProvider for Users<M>
where
    M: Model + Authenticatable<Id = <M as Model>::Key> + LegacyUser + DerivedAuthenticatable,
    M::Key: serde::Serialize + PartialEq,
{
    type User = M;

    fn __register_model(manager: &AuthManager) -> Option<&'static str> {
        let model = std::any::type_name::<M>();
        manager.register_model::<M>(model);
        Some(model)
    }

    fn __id_column() -> &'static str {
        M::metadata().primary_key_name()
    }

    async fn __resolve(container: Arc<Container>) -> crate::Result<Arc<Self>> {
        let manager = container.make::<AuthManager>()?;
        let configured = manager.config().get("auth.providers.users.connection");
        let prototype = M::from_state(Default::default());
        let name = configured
            .as_ref()
            .and_then(|value| value.as_str())
            .or_else(|| prototype.get_connection_name());
        let connection = container.make::<DatabaseManager>()?.connection(name)?;
        let hasher = container.make::<dyn Hasher>()?;
        Ok(Arc::new(Self(
            EloquentUserProvider::new(connection, hasher).with_primary_reads(true),
        )))
    }

    async fn find(&self, id: &<M as Authenticatable>::Id) -> crate::Result<Option<M>> {
        let key = serde_json::from_value(serde_json::to_value(id)?)?;
        let user = self.0.retrieve_by_id(&key).await?;
        Ok(user
            .as_deref()
            .map(typed_user::<M>)
            .transpose()?
            .filter(|user| &user.auth_id() == id)
            .cloned())
    }

    async fn find_for_login(&self, login: &str) -> crate::Result<Option<M>> {
        const {
            match M::USERNAME {
                Some(_) => (),
                None => panic!("模型需要 email 字段或 #[auth(username)] 标记"),
            }
        };
        let field = M::username_column();
        if !M::__declared_columns().contains(&field) {
            return Err(AuthError::Configuration("登录字段不是模型列").into());
        }
        let mut query = self.0.query()?;
        query.r#where(field, "=", login);
        Ok(query.first().await?)
    }

    async fn find_by_email(&self, email: &str) -> crate::Result<Option<M>> {
        let user = self.0.find_by_email(email).await?;
        Ok(user.as_deref().map(typed_user::<M>).transpose()?.cloned())
    }

    async fn update_password(&self, user: &M, password: &PasswordHash) -> crate::Result<()> {
        self.0
            .update_password_hash(user, password.as_str())
            .await?
            .ok_or(AuthError::InvalidIdentity)?;
        Ok(())
    }

    async fn update_remember_token(&self, user: &M, token: &str) -> crate::Result<()> {
        self.0
            .update_remember_token(&mut user.clone(), token)
            .await?;
        Ok(())
    }

    async fn mark_email_as_verified(&self, user: &M) -> crate::Result<()> {
        self.0
            .verify_email(user)
            .await?
            .ok_or(AuthError::InvalidIdentity)?;
        Ok(())
    }
}
