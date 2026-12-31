use std::{any::TypeId, future::Future, marker::PhantomData, sync::Arc};

use aws_lc_rs::{hmac, rand};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{
    cache::{CacheManager, Repository, Ttl, Value},
    contracts::{
        auth::{Authenticatable as LegacyUser, UserProvider},
        cache::Repository as _,
        container::Container as _,
    },
    encryption::Encrypter,
    http::HttpError,
    mail::{
        Address, Mail, MailError, MailResult, Mailable,
        mailables::{Content, Envelope},
    },
    support::facades::{Lang, RequestHandle, current_container},
    validation::InvalidInput,
};

use super::{
    AuthError, AuthManager, AuthResult, Authenticatable, SessionGuard,
    authenticated::typed_user,
    configuration::SessionConfigured,
    pages::{__PageKind, AuthPages},
    passwords::CacheTokenRepository,
    session_fingerprint::SessionFingerprint,
};

const RESET_MINUTES: u64 = 60;

/// Web 会话用户的密码重置服务。
pub struct Passwords<U: Authenticatable> {
    provider: Arc<dyn UserProvider>,
    user: PhantomData<fn() -> U>,
    cache: Arc<Repository>,
    encrypter: Arc<Encrypter>,
    signer: SessionFingerprint,
    request: Arc<RequestHandle>,
}

impl<U: Authenticatable> std::fmt::Debug for Passwords<U> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Passwords").finish_non_exhaustive()
    }
}

#[derive(Serialize, Deserialize)]
struct Entry {
    hash: Vec<u8>,
    created: Timestamp,
}

fn now() -> Timestamp {
    crate::support::utc_now_for(current_container().as_deref())
}

impl<U: Authenticatable> Passwords<U> {
    pub(crate) async fn current() -> Result<Self, HttpError> {
        let owner = current_container().ok_or(AuthError::Configuration("密码重置需要应用容器"))?;
        Self::for_request(&owner, RequestHandle::for_current_request()?)
    }

    pub(super) fn for_request(
        owner: &crate::container::Container,
        request: Arc<RequestHandle>,
    ) -> Result<Self, HttpError> {
        let manager = owner.make::<AuthManager>()?;
        let provider = manager.password_reset_provider()?;
        let user_type = match provider.get_model() {
            Some(model) => model,
            None if owner.bound::<SessionConfigured>() => {
                owner.make::<SessionConfigured>()?.user_type
            }
            None => return Err(AuthError::Configuration("web 守卫未声明用户类型").into()),
        };
        if user_type != TypeId::of::<U>() {
            return Err(AuthError::Configuration("密码重置用户类型与 web 守卫不一致").into());
        }
        Ok(Self {
            provider,
            signer: SessionFingerprint::for_guard(manager.config(), "web")?,
            user: PhantomData,
            cache: owner
                .make::<CacheManager>()?
                .store(None)
                .map_err(AuthError::from)?,
            encrypter: owner.make::<Encrypter>()?,
            request,
        })
    }

    async fn find_by_email(&self, email: &str) -> AuthResult<Option<U>> {
        self.provider
            .find_by_email(email)
            .await?
            .map(|user| typed_user::<U>(user.as_ref()).cloned())
            .transpose()
    }

    fn key(user: &U) -> crate::Result<String> {
        Ok(format!(
            "password_reset:web:{}",
            super::id_string(&user.auth_id())?
        ))
    }

    async fn entry(&self, key: &str) -> AuthResult<Option<Entry>> {
        let Some(Value::Json(value)) = self.cache.get(key).await? else {
            return Ok(None);
        };
        let entry: Entry = serde_json::from_value(value)?;
        Ok(
            (entry.created + SignedDuration::from_secs(RESET_MINUTES as i64 * 60) > now())
                .then_some(entry),
        )
    }

    /// 将指向标记页的重置邮件加入默认队列。
    pub async fn send_reset_link(&self, email: &str) -> crate::Result<()>
    where
        for<'a> &'a U: Into<Address>,
    {
        let page = AuthPages::marked(__PageKind::ResetPassword).ok_or(AuthError::Configuration(
            "请为密码重置页面标记 #[auth::page(reset_password)]",
        ))?;
        self.send_reset_link_with(email, |user, token| async move {
            let url = crate::url::route_to(page, [("token", token.as_str()), ("email", email)])?;
            Mail::to(&user)?
                .queue(&ResetPasswordEmail { url, token }, Default::default(), None)
                .await?;
            Ok(())
        })
        .await
    }

    /// 未知邮箱与一分钟内的重复申请均静默成功。
    pub async fn send_reset_link_with<F, Fut>(&self, email: &str, send: F) -> crate::Result<()>
    where
        F: FnOnce(U, String) -> Fut + Send,
        Fut: Future<Output = crate::Result<()>> + Send,
    {
        let Some(user) = self.find_by_email(email).await? else {
            return Ok(());
        };
        let key = Self::key(&user)?;
        let issued = CacheTokenRepository::with_lock(&self.cache, &key, async {
            let created = now();
            if self
                .entry(&key)
                .await?
                .is_some_and(|old| old.created + SignedDuration::from_secs(60) > created)
            {
                return Ok(None);
            }
            let mut bytes = [0; 32];
            rand::fill(&mut bytes).map_err(AuthError::backend)?;
            let token = URL_SAFE_NO_PAD.encode(bytes);
            let signer = hmac::Key::new(hmac::HMAC_SHA256, self.encrypter.get_key());
            let hash = hmac::sign(&signer, format!("{token}\n{email}").as_bytes());
            let entry = Entry {
                hash: hash.as_ref().to_vec(),
                created,
            };
            let expires = created + SignedDuration::from_secs(RESET_MINUTES as i64 * 60);
            let value = Value::Json(serde_json::to_value(&entry)?);
            if !self
                .cache
                .put(&key, &value, Some(Ttl::Until(expires.into())))
                .await?
            {
                return Err(AuthError::Configuration("密码重置令牌未写入缓存"));
            }
            Ok(Some((token, entry.hash)))
        })
        .await?;
        let Some((token, hash)) = issued else {
            return Ok(());
        };
        if let Err(error) = send(user, token).await {
            if self.remove_matching(&key, &hash).await.is_err() {
                tracing::warn!("清除未发送的密码重置令牌失败");
            }
            return Err(error);
        }
        Ok(())
    }

    // 发送和密码哈希计算均在锁外；重新加锁后只能删除最初核对的那条记录。
    async fn remove_matching(&self, key: &str, hash: &[u8]) -> AuthResult<bool> {
        CacheTokenRepository::with_lock(&self.cache, key, async {
            if self
                .entry(key)
                .await?
                .is_some_and(|entry| entry.hash == hash)
            {
                return Ok(self.cache.forget(key).await?);
            }
            Ok(false)
        })
        .await
    }

    async fn verified(
        &self,
        email: &str,
        token: &str,
    ) -> crate::Result<Option<(Box<dyn LegacyUser>, String, Entry)>> {
        if token.len() != 43 || URL_SAFE_NO_PAD.decode(token).is_err() {
            return Ok(None);
        }
        let Some(user) = self.provider.find_by_email(email).await? else {
            return Ok(None);
        };
        let key = Self::key(typed_user::<U>(user.as_ref())?)?;
        let Some(entry) = self.entry(&key).await? else {
            return Ok(None);
        };
        let signed = format!("{token}\n{email}");
        let valid = super::signed_bytes(&self.encrypter, signed.as_bytes(), &entry.hash);
        Ok(valid.then_some((user, key, entry)))
    }

    /// 校验链接，不消耗令牌。
    pub async fn validate(&self, email: &str, token: &str) -> crate::Result<Option<U>> {
        Ok(self
            .verified(email, token)
            .await?
            .map(|(user, _, _)| typed_user::<U>(user.as_ref()).cloned())
            .transpose()?)
    }

    /// 先消费令牌再写入新密码，返回重新读取的用户。
    pub async fn reset(
        &self,
        email: &str,
        token: &str,
        password: &crate::hash::Password,
    ) -> crate::Result<U> {
        let (user, key, entry) = self.verified(email, token).await?.ok_or_else(invalid)?;
        let previous = self.signer.signatures(user.as_ref(), "web")?;
        let hash = crate::hash::make(password).await?;
        if user.get_auth_password() == Some(hash.as_str()) {
            return Err(AuthError::Configuration("密码哈希未更新，无法撤销其他设备").into());
        }
        if !self.remove_matching(&key, &entry.hash).await? {
            return Err(invalid());
        }
        let saved = self
            .provider
            .update_password_hash(user.as_ref(), hash.as_str())
            .await?
            .ok_or_else(invalid)?;
        let refreshed = typed_user::<U>(saved.as_ref())?;
        if refreshed.auth_id() != typed_user::<U>(user.as_ref())?.auth_id()
            || saved.get_auth_identifier() != user.get_auth_identifier()
            || saved.get_auth_password() != Some(hash.as_str())
        {
            return Err(invalid());
        }
        self.request.with_mut(|request| -> AuthResult<()> {
            if request.has_session() {
                SessionGuard::schedule_old_session_cleanup(
                    request.session_mut()?,
                    "web",
                    &user.get_auth_identifier(),
                    previous,
                )?;
            }
            Ok(())
        })??;
        Ok(refreshed.clone())
    }
}

fn invalid() -> crate::Error {
    let message = Lang::get("passwords.token", &Default::default(), None)
        .ok()
        .filter(|value| value != "passwords.token")
        .unwrap_or_else(|| "密码重置链接无效或已过期。".into());
    HttpError::from(InvalidInput::new().with("email", message)).into()
}

/// 密码重置邮件。链接和一次性令牌均不输出到调试日志。
#[derive(Clone)]
pub struct ResetPasswordEmail {
    pub url: String,
    pub token: String,
}

impl std::fmt::Debug for ResetPasswordEmail {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ResetPasswordEmail")
            .finish_non_exhaustive()
    }
}

impl Mailable for ResetPasswordEmail {
    fn envelope(&self) -> MailResult<Envelope> {
        let subject =
            Lang::get("Reset your password", &Default::default(), None).map_err(|source| {
                MailError::Composition {
                    source: Box::new(source),
                }
            })?;
        Ok(Envelope {
            subject,
            ..Default::default()
        })
    }

    fn content(&self) -> MailResult<Content> {
        Ok(Content {
            markdown: Some("auth::reset-password".into()),
            with: [
                ("url".to_owned(), self.url.clone().into()),
                ("minutes".to_owned(), RESET_MINUTES.into()),
            ]
            .into(),
            ..Default::default()
        })
    }
}
