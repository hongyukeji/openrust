use std::{marker::PhantomData, sync::Arc};

use crate::{
    contracts::{
        auth::{Authenticatable, UserModels, UserProvider},
        hashing::Hasher,
    },
    database::{
        Connection, Value,
        eloquent::{Attributes, Model, ModelState, UpdateGuard, save_guarded_update},
    },
};

use super::{AuthError, AuthFuture, AuthIdentifier, AuthResult, Credentials, providers};

/// Loads a compiled Eloquent model with its query scopes.
pub struct EloquentUserProvider<M> {
    connection: Connection,
    hasher: Arc<dyn Hasher>,
    identifier: String,
    password: String,
    remember: String,
    read_primary: bool,
    model: PhantomData<fn() -> M>,
}

impl<M: Model + Authenticatable> EloquentUserProvider<M> {
    pub(super) fn query(&self) -> AuthResult<crate::database::eloquent::Builder<'static, M>> {
        let mut query = M::query_on(&self.connection);
        let model = M::from_state(ModelState::default());
        let table = model.get_table();
        let version = providers::version_attribute(&self.connection, table)?;
        let columns = M::__declared_columns();
        if let Some(column) = version.as_deref()
            && !columns.is_empty()
            && !columns.contains(&column)
        {
            // 声明式模型默认只读声明列，认证快照还需要配置的凭据版本。
            let fields = columns
                .iter()
                .copied()
                .chain([column])
                .map(|name| format!("{table}.{name}"))
                .collect::<Vec<_>>();
            query = query.select(fields);
        }
        Ok(if self.read_primary || version.is_some() {
            query.use_write_pdo()
        } else {
            query
        })
    }

    #[cfg(feature = "sanctum")]
    pub(super) fn retrieve_by_model_key<'a>(
        &'a self,
        id: &'a AuthIdentifier,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>> {
        Box::pin(async move {
            let user = self.query()?.find_value(Value::from(id.clone())).await?;
            Ok(user
                .filter(|user| {
                    user.get_key()
                        .and_then(|key| AuthIdentifier::try_from(key).ok())
                        .is_some_and(|key| providers::same_identity(id, &key))
                })
                .map(erase))
        })
    }

    pub fn new(connection: Connection, hasher: Arc<dyn Hasher>) -> Self {
        let prototype = M::from_state(ModelState::default());
        Self {
            connection,
            hasher,
            identifier: prototype.get_auth_identifier_name().into(),
            password: prototype.get_auth_password_name().into(),
            remember: prototype.get_remember_token_name().into(),
            read_primary: false,
            model: PhantomData,
        }
    }

    pub(super) fn with_primary_reads(mut self, enabled: bool) -> Self {
        self.read_primary = enabled;
        self
    }
}

impl<M: Model + Authenticatable> UserProvider for EloquentUserProvider<M> {
    fn password_reset_email_field(&self) -> Option<&'static str> {
        M::password_reset_email_field()
    }

    fn find_by_email<'a>(
        &'a self,
        email: &'a str,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>> {
        Box::pin(async move {
            let column = M::password_reset_email_field().ok_or(AuthError::Configuration(
                "密码重置需要邮箱字段或 #[auth(email)]",
            ))?;
            let mut query = self.query()?;
            query.r#where(column, "=", email);
            Ok(query.first().await?.map(erase))
        })
    }

    fn get_model(&self) -> Option<std::any::TypeId> {
        Some(std::any::TypeId::of::<M>())
    }

    fn retrieve_by_model_keys<'a>(
        &'a self,
        keys: &'a [AuthIdentifier],
    ) -> AuthFuture<'a, AuthResult<Option<UserModels>>> {
        Box::pin(async move {
            if keys.is_empty() {
                return Ok(Some(Vec::new()));
            }
            let mut query = self.query()?;
            query.where_key(keys.iter().cloned().map(Value::from).collect::<Vec<_>>());
            Ok(Some(
                query
                    .get_collection()
                    .await?
                    .into_iter()
                    .map(erase)
                    .collect(),
            ))
        })
    }

    fn retrieve_by_id<'a>(
        &'a self,
        id: &'a AuthIdentifier,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>> {
        Box::pin(async move {
            let mut query = self.query()?;
            query.r#where(&self.identifier, "=", Value::from(id.clone()));
            let user = query.first().await?;
            Ok(user
                .filter(|user| providers::same_identity(id, &user.get_auth_identifier()))
                .map(erase))
        })
    }

    fn retrieve_by_token<'a>(
        &'a self,
        id: &'a AuthIdentifier,
        token: &'a str,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>> {
        Box::pin(async move {
            Ok(self
                .retrieve_by_id(id)
                .await?
                .filter(|user| providers::matches_token(user.as_ref(), token)))
        })
    }

    fn retrieve_by_api_token<'a>(
        &'a self,
        column: &'a str,
        token: &'a str,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>> {
        Box::pin(async move {
            let mut query = self.query()?.add_model_column(column);
            query.r#where(column, "=", token);
            Ok(query
                .first()
                .await?
                .filter(|user| providers::matches_api_token(user.get_attribute(column), token))
                .map(|mut user| {
                    user.make_hidden(&[column]);
                    erase(user)
                }))
        })
    }

    fn update_remember_token<'a>(
        &'a self,
        user: &'a mut dyn Authenticatable,
        token: &'a str,
    ) -> AuthFuture<'a, AuthResult<()>> {
        Box::pin(async move {
            let model = M::from_state(ModelState::default());
            providers::update_token(&self.connection, model.get_table(), user, token).await
        })
    }

    fn retrieve_by_credentials<'a>(
        &'a self,
        credentials: &'a Credentials,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>> {
        Box::pin(async move {
            let mut query = self.query()?;
            let mut constrained = false;
            for (field, value) in credentials.fields() {
                let column = if field == M::username_field() {
                    M::username_column()
                } else {
                    field.as_str()
                };
                if column != self.password && column != self.remember {
                    query.r#where(column, "=", value.clone());
                    constrained = true;
                }
            }
            if !constrained {
                return Ok(None);
            }
            Ok(query.first().await?.map(erase))
        })
    }

    fn validate_credentials<'a>(
        &'a self,
        user: &'a dyn Authenticatable,
        credentials: &'a Credentials,
    ) -> AuthFuture<'a, AuthResult<bool>> {
        Box::pin(providers::validate(self.hasher.as_ref(), user, credentials))
    }

    fn rehash_password_if_required<'a>(
        &'a self,
        user: &'a mut dyn Authenticatable,
        credentials: &'a Credentials,
        force: bool,
    ) -> AuthFuture<'a, AuthResult<()>> {
        Box::pin(async move {
            let model = M::from_state(ModelState::default());
            providers::rehash(
                self.hasher.as_ref(),
                &self.connection,
                model.get_table(),
                user,
                credentials,
                force,
            )
            .await
        })
    }

    fn verify_email<'a>(
        &'a self,
        user: &'a dyn Authenticatable,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>> {
        Box::pin(async move {
            let verify = super::verify_of::<M>()
                .ok_or(AuthError::Configuration("模型未派生 MustVerifyEmail"))?;
            let email_column = M::password_reset_email_field()
                .ok_or(AuthError::Configuration("模型未声明邮箱字段"))?;
            let original = super::authenticated::typed_user::<M>(user)?;
            let Some(Value::Text(email)) = original.get_attribute(email_column) else {
                return Err(AuthError::InvalidIdentity);
            };
            let id = original.get_auth_identifier();
            let mut query = self.query()?.use_write_pdo();
            query.r#where(&self.identifier, "=", Value::from(id.clone()));
            let Some(mut current) = query.first().await? else {
                return Ok(None);
            };
            if !providers::same_identity(&id, &current.get_auth_identifier())
                || current.get_attribute(email_column) != original.get_attribute(email_column)
            {
                return Ok(None);
            }
            if super::native_email_verification::verified(&current) {
                return Ok(Some(erase(current)));
            }
            let before = current
                .__update_snapshot()
                .ok_or(AuthError::InvalidIdentity)?;
            verify(&mut current);
            let changes = current.__declared_column_changes()?;
            if changes.len() != 1 {
                return Err(AuthError::Configuration("邮箱验证必须只变更验证状态列"));
            }
            let field = changes.keys().next().ok_or(AuthError::InvalidIdentity)?;
            let previous = before
                .get_attribute(field)
                .cloned()
                .ok_or(AuthError::InvalidIdentity)?;
            let expected = Attributes::from([(field.clone(), previous)]);
            let guard = UpdateGuard {
                expected: &expected,
                exact_text: Some((email_column, email.as_str())),
                required_change: field,
            };
            if !Box::pin(save_guarded_update(&mut current, before, guard)).await? {
                return Ok(None);
            }
            let mut query = self.query()?.use_write_pdo();
            query.r#where(&self.identifier, "=", Value::from(id.clone()));
            Ok(query
                .first()
                .await?
                .filter(|saved| {
                    providers::same_identity(&id, &saved.get_auth_identifier())
                        && saved.get_attribute(email_column) == original.get_attribute(email_column)
                        && super::native_email_verification::verified(saved)
                })
                .map(erase))
        })
    }

    fn update_password_hash<'a>(
        &'a self,
        user: &'a dyn Authenticatable,
        hash: &'a str,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>> {
        Box::pin(async move {
            let id = user.get_auth_identifier();
            let saved = if M::__declared_columns().is_empty() {
                let model = M::from_state(ModelState::default());
                providers::replace_password_hash(&self.connection, model.get_table(), user, hash)
                    .await?
            } else {
                let mut query = self.query()?.use_write_pdo();
                query.r#where(&self.identifier, "=", Value::from(id.clone()));
                let mut model = query
                    .first()
                    .await?
                    .filter(|model| {
                        providers::same_identity(&id, &model.get_auth_identifier())
                            && model.get_auth_password() == user.get_auth_password()
                    })
                    .ok_or(crate::http::HttpError::Unauthenticated)?;
                let before = model
                    .__update_snapshot()
                    .ok_or(AuthError::InvalidIdentity)?;
                let field = model.get_auth_password_name().to_owned();
                if field.is_empty() || field != user.get_auth_password_name() {
                    return Err(AuthError::Configuration("密码字段"));
                }
                let old = user.get_auth_password().map_or(Value::Null, Value::from);
                let mut expected = Attributes::from([(field.clone(), old)]);
                if let Some((column, version)) =
                    providers::credential_version(&self.connection, user, model.get_table())?
                {
                    expected.insert(column, version);
                }
                model.set_attribute(&field, Value::from(hash));
                let guard = UpdateGuard {
                    expected: &expected,
                    exact_text: None,
                    required_change: &field,
                };
                Box::pin(save_guarded_update(&mut model, before, guard)).await?
            };
            if !saved {
                return Err(crate::http::HttpError::Unauthenticated.into());
            }
            let mut query = self.query()?.use_write_pdo();
            query.r#where(&self.identifier, "=", Value::from(id.clone()));
            Ok(query
                .first()
                .await?
                .filter(|user| providers::same_identity(&id, &user.get_auth_identifier()))
                .map(erase))
        })
    }
}

fn erase(user: impl Authenticatable) -> Box<dyn Authenticatable> {
    Box::new(user)
}
