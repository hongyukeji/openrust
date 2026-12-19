use std::{sync::Arc, time::Duration};

use jiff::{Timestamp, civil::DateTime as CivilDateTime};

use crate::{
    auth::{AuthError, AuthFuture, AuthResult},
    contracts::{auth::CanResetPassword, hashing::Hasher},
    database::{
        Connection, Value,
        query::{Builder, Record},
    },
};

use super::{
    TokenClaim, TokenRepository,
    token_policy::{TokenPolicy, now},
};

/// Stores a single hashed password reset token per email address.
pub struct DatabaseTokenRepository {
    database: Connection,
    table: String,
    policy: TokenPolicy,
}

impl DatabaseTokenRepository {
    pub(super) fn with_user_bindings(
        mut self,
        bindings: Arc<super::user_bindings::UserBindings>,
    ) -> Self {
        self.policy.bindings = bindings;
        self
    }

    pub fn new(
        database: Connection,
        table: impl Into<String>,
        app_key: &str,
        hasher: Arc<dyn Hasher>,
        expires: Duration,
        throttle: Duration,
    ) -> AuthResult<Self> {
        Ok(Self {
            database,
            table: table.into(),
            policy: TokenPolicy::new(app_key, hasher, expires, throttle)?,
        })
    }

    /// 随业务改密事务撤销此邮箱尚未使用的找回链接。返回 false 时已有流程
    /// 领取令牌，调用者应回滚改密，不能在另一条流程提交前覆盖凭据。
    pub async fn revoke_pending(
        tx: &mut crate::database::Transaction,
        table: &str,
        email: &str,
    ) -> crate::database::DatabaseResult<bool> {
        if let Some(row) = Self::for_email(tx.table(table), email)
            .select(["token"])
            .lock_for_update()
            .first_row()
            .await?
        {
            let value = row.try_get::<String>("token")?;
            if value.starts_with('!') {
                return Ok(false);
            }
            return Ok(Self::for_email(tx.table(table), email)
                .where_exact_text("token", &value)
                .delete()
                .await?
                == 1);
        }
        Ok(true)
    }

    fn query(&self, email: &str) -> Builder<'static> {
        Self::for_email(self.database.table(&self.table).use_write_pdo(), email)
    }

    fn for_email<'a>(query: Builder<'a>, email: &str) -> Builder<'a> {
        query
            .r#where("email", "=", email)
            .where_exact_text("email", email)
    }

    async fn insert_new(&self, record: Record) -> AuthResult<bool> {
        let query = self.database.table(&self.table);
        // PostgreSQL 的唯一冲突会中止外层事务；MySQL 的 INSERT IGNORE 还会忽略截断。
        if self.database.get_driver_name() == "pgsql" {
            return Ok(query.insert_or_ignore(&[record]).await? == 1);
        }
        match query.insert(&[record]).await {
            Ok(_) => Ok(true),
            Err(error) if error.is_unique_violation() => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    async fn record(&self, email: &str) -> AuthResult<Option<(String, Timestamp)>> {
        let Some(row) = self.query(email).first_row().await? else {
            return Ok(None);
        };
        let (Some(Value::Text(hash)), Some(Value::Text(created))) =
            (row.get("token"), row.get("created_at"))
        else {
            return Ok(None);
        };
        let created =
            CivilDateTime::strptime("%Y-%m-%d %H:%M:%S%.f", created).map_err(AuthError::backend)?;
        Ok(Some((
            hash.clone(),
            created
                .to_zoned(jiff::tz::TimeZone::UTC)
                .map_err(AuthError::backend)?
                .timestamp(),
        )))
    }
}

impl TokenRepository for DatabaseTokenRepository {
    fn create<'a>(&'a self, user: &'a dyn CanResetPassword) -> AuthFuture<'a, AuthResult<String>> {
        Box::pin(async move {
            let (token, hash) = self.policy.generate(user).await?;
            let email = user.get_email_for_password_reset();
            let values: Record = [
                ("token".into(), hash.into()),
                ("created_at".into(), timestamp(now())),
            ]
            .into();
            // 唯一索引可能忽略大小写或重音，不能让 upsert 覆盖另一身份的令牌。
            let mut record = values.clone();
            record.insert("email".into(), email.into());
            if !self.insert_new(record).await? && self.query(email).update(values).await? != 1 {
                return Err(AuthError::InvalidIdentity);
            }
            Ok(token)
        })
    }

    fn issue<'a>(
        &'a self,
        user: &'a dyn CanResetPassword,
    ) -> AuthFuture<'a, AuthResult<Option<String>>> {
        Box::pin(async move {
            if self.recently_created_token(user).await? {
                return Ok(None);
            }
            let Some(_) = self.policy.throttle_cutoff(now()) else {
                return self.create(user).await.map(Some);
            };
            let (token, hash) = self.policy.generate(user).await?;
            let now = now();
            let cutoff = self.policy.throttle_cutoff(now).expect("throttle enabled");
            let email = user.get_email_for_password_reset();
            let values: Record = [
                ("token".into(), hash.into()),
                ("created_at".into(), timestamp(now)),
            ]
            .into();
            let updated = self
                .query(email)
                .where_nested(|query| {
                    query
                        .r#where("created_at", "<=", timestamp(cutoff))
                        .or_where_null("created_at")
                })
                .update(values.clone())
                .await?;
            if updated != 0 {
                return Ok(Some(token));
            }
            let mut values = values;
            values.insert("email".into(), email.into());
            Ok(self.insert_new(values).await?.then_some(token))
        })
    }

    fn claim<'a>(
        &'a self,
        user: &'a dyn CanResetPassword,
        token: &'a str,
    ) -> AuthFuture<'a, AuthResult<Option<TokenClaim>>> {
        Box::pin(async move {
            let email = user.get_email_for_password_reset();
            let Some((hash, created)) = self.record(email).await? else {
                return Ok(None);
            };
            if hash.starts_with('!')
                || created <= self.policy.expiry_cutoff(now())
                || !self.policy.matches(user, token, &hash).await?
            {
                return Ok(None);
            }
            let changed = self
                .query(email)
                .where_exact_text("token", &hash)
                .r#where(
                    "created_at",
                    ">",
                    timestamp(self.policy.expiry_cutoff(now())),
                )
                .update(Record::from([("token".into(), format!("!{hash}").into())]))
                .await?;
            Ok((changed == 1).then_some(TokenClaim { hash }))
        })
    }

    fn finish<'a>(
        &'a self,
        email: &'a str,
        claim: TokenClaim,
        success: bool,
    ) -> AuthFuture<'a, AuthResult<()>> {
        Box::pin(async move {
            let query = self
                .query(email)
                .where_exact_text("token", &format!("!{}", claim.hash));
            if success {
                query.delete().await?;
            } else {
                query
                    .update(Record::from([("token".into(), claim.hash.into())]))
                    .await?;
            }
            Ok(())
        })
    }

    fn exists<'a>(
        &'a self,
        user: &'a dyn CanResetPassword,
        token: &'a str,
    ) -> AuthFuture<'a, AuthResult<bool>> {
        Box::pin(async move {
            let Some((hash, created)) = self.record(user.get_email_for_password_reset()).await?
            else {
                return Ok(false);
            };
            if hash.starts_with('!') || created <= self.policy.expiry_cutoff(now()) {
                return Ok(false);
            }
            self.policy.matches(user, token, &hash).await
        })
    }

    fn recently_created_token<'a>(
        &'a self,
        user: &'a dyn CanResetPassword,
    ) -> AuthFuture<'a, AuthResult<bool>> {
        Box::pin(async move {
            let Some(cutoff) = self.policy.throttle_cutoff(now()) else {
                return Ok(false);
            };
            Ok(self
                .record(user.get_email_for_password_reset())
                .await?
                .is_some_and(|(_, created)| created > cutoff))
        })
    }

    fn delete<'a>(&'a self, user: &'a dyn CanResetPassword) -> AuthFuture<'a, AuthResult<()>> {
        Box::pin(async move {
            self.query(user.get_email_for_password_reset())
                .delete()
                .await?;
            Ok(())
        })
    }

    fn delete_expired(&self) -> AuthFuture<'_, AuthResult<()>> {
        Box::pin(async move {
            self.database
                .table(&self.table)
                .r#where(
                    "created_at",
                    "<=",
                    timestamp(self.policy.expiry_cutoff(now())),
                )
                .delete()
                .await?;
            Ok(())
        })
    }
}

fn timestamp(value: Timestamp) -> Value {
    value.strftime("%Y-%m-%d %H:%M:%S").to_string().into()
}
