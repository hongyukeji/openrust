use std::{
    collections::HashMap,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq as _;

use crate::{
    container::Container,
    contracts::{
        auth::{Authenticatable, Guard, StatefulGuard, UserProvider},
        config::Repository,
        container::Container as _,
        events::{Dispatcher as _, Event},
        session::Session as _,
    },
    cookie::{CookieOptions, facade::Cookie},
    events::{Dispatcher, EventContext},
    hash::{self, Password},
    http::{HttpError, Request},
    session::PASSWORD_CONFIRMED_AT,
    support::facades::{Facade as _, RateLimiter},
};

use super::{AuthError, AuthFuture, AuthIdentifier, AuthResult, Credentials};
use super::{
    access::Argument,
    events::{
        Attempting, Authenticated, CurrentDeviceLogout, Failed, Lockout, Login, Logout,
        OtherDeviceLogout, Validated,
    },
    session_fingerprint::SessionFingerprint,
};

#[derive(Clone, Default)]
pub(super) struct GuardState {
    pub user: Option<Arc<dyn Authenticatable>>,
    pub resolved: bool,
    pub via_remember: bool,
}

#[derive(Clone, Default)]
pub(super) struct AuthContext {
    guards: HashMap<String, GuardState>,
    resolutions: HashMap<String, Arc<AtomicBool>>,
    pub has_resolved_guards: bool,
    pub selected: Option<String>,
}

// 认证回调可以写日志；嵌套读取不得重新启动同一请求的同名认证。
pub(super) struct UserResolution(Arc<AtomicBool>);
impl Drop for UserResolution {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
impl AuthContext {
    pub(super) fn begin_resolution(request: &mut Request, name: &str) -> Option<UserResolution> {
        let flag = Self::mutable(request)
            .resolutions
            .entry(name.to_owned())
            .or_default()
            .clone();
        if flag.swap(true, Ordering::AcqRel) {
            None
        } else {
            Some(UserResolution(flag))
        }
    }

    pub(super) fn get(request: &Request) -> Option<&Self> {
        request.parts().extensions.get()
    }

    pub(super) fn mutable(request: &mut Request) -> &mut Self {
        request.parts_mut().extensions.get_or_insert_default()
    }

    pub(super) fn state<'a>(request: &'a Request, name: &str) -> Option<&'a GuardState> {
        Self::get(request)?.guards.get(name)
    }

    pub(super) fn forget_guards(request: &mut Request) {
        // 保留选择的Guard和正在解析的重入保护，只清理当前请求的身份缓存。
        let context = Self::mutable(request);
        context.guards.clear();
        context.has_resolved_guards = false;
        Self::publish(request);
    }

    pub(super) fn publish(request: &Request) {
        if let Some(context) = Self::get(request) {
            request.attributes().insert(
                std::any::type_name::<Self>(),
                crate::container::ParameterValue::new(context.clone()),
            );
        }
    }

    pub(super) fn logged_user(
        attributes: &crate::http::RequestAttributes,
        default: &str,
    ) -> Option<Arc<dyn Authenticatable>> {
        let context = attributes
            .get(std::any::type_name::<Self>())?
            .downcast::<Self>()
            .ok()?;
        context.resolved_user(None, default)
    }

    pub(super) fn resolved_user(
        &self,
        name: Option<&str>,
        default: &str,
    ) -> Option<Arc<dyn Authenticatable>> {
        self.guards
            .get(name.or(self.selected.as_deref()).unwrap_or(default))?
            .user
            .clone()
    }

    pub(super) fn set(
        request: &mut Request,
        name: &str,
        user: Option<Box<dyn Authenticatable>>,
        remembered: bool,
    ) {
        Self::set_shared(request, name, user.map(Arc::from), remembered);
    }

    pub(super) fn set_shared(
        request: &mut Request,
        name: &str,
        user: Option<Arc<dyn Authenticatable>>,
        remembered: bool,
    ) {
        Self::mutable(request).guards.insert(
            name.to_owned(),
            GuardState {
                user,
                resolved: true,
                via_remember: remembered,
            },
        );
        Self::publish(request);
    }
}

#[derive(Serialize, Deserialize)]
struct Recaller {
    id: AuthIdentifier,
    token: String,
    password: String,
}

const WEB_CLEANUP_KEY: &str = "auth_web_cleanup_fingerprint";

/// A named session guard borrowing only the current HTTP request.
pub struct SessionGuard<'a> {
    request: &'a mut Request,
    provider: Arc<dyn UserProvider>,
    name: String,
    session_key: String,
    recaller: String,
    remember_minutes: i64,
    rehash: bool,
    fingerprint_on_login: bool,
    owner: Weak<Container>,
    managed: bool,
}

impl<'a> SessionGuard<'a> {
    pub fn new(
        name: impl Into<String>,
        provider: Arc<dyn UserProvider>,
        request: &'a mut Request,
    ) -> Self {
        let name = name.into();
        Self {
            request,
            provider,
            session_key: Self::storage_key(&name),
            recaller: format!("remember_{name}"),
            name,
            remember_minutes: 576_000,
            rehash: true,
            fingerprint_on_login: false,
            owner: Weak::new(),
            managed: false,
        }
    }

    pub(super) fn configure(
        mut self,
        remember_minutes: i64,
        rehash: bool,
        fingerprint_on_login: bool,
        owner: Weak<Container>,
    ) -> Self {
        self.remember_minutes = remember_minutes;
        self.rehash = rehash;
        self.fingerprint_on_login = fingerprint_on_login;
        self.owner = owner;
        self.managed = true;
        self
    }

    fn emit<'event, E: Event>(
        &self,
        event: E,
        arguments: &'event [&'event Argument],
    ) -> AuthFuture<'event, AuthResult<()>> {
        let owner = self.owner.upgrade();
        Box::pin(async move {
            let Some(owner) = owner.filter(|owner| owner.has("events")) else {
                return Ok(());
            };
            let dispatcher = owner.get::<Dispatcher>("events")?;
            let event = Arc::new(event);
            let mut context = EventContext::with_arguments(event.as_ref(), arguments);
            dispatcher.dispatch(event.clone(), &mut context).await?;
            Ok(())
        })
    }

    /// Installs a user for the current request and dispatches `Authenticated`.
    pub async fn set_user_async(&mut self, user: Box<dyn Authenticatable>) -> AuthResult<()> {
        let user: Arc<dyn Authenticatable> = user.into();
        self.authenticate(user).await
    }

    /// 安全变更提交后同步已认证的当前设备；不重新写remember token，也不派发Login。
    /// 调用者须先解析当前Guard，并提供变更前身份，不能借此恢复已失效会话。
    pub async fn synchronize_user(
        &mut self,
        previous: &AuthIdentifier,
        user: Box<dyn Authenticatable>,
    ) -> AuthResult<()> {
        let current = self
            .state()
            .and_then(|state| state.user.as_ref())
            .ok_or(AuthError::InvalidIdentity)?;
        if current.get_auth_identifier() != *previous
            || (current.as_ref() as &dyn std::any::Any).type_id()
                != (user.as_ref() as &dyn std::any::Any).type_id()
        {
            return Err(AuthError::InvalidIdentity);
        }
        let id = user.get_auth_identifier();
        self.refresh_session(user.as_ref()).await?;
        if (id != *previous || user.get_remember_token().is_none())
            && self.request.cookie_is_protected(&self.recaller)
        {
            Cookie::expire(&self.recaller, None, None)?;
        }
        AuthContext::set(self.request, &self.name, Some(user), false);
        Ok(())
    }

    async fn authenticate(&mut self, user: Arc<dyn Authenticatable>) -> AuthResult<()> {
        AuthContext::set_shared(self.request, &self.name, Some(user.clone()), false);
        self.emit(
            Authenticated {
                guard: self.name.clone(),
                user,
            },
            &[],
        )
        .await
    }

    pub fn get_provider(&self) -> Arc<dyn UserProvider> {
        self.provider.clone()
    }

    /// 核对只读会话快照的真实Guard身份及登录指纹；未带指纹的旧会话不视为可信设备。
    pub fn session_belongs_to_user(
        config: &dyn Repository,
        guard: &str,
        user: &dyn Authenticatable,
        attributes: &std::collections::BTreeMap<String, serde_json::Value>,
    ) -> AuthResult<bool> {
        let identity = serde_json::to_value(user.get_auth_identifier())?;
        if crate::session::get_attribute(attributes, &Self::storage_key(guard)) != Some(&identity) {
            return Ok(false);
        }
        let Some(stored) = attributes.get(&SessionFingerprint::session_key(guard)) else {
            return Ok(false);
        };
        SessionFingerprint::for_guard(config, guard)?.matches_session(user, guard, stored)
    }

    /// 多个守卫共用一条会话时，退出单个守卫不能删除整条记录。
    pub fn session_has_other_guard(
        guard: &str,
        attributes: &std::collections::BTreeMap<String, serde_json::Value>,
    ) -> bool {
        let key = Self::storage_key(guard);
        (guard != "web" && crate::session::get_attribute(attributes, super::USER_ID_KEY).is_some())
            || attributes
                .keys()
                .any(|name| name != &key && name.starts_with("login_"))
    }

    /// 返回指定守卫在会话中使用的身份路径。
    pub fn storage_key(guard: &str) -> String {
        if guard == "web" {
            super::USER_ID_KEY.to_owned()
        } else {
            format!("login_{guard}")
        }
    }

    pub fn get_name(&self) -> &str {
        &self.session_key
    }
    pub fn get_recaller_name(&self) -> &str {
        &self.recaller
    }

    /// Authenticates an HTTP Basic request and persists a new login in the session.
    pub async fn basic(
        &mut self,
        field: &str,
        conditions: &[(String, crate::database::Value)],
    ) -> AuthResult<()> {
        if self.check().await? {
            return Ok(());
        }
        let credentials = super::basic::credentials(self.request, field, conditions)
            .ok_or_else(super::basic::challenge)?;
        if self.attempt(&credentials, false).await? {
            Ok(())
        } else {
            Err(super::basic::challenge())
        }
    }

    /// Authenticates an HTTP Basic request for the current request only.
    pub async fn once_basic(
        &mut self,
        field: &str,
        conditions: &[(String, crate::database::Value)],
    ) -> AuthResult<()> {
        let credentials = super::basic::credentials(self.request, field, conditions)
            .ok_or_else(super::basic::challenge)?;
        if self.once(&credentials).await? {
            Ok(())
        } else {
            Err(super::basic::challenge())
        }
    }

    fn state(&self) -> Option<&GuardState> {
        AuthContext::state(self.request, &self.name)
    }

    fn session(&mut self) -> AuthResult<&mut crate::session::Store> {
        self.request.session_mut().map_err(AuthError::backend)
    }

    fn fingerprint_signer(&self) -> AuthResult<SessionFingerprint> {
        let owner = self
            .owner
            .upgrade()
            .ok_or(AuthError::Configuration("认证会话所属应用"))?;
        let config = owner.get::<dyn Repository>("config")?;
        SessionFingerprint::for_guard(config.as_ref(), &self.name)
    }

    fn store_login_fingerprint(&mut self, user: &dyn Authenticatable) -> AuthResult<()> {
        if self.fingerprint_on_login {
            let owner = self
                .owner
                .upgrade()
                .ok_or(AuthError::Configuration("认证会话所属应用"))?;
            let config = owner.get::<dyn Repository>("config")?;
            let value = SessionFingerprint::for_guard(config.as_ref(), &self.name)?
                .sign_for_guard(user, &self.name)?;
            let key = SessionFingerprint::session_key(&self.name);
            // 登录或经有效remember凭据恢复时立即建立指纹，不能延至首次受保护请求。
            self.session()?.put(&key, serde_json::json!(value))?;
        } else if self.name == "web" && self.owner.upgrade().is_some() {
            // 未启用逐请求校验时也区分重置前后的登录，不改变 auth.session 的校验策略。
            let value = self
                .fingerprint_signer()?
                .sign_for_guard(user, &self.name)?;
            self.session()?
                .put(WEB_CLEANUP_KEY, serde_json::json!(value))?;
        }
        Ok(())
    }

    fn login_fingerprint_matches(&mut self, user: &dyn Authenticatable) -> AuthResult<bool> {
        if !self.fingerprint_on_login {
            return Ok(true);
        }
        let owner = self
            .owner
            .upgrade()
            .ok_or(AuthError::Configuration("认证会话所属应用"))?;
        let config = owner.get::<dyn Repository>("config")?;
        let signer = SessionFingerprint::for_guard(config.as_ref(), &self.name)?;
        let key = SessionFingerprint::session_key(&self.name);
        let guard = self.name.clone();
        let Some(stored) = self.session()?.get(&key) else {
            return Ok(false);
        };
        if !signer.matches_session(user, &guard, stored)? {
            return Ok(false);
        }
        let current = serde_json::to_value(signer.sign_for_guard(user, &guard)?)?;
        if stored != &current {
            self.session()?.put(&key, current)?;
        }
        Ok(true)
    }

    async fn update_session(&mut self, id: &AuthIdentifier) -> AuthResult<()> {
        let value = serde_json::to_value(id)?;
        let key = self.session_key.clone();
        let password_key = SessionFingerprint::session_key(&self.name);
        let web = self.name == "web";
        let session = self.session()?;
        session.regenerate(true).await?;
        session.forget(&[&password_key, PASSWORD_CONFIRMED_AT]);
        if web {
            session.forget(&[WEB_CLEANUP_KEY]);
        }
        session.put(&key, value).map_err(AuthError::backend)
    }

    async fn refresh_session(&mut self, user: &dyn Authenticatable) -> AuthResult<()> {
        self.update_session(&user.get_auth_identifier()).await?;
        self.store_login_fingerprint(user)
    }

    async fn additional_session_is_valid(
        &mut self,
        user: &dyn Authenticatable,
    ) -> AuthResult<bool> {
        if !self.managed {
            return Ok(true);
        }
        let owner = self
            .owner
            .upgrade()
            .ok_or(AuthError::Configuration("认证会话所属应用"))?;
        owner
            .make::<super::AuthManager>()?
            .validate_session(&self.name, user, self.request.session()?)
            .await
    }

    async fn invalidate_session(&mut self) -> AuthResult<()> {
        self.session()?.invalidate().await?;
        AuthContext::forget_guards(self.request);
        self.session()?.regenerate_token()?;
        Ok(())
    }

    async fn reject_session(
        &mut self,
        user: Box<dyn Authenticatable>,
        flush: bool,
    ) -> AuthResult<()> {
        self.clear_device()?;
        if flush {
            self.invalidate_session().await?;
        }
        AuthContext::set(self.request, &self.name, None, false);
        self.emit(
            CurrentDeviceLogout {
                guard: self.name.clone(),
                user: Some(user.into()),
            },
            &[],
        )
        .await?;
        Err(crate::http::HttpError::Unauthenticated.into())
    }

    async fn resolve(&mut self) -> AuthResult<()> {
        if self.state().is_some_and(|state| state.resolved) {
            return Ok(());
        }
        let stored = self
            .request
            .session()
            .ok()
            .and_then(|session| session.get(&self.session_key))
            .cloned();
        if let Some(stored) = stored {
            let user = match serde_json::from_value::<AuthIdentifier>(stored) {
                Ok(id) => self.provider.retrieve_by_id(&id).await?.filter(|user| {
                    super::providers::same_identity(&id, &user.get_auth_identifier())
                }),
                Err(_) => None,
            };
            let Some(user) = user else {
                // 原身份失效时不能再用另一个账号的记住登录凭据恢复。
                self.clear_device()?;
                if self.name == "web" {
                    self.invalidate_session().await?;
                }
                AuthContext::set(self.request, &self.name, None, false);
                return Ok(());
            };
            if !self.login_fingerprint_matches(user.as_ref())? {
                // 密码／凭据指纹失效保留既有的整份会话清理契约。
                return self.reject_session(user, true).await;
            }
            if !self.additional_session_is_valid(user.as_ref()).await? {
                // 具名设备策略只退出实际Guard，保留其他Guard及无关的会话数据。
                return self.reject_session(user, false).await;
            }
            return self.set_user_async(user).await;
        }
        if let Some(user) = self.recall().await? {
            // 必须在remember恢复轮换ID前检查原会话，防止被撤销会话借恢复获得新ID。
            if !self.additional_session_is_valid(user.as_ref()).await? {
                return self.reject_session(user, false).await;
            }
            let user: Arc<dyn Authenticatable> = user.into();
            self.update_session(&user.get_auth_identifier()).await?;
            self.store_login_fingerprint(user.as_ref())?;
            AuthContext::set_shared(self.request, &self.name, Some(user.clone()), true);
            return self
                .emit(
                    Login {
                        guard: self.name.clone(),
                        user,
                        remember: true,
                    },
                    &[],
                )
                .await;
        }
        AuthContext::set(self.request, &self.name, None, false);
        Ok(())
    }

    async fn recall(&mut self) -> AuthResult<Option<Box<dyn Authenticatable>>> {
        if !self.request.has_session() {
            return Ok(None);
        }
        let Some(value) = self.request.cookie_input(Some(&self.recaller))? else {
            return Ok(None);
        };
        if !self.request.cookie_is_protected(&self.recaller) {
            return Ok(None);
        }
        let recaller = value
            .as_str()
            .and_then(|raw| serde_json::from_str::<Recaller>(raw).ok());
        if let Some(recaller) = recaller
            && !recaller.token.is_empty()
            && let Some(user) = self
                .provider
                .retrieve_by_token(&recaller.id, &recaller.token)
                .await?
            && self.matches_recaller(user.as_ref(), &recaller)?
        {
            return Ok(Some(user));
        }
        Cookie::expire(&self.recaller, None, None)?;
        Ok(None)
    }

    fn matches_recaller(
        &self,
        user: &dyn Authenticatable,
        recaller: &Recaller,
    ) -> AuthResult<bool> {
        let mut tag = [0_u8; 32];
        if !super::providers::same_identity(&recaller.id, &user.get_auth_identifier())
            || !super::providers::matches_token(user, &recaller.token)
            || hex::decode_to_slice(&recaller.password, &mut tag).is_err()
        {
            return Ok(false);
        }
        self.fingerprint_signer()?.matches(user, &self.name, &tag)
    }

    fn remembered_token(&self, user: &dyn Authenticatable) -> AuthResult<Option<String>> {
        if !self.request.cookie_is_protected(&self.recaller) {
            return Ok(None);
        }
        // 本次请求中排队的签发或删除操作优先于浏览器发来的旧值。
        let recaller = match Cookie::queued(&self.recaller, None)? {
            Some(cookie) => cookie
                .value()
                .and_then(|raw| serde_json::from_str::<Recaller>(raw).ok()),
            None => self
                .request
                .cookie_input(Some(&self.recaller))?
                .as_ref()
                .and_then(|value| value.as_str())
                .and_then(|raw| serde_json::from_str::<Recaller>(raw).ok()),
        };
        match recaller {
            Some(recaller) if self.matches_recaller(user, &recaller)? => Ok(Some(recaller.token)),
            _ => Ok(None),
        }
    }

    async fn validated(
        &mut self,
        credentials: &Credentials,
        attempting: Option<bool>,
    ) -> AuthResult<Option<Box<dyn Authenticatable>>> {
        let started = tokio::time::Instant::now();
        if let Some(remember) = attempting {
            self.emit(
                Attempting {
                    guard: self.name.clone(),
                    remember,
                },
                &[credentials],
            )
            .await?;
        }
        let candidate = self.provider.retrieve_by_credentials(credentials).await?;
        if let Some(user) = &candidate
            && self
                .provider
                .validate_credentials(user.as_ref(), credentials)
                .await?
        {
            self.emit(
                Validated {
                    guard: self.name.clone(),
                    user: user.get_auth_identifier(),
                },
                &[user.as_ref() as &Argument],
            )
            .await?;
            return Ok(candidate);
        }
        if attempting.is_some() {
            self.emit(
                Failed {
                    guard: self.name.clone(),
                    user: candidate.map(Arc::from),
                },
                &[credentials],
            )
            .await?;
        }
        tokio::time::sleep_until(started + Duration::from_millis(200)).await;
        Ok(None)
    }

    pub(super) async fn validate_user<U: Clone + Send + Sync + 'static>(
        &mut self,
        credentials: &Credentials,
    ) -> AuthResult<Option<U>> {
        use super::authenticated::typed_user;

        self.session()?;
        let Some(mut user) = self.validated(credentials, None).await? else {
            return Ok(None);
        };
        let candidate = typed_user::<U>(user.as_ref())?;
        if !self.rehash {
            return Ok(Some(candidate.clone()));
        }
        self.provider
            .rehash_password_if_required(user.as_mut(), credentials, false)
            .await?;
        let refreshed = self
            .provider
            .retrieve_by_id(&user.get_auth_identifier())
            .await?;
        let Some(refreshed) = refreshed else {
            return Ok(None);
        };
        if !super::providers::same_identity(
            &user.get_auth_identifier(),
            &refreshed.get_auth_identifier(),
        ) {
            return Ok(None);
        }
        if refreshed.get_auth_password() != user.get_auth_password()
            && !self
                .provider
                .validate_credentials(refreshed.as_ref(), credentials)
                .await?
        {
            return Ok(None);
        }
        Ok(Some(typed_user::<U>(refreshed.as_ref())?.clone()))
    }

    /// Atomically charges a login attempt before checking credentials.
    pub async fn attempt_throttled(
        &mut self,
        credentials: &Credentials,
        remember: bool,
        key: &str,
        maximum: u64,
        decay_seconds: u64,
    ) -> AuthResult<bool> {
        if key.is_empty() || maximum == 0 || decay_seconds == 0 {
            return Err(AuthError::Configuration("login throttle"));
        }
        let limiter = RateLimiter::get_facade_root()?;
        let key = format!("login:{}:{key}", self.name);
        if let Some(retry) = limiter.reserve(&key, maximum, decay_seconds).await? {
            self.emit(
                Lockout {
                    guard: self.name.clone(),
                    retry_after: retry,
                },
                &[self.request.parts()],
            )
            .await?;
            return Err(AuthError::Throttled(retry));
        }
        let Some(user) = self.login_candidate(credentials, remember, None).await? else {
            return Ok(false);
        };
        limiter.clear(&key).await?;
        self.persist(user, remember).await?;
        Ok(true)
    }

    pub(super) async fn login_candidate(
        &mut self,
        credentials: &Credentials,
        remember: bool,
        check_user: Option<fn(&dyn Authenticatable) -> AuthResult<()>>,
    ) -> AuthResult<Option<Box<dyn Authenticatable>>> {
        self.session()?;
        if remember && !self.request.cookie_is_protected(&self.recaller) {
            return Err(AuthError::UnprotectedRememberCookie);
        }
        let Some(mut user) = self.validated(credentials, Some(remember)).await? else {
            return Ok(None);
        };
        if let Some(check) = check_user {
            check(user.as_ref())?;
        }
        let signer = if self.fingerprint_on_login {
            Some(self.fingerprint_signer()?)
        } else {
            None
        };
        let expected_version = signer
            .as_ref()
            .map(|signer| signer.credential_version(user.as_ref()))
            .transpose()?
            .flatten();
        if self.rehash {
            self.provider
                .rehash_password_if_required(user.as_mut(), credentials, false)
                .await?;
            if remember || signer.is_some() {
                let Some(fresh) = self
                    .provider
                    .retrieve_by_id(&user.get_auth_identifier())
                    .await?
                else {
                    return Ok(None);
                };
                if !super::providers::same_identity(
                    &user.get_auth_identifier(),
                    &fresh.get_auth_identifier(),
                ) {
                    return Ok(None);
                }
                if let Some(check) = check_user {
                    check(fresh.as_ref())?;
                }
                if fresh.get_auth_password() != user.get_auth_password()
                    && !self
                        .provider
                        .validate_credentials(fresh.as_ref(), credentials)
                        .await?
                {
                    return Ok(None);
                }
                if let Some(signer) = signer
                    && signer.credential_version(fresh.as_ref())? != expected_version
                {
                    return Ok(None);
                }
                return Ok(Some(fresh));
            }
        }
        Ok(Some(user))
    }

    async fn persist(
        &mut self,
        mut user: Box<dyn Authenticatable>,
        remember: bool,
    ) -> AuthResult<()> {
        self.session()?;
        let id = user.get_auth_identifier();
        if matches!(&id, AuthIdentifier::String(id) if id.is_empty()) {
            return Err(AuthError::InvalidIdentity);
        }
        if self.fingerprint_on_login {
            let signer = self.fingerprint_signer()?;
            let fresh = self
                .provider
                .retrieve_by_id(&id)
                .await?
                .ok_or(crate::http::HttpError::Unauthenticated)?;
            // 自增主键在插入和重新查询时可能分别以有符号和无符号整数返回。
            if !super::providers::same_identity(&id, &fresh.get_auth_identifier())
                || !bool::from(
                    signer
                        .sign_for_guard(user.as_ref(), &self.name)?
                        .ct_eq(&signer.sign_for_guard(fresh.as_ref(), &self.name)?),
                )
            {
                return Err(crate::http::HttpError::Unauthenticated.into());
            }
        }
        let cookie = if remember {
            if !self.request.cookie_is_protected(&self.recaller) {
                return Err(AuthError::UnprotectedRememberCookie);
            }
            let password = self.remember_fingerprint(user.as_ref())?;
            let token = match user.get_remember_token().filter(|token| !token.is_empty()) {
                Some(token) => token.to_owned(),
                None => {
                    let token = random_token()?;
                    self.provider
                        .update_remember_token(user.as_mut(), &token)
                        .await?;
                    token
                }
            };
            Some(self.remember_cookie(id.clone(), token, password)?)
        } else {
            None
        };
        self.update_session(&id).await?;
        self.store_login_fingerprint(user.as_ref())?;
        if let Some(cookie) = cookie {
            Cookie::queue(cookie)?;
        }
        let user: Arc<dyn Authenticatable> = user.into();
        self.emit(
            Login {
                guard: self.name.clone(),
                user: user.clone(),
                remember,
            },
            &[],
        )
        .await?;
        self.authenticate(user).await
    }

    fn remember_cookie(
        &self,
        id: AuthIdentifier,
        token: String,
        password: String,
    ) -> AuthResult<crate::cookie::Cookie> {
        let payload = serde_json::to_string(&Recaller {
            id,
            token,
            password,
        })?;
        let options = CookieOptions {
            secure: self.request.is_secure().then_some(true),
            ..Default::default()
        };
        Cookie::make(&self.recaller, &payload, self.remember_minutes, &options)
            .map_err(AuthError::backend)
    }

    /// Changes the password fingerprint while keeping the current session authenticated.
    pub async fn logout_other_devices(&mut self, password: &str) -> AuthResult<()> {
        self.resolve().await?;
        let Some(state) = self.state() else {
            return Ok(());
        };
        let Some(user) = &state.user else {
            return Ok(());
        };
        let remembered = state.via_remember;
        let id = user.get_auth_identifier();
        self.session()?;
        let mut user = self
            .provider
            .retrieve_by_id(&id)
            .await?
            .ok_or(AuthError::InvalidIdentity)?;
        if !super::providers::same_identity(&id, &user.get_auth_identifier()) {
            return Err(AuthError::InvalidIdentity);
        }
        let credentials = Credentials::new(
            std::iter::empty::<(String, crate::database::Value)>(),
            password,
        );
        if !self
            .provider
            .validate_credentials(user.as_ref(), &credentials)
            .await?
        {
            return Err(AuthError::InvalidPassword);
        }
        let previous = user
            .get_auth_password()
            .ok_or(AuthError::InvalidIdentity)?
            .to_owned();
        let remembered_token = self.remembered_token(user.as_ref())?;
        let signer = self.fingerprint_signer()?;
        let version = signer.credential_version(user.as_ref())?;
        self.provider
            .rehash_password_if_required(user.as_mut(), &credentials, true)
            .await?;
        let user: Arc<dyn Authenticatable> = self
            .provider
            .retrieve_by_id(&id)
            .await?
            .ok_or(AuthError::InvalidIdentity)?
            .into();
        if !super::providers::same_identity(&id, &user.get_auth_identifier())
            || signer.credential_version(user.as_ref())? != version
        {
            return Err(AuthError::InvalidIdentity);
        }
        if user
            .get_auth_password()
            .is_none_or(|changed| changed == previous)
        {
            return Err(AuthError::Configuration(
                "provider did not update the password hash",
            ));
        }
        // 重新散列后可能有另一个请求改密，不能将旧会话绑定到该请求的凭据。
        if !self
            .provider
            .validate_credentials(user.as_ref(), &credentials)
            .await?
        {
            return Err(AuthError::InvalidPassword);
        }
        let value = signer.sign_for_guard(user.as_ref(), &self.name)?;
        let key = SessionFingerprint::session_key(&self.name);
        self.session()?.put(&key, serde_json::json!(value))?;
        if let Some(token) = remembered_token
            && super::providers::matches_token(user.as_ref(), &token)
        {
            let changed = self.remember_fingerprint(user.as_ref())?;
            let cookie = self.remember_cookie(id, token, changed)?;
            Cookie::queue(cookie)?;
        }
        AuthContext::set_shared(self.request, &self.name, Some(user.clone()), remembered);
        self.emit(
            OtherDeviceLogout {
                guard: self.name.clone(),
                user,
            },
            &[],
        )
        .await
    }

    // 会话与路由守卫可能识别同类型的不同账户，禁止替他人写入凭据或验证状态。
    fn ensure_request_identity<U: super::Authenticatable>(
        &self,
        session_user: &dyn Authenticatable,
    ) -> AuthResult<()> {
        if let Some(route_user) = self.request.request_guard_user::<U>()
            && route_user.auth_id()
                != super::authenticated::typed_user::<U>(session_user)?.auth_id()
        {
            return Err(HttpError::AuthorizationDenied(String::new()).into());
        }
        Ok(())
    }

    pub(super) async fn verify_email<U>(&mut self) -> Result<U, HttpError>
    where
        U: super::MustVerifyEmail,
    {
        use super::native_email_verification::{InvalidVerificationLink, matches_link};

        self.resolve().await?;
        let state = self.state().ok_or(HttpError::Unauthenticated)?;
        let user = state.user.clone().ok_or(HttpError::Unauthenticated)?;
        self.ensure_request_identity::<U>(user.as_ref())?;
        let typed = super::authenticated::typed_user::<U>(user.as_ref())?;
        self.request.validate_signature(&[])?;
        let id = user.get_auth_identifier();
        let email = typed.email_for_verification();
        let typed_id = typed.auth_id();
        if !matches_link(self.request, &super::id_string(&typed_id)?, email) {
            return Err(InvalidVerificationLink.into());
        }
        if typed.has_verified_email() {
            return Ok(typed.clone());
        }

        let remembered = state.via_remember;
        let refreshed = self
            .provider
            .verify_email(user.as_ref())
            .await?
            .ok_or(HttpError::Unauthenticated)?;
        let verified = super::authenticated::typed_user::<U>(refreshed.as_ref())?;
        if !super::providers::same_identity(&id, &refreshed.get_auth_identifier())
            || verified.auth_id() != typed_id
            || verified.email_for_verification() != email
        {
            return Err(InvalidVerificationLink.into());
        }
        if !verified.has_verified_email() {
            return Err(AuthError::Configuration("用户提供器未保存邮箱验证状态").into());
        }
        let verified = verified.clone();
        AuthContext::set(self.request, &self.name, Some(refreshed), remembered);
        Ok(verified)
    }

    pub(super) async fn update_password<U: super::Authenticatable>(
        &mut self,
        password: &Password,
    ) -> AuthResult<()> {
        self.session()?;
        self.resolve().await?;
        let state = self
            .state()
            .ok_or(crate::http::HttpError::Unauthenticated)?;
        let user = state
            .user
            .clone()
            .ok_or(crate::http::HttpError::Unauthenticated)?;
        self.ensure_request_identity::<U>(user.as_ref())?;
        super::authenticated::typed_user::<U>(user.as_ref())?;
        if !self.fingerprint_on_login {
            return Err(AuthError::Configuration("密码更新需要会话凭据指纹"));
        }
        let previous_fingerprint = self
            .fingerprint_signer()?
            .signatures(user.as_ref(), &self.name)?;
        let remembered = state.via_remember;
        let remembered_token = self.remembered_token(user.as_ref())?;
        let hash = hash::make(password).await.map_err(HttpError::from)?;
        if user.get_auth_password() == Some(hash.as_str()) {
            return Err(AuthError::Configuration("密码哈希未更新，无法撤销其他设备"));
        }
        let refreshed = self
            .provider
            .update_password_hash(user.as_ref(), hash.as_str())
            .await?;
        let Some(refreshed) = refreshed else {
            // 写入成功后用户可能已被停用或删除，按完整登出流程结束当前会话。
            return self.logout_and_invalidate().await;
        };
        if refreshed.get_auth_password() != Some(hash.as_str()) {
            self.clear_device()?;
            AuthContext::set(self.request, &self.name, None, false);
            return Err(crate::http::HttpError::Unauthenticated.into());
        }
        super::authenticated::typed_user::<U>(refreshed.as_ref())?;
        let id = refreshed.get_auth_identifier();
        if !super::providers::same_identity(&id, &user.get_auth_identifier()) {
            return Err(AuthError::InvalidIdentity);
        }
        self.refresh_session(refreshed.as_ref()).await?;
        let guard = self.name.clone();
        Self::schedule_old_session_cleanup(self.session()?, &guard, &id, previous_fingerprint)?;
        if let Some(token) = remembered_token
            && super::providers::matches_token(refreshed.as_ref(), &token)
        {
            let changed = self.remember_fingerprint(refreshed.as_ref())?;
            Cookie::queue(self.remember_cookie(id, token, changed)?)?;
        }
        let user: Arc<dyn Authenticatable> = refreshed.into();
        AuthContext::set_shared(self.request, &self.name, Some(user.clone()), remembered);
        self.emit(
            OtherDeviceLogout {
                guard: self.name.clone(),
                user,
            },
            &[],
        )
        .await
    }

    fn remember_fingerprint(&self, user: &dyn Authenticatable) -> AuthResult<String> {
        Ok(hex::encode(
            self.fingerprint_signer()?
                .sign_for_guard(user, &self.name)?,
        ))
    }

    pub(super) fn schedule_old_session_cleanup(
        session: &mut crate::session::Store,
        guard: &str,
        identity: &AuthIdentifier,
        previous_fingerprint: Vec<Vec<u8>>,
    ) -> AuthResult<()> {
        let login_key = Self::storage_key(guard);
        let guard = guard.to_owned();
        let fingerprint_key = SessionFingerprint::session_key(&guard);
        let web = guard == "web";
        let identity_value = serde_json::to_value(identity)?;
        let previous_fingerprints = previous_fingerprint
            .into_iter()
            .map(serde_json::to_value)
            .collect::<Result<Vec<_>, _>>()?;
        session.destroy_other_sessions_after_save(
            crate::database::Value::from(identity.clone()),
            move |payload| {
                let Ok(data) = serde_json::from_slice::<
                    std::collections::BTreeMap<String, serde_json::Value>,
                >(payload) else {
                    return false;
                };
                crate::session::get_attribute(&data, &login_key) == Some(&identity_value)
                    && !Self::session_has_other_guard(&guard, &data)
                    && data
                        .get(&fingerprint_key)
                        .or_else(|| if web { data.get(WEB_CLEANUP_KEY) } else { None })
                        .is_some_and(|stored| previous_fingerprints.contains(stored))
            },
        );
        Ok(())
    }

    /// Verifies the current user's password and records a confirmation.
    pub async fn confirm_password(&mut self, password: &str) -> AuthResult<bool> {
        let Some(id) = self.id().await? else {
            return Ok(false);
        };
        let Some(user) = self.provider.retrieve_by_id(&id).await? else {
            return Ok(false);
        };
        let credentials = Credentials::new(
            std::iter::empty::<(String, crate::database::Value)>(),
            password,
        );
        if !self
            .provider
            .validate_credentials(user.as_ref(), &credentials)
            .await?
        {
            return Ok(false);
        }
        self.session()?.password_confirmed()?;
        Ok(true)
    }

    /// Logs out, invalidates the application session and rotates its CSRF token.
    pub async fn logout_and_invalidate(&mut self) -> AuthResult<()> {
        self.logout().await?;
        self.invalidate_session().await?;
        AuthContext::set(self.request, &self.name, None, false);
        Ok(())
    }

    async fn end(&mut self, current_device_only: bool) -> AuthResult<()> {
        self.resolve().await?;
        let user = self.state().and_then(|state| state.user.clone());
        let result = async {
            self.clear_device()?;
            if current_device_only {
                return self
                    .emit(
                        CurrentDeviceLogout {
                            guard: self.name.clone(),
                            user,
                        },
                        &[],
                    )
                    .await;
            }
            if let Some(user) = &user
                && user
                    .get_remember_token()
                    .is_some_and(|token| !token.is_empty())
                && let Some(mut current) = self
                    .provider
                    .retrieve_by_id(&user.get_auth_identifier())
                    .await?
            {
                self.provider
                    .update_remember_token(current.as_mut(), &random_token()?)
                    .await?;
            }
            self.emit(
                Logout {
                    guard: self.name.clone(),
                    user,
                },
                &[],
            )
            .await
        }
        .await;
        AuthContext::set(self.request, &self.name, None, false);
        result
    }

    pub async fn logout_current_device(&mut self) -> AuthResult<()> {
        self.end(true).await
    }

    fn clear_device(&mut self) -> AuthResult<()> {
        let key = self.session_key.clone();
        let password_key = SessionFingerprint::session_key(&self.name);
        self.session()?
            .forget(&[&key, &password_key, PASSWORD_CONFIRMED_AT]);
        if self.name == "web" {
            self.session()?.forget(&[WEB_CLEANUP_KEY]);
        }
        if self.request.cookie_is_protected(&self.recaller) {
            Cookie::expire(&self.recaller, None, None)?;
        }
        Ok(())
    }
}

fn random_token() -> AuthResult<String> {
    crate::session::random_alphanumeric(60).map_err(AuthError::backend)
}

impl Guard for SessionGuard<'_> {
    fn user(&mut self) -> AuthFuture<'_, AuthResult<Option<&dyn Authenticatable>>> {
        Box::pin(async move {
            let Some(_resolution) = AuthContext::begin_resolution(self.request, &self.name) else {
                return Ok(self.state().and_then(|state| state.user.as_deref()));
            };
            self.resolve().await?;
            Ok(self.state().and_then(|state| state.user.as_deref()))
        })
    }

    fn id(&mut self) -> AuthFuture<'_, AuthResult<Option<AuthIdentifier>>> {
        Box::pin(async move { Ok(self.user().await?.map(Authenticatable::get_auth_identifier)) })
    }

    fn check(&mut self) -> AuthFuture<'_, AuthResult<bool>> {
        Box::pin(async move { Ok(self.user().await?.is_some()) })
    }

    fn guest(&mut self) -> AuthFuture<'_, AuthResult<bool>> {
        Box::pin(async move { Ok(!self.check().await?) })
    }

    fn has_user(&self) -> bool {
        self.state().is_some_and(|state| state.user.is_some())
    }

    fn validate<'a>(
        &'a mut self,
        credentials: &'a Credentials,
    ) -> AuthFuture<'a, AuthResult<bool>> {
        Box::pin(async move { Ok(self.validated(credentials, None).await?.is_some()) })
    }

    fn set_user(&mut self, user: Box<dyn Authenticatable>) {
        AuthContext::set(self.request, &self.name, Some(user), false);
    }
}

impl StatefulGuard for SessionGuard<'_> {
    fn attempt<'a>(
        &'a mut self,
        credentials: &'a Credentials,
        remember: bool,
    ) -> AuthFuture<'a, AuthResult<bool>> {
        Box::pin(async move {
            let Some(user) = self.login_candidate(credentials, remember, None).await? else {
                return Ok(false);
            };
            self.persist(user, remember).await?;
            Ok(true)
        })
    }

    fn once<'a>(&'a mut self, credentials: &'a Credentials) -> AuthFuture<'a, AuthResult<bool>> {
        Box::pin(async move {
            let Some(mut user) = self.validated(credentials, Some(false)).await? else {
                return Ok(false);
            };
            if self.rehash {
                self.provider
                    .rehash_password_if_required(user.as_mut(), credentials, false)
                    .await?;
            }
            self.set_user_async(user).await?;
            Ok(true)
        })
    }

    fn login(
        &mut self,
        user: Box<dyn Authenticatable>,
        remember: bool,
    ) -> AuthFuture<'_, AuthResult<()>> {
        Box::pin(self.persist(user, remember))
    }

    fn login_using_id<'a>(
        &'a mut self,
        id: &'a AuthIdentifier,
        remember: bool,
    ) -> AuthFuture<'a, AuthResult<Option<&'a dyn Authenticatable>>> {
        Box::pin(async move {
            let Some(user) = self.provider.retrieve_by_id(id).await? else {
                return Ok(None);
            };
            self.persist(user, remember).await?;
            self.user().await
        })
    }

    fn once_using_id<'a>(&'a mut self, id: &'a AuthIdentifier) -> AuthFuture<'a, AuthResult<bool>> {
        Box::pin(async move {
            let Some(user) = self.provider.retrieve_by_id(id).await? else {
                return Ok(false);
            };
            self.set_user_async(user).await?;
            Ok(true)
        })
    }

    fn via_remember(&self) -> bool {
        self.state().is_some_and(|state| state.via_remember)
    }

    fn logout(&mut self) -> AuthFuture<'_, AuthResult<()>> {
        Box::pin(self.end(false))
    }
}
