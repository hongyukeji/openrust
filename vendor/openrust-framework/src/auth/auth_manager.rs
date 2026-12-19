use std::{
    collections::HashMap,
    sync::{Arc, RwLock, Weak},
};

use serde_json::Value;

use crate::{
    container::Container,
    contracts::{
        auth::{Authenticatable, Factory, Guard, UserProvider},
        config::Repository,
        container::Container as _,
        hashing::Hasher,
    },
    database::{DatabaseManager, eloquent::Model},
    http::{Request, UserResolver},
};

use super::{
    AuthError, AuthFuture, AuthResult, DatabaseUserProvider, EloquentUserProvider, RequestGuard,
    SessionGuard, TokenGuard, request_guard::Resolver, session_guard::AuthContext,
};

type ProviderFactory =
    dyn Fn(&Container, &Value) -> AuthResult<Arc<dyn UserProvider>> + Send + Sync;
type ModelProviderFactory =
    dyn Fn(&Container, &Value, bool) -> AuthResult<Arc<dyn UserProvider>> + Send + Sync;
type ConfiguredResolver =
    dyn for<'a> Fn(&'a mut Request, &'a str, &'a Value) -> AuthFutureConfigured<'a> + Send + Sync;
type AuthFutureConfigured<'a> = super::AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>>;
type SessionValidator = dyn for<'a> Fn(
        &'a str,
        &'a dyn Authenticatable,
        &'a crate::session::Store,
    ) -> AuthFuture<'a, AuthResult<bool>>
    + Send
    + Sync;
#[cfg(feature = "sanctum")]
type TokenOwnerResolver = dyn for<'a> Fn(&'a Container, &'a super::AuthIdentifier) -> AuthFutureConfigured<'a>
    + Send
    + Sync;
type ModelMorphClass = fn(&dyn Authenticatable) -> AuthResult<&'static str>;
type ModelSerializer = fn(&dyn Authenticatable) -> AuthResult<serde_json::Map<String, Value>>;

#[derive(Default)]
struct Extensions {
    user_resolver: Option<UserResolver>,
    session_validators: Vec<(String, Arc<SessionValidator>)>,
    providers: HashMap<String, Arc<ProviderFactory>>,
    models: HashMap<String, (&'static str, Arc<ModelProviderFactory>)>,
    model_serializers: HashMap<std::any::TypeId, ModelSerializer>,
    model_morph_classes: HashMap<std::any::TypeId, ModelMorphClass>,
    model_classes: HashMap<std::any::TypeId, &'static str>,
    requests: HashMap<String, Arc<Resolver>>,
    configured_requests: HashMap<String, Arc<ConfiguredResolver>>,
    #[cfg(feature = "sanctum")]
    sanctum_models: std::collections::HashSet<std::any::TypeId>,
    #[cfg(feature = "sanctum")]
    sanctum_owners: HashMap<&'static str, Arc<TokenOwnerResolver>>,
}

/// Application-level guard definitions. Guard state lives in the HTTP request.
pub struct AuthManager {
    container: Weak<Container>,
    config: Arc<dyn Repository>,
    extensions: RwLock<Extensions>,
}

impl AuthManager {
    pub(crate) fn new(container: Weak<Container>, config: Arc<dyn Repository>) -> Self {
        Self {
            container,
            config,
            extensions: RwLock::default(),
        }
    }

    fn load_model_class(&self, name: &str) -> AuthResult<()> {
        if self
            .extensions
            .read()
            .expect("auth extensions lock")
            .models
            .contains_key(name)
        {
            return Ok(());
        }
        if let Some(model) = super::model_class::ModelClass::named(name)? {
            model.register(self);
        }
        Ok(())
    }

    fn load_model_type(&self, user: &dyn Authenticatable) {
        if !self
            .extensions
            .read()
            .expect("auth extensions lock")
            .model_classes
            .contains_key(&user.type_id())
            && let Some(model) = super::model_class::ModelClass::for_type(user.type_id())
        {
            model.register(self);
        }
    }

    /// 追加所属应用的会话身份校验；同名替换保持原注册顺序，false拒绝认证，错误直接传播。
    pub fn add_session_validator(
        &self,
        name: impl Into<String>,
        validate: impl for<'a> Fn(
            &'a str,
            &'a dyn Authenticatable,
            &'a crate::session::Store,
        ) -> AuthFuture<'a, AuthResult<bool>>
        + Send
        + Sync
        + 'static,
    ) -> AuthResult<()> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(AuthError::Configuration("会话校验策略名称不能为空"));
        }
        let mut extensions = self.extensions.write().expect("auth extensions lock");
        let callback = Arc::new(validate) as Arc<SessionValidator>;
        if let Some((_, existing)) = extensions
            .session_validators
            .iter_mut()
            .find(|(key, _)| key == &name)
        {
            *existing = callback;
        } else {
            extensions.session_validators.push((name, callback));
        }
        Ok(())
    }

    /// 只移除本应用具名策略；其他验证与原生认证条件仍然有效。
    pub fn remove_session_validator(&self, name: &str) -> bool {
        let mut extensions = self.extensions.write().expect("auth extensions lock");
        let before = extensions.session_validators.len();
        extensions.session_validators.retain(|(key, _)| key != name);
        extensions.session_validators.len() != before
    }

    pub(super) async fn validate_session(
        &self,
        guard: &str,
        user: &dyn Authenticatable,
        session: &crate::session::Store,
    ) -> AuthResult<bool> {
        let validators: Vec<_> = self
            .extensions
            .read()
            .expect("auth extensions lock")
            .session_validators
            .iter()
            .map(|(_, callback)| callback.clone())
            .collect();
        for validate in validators {
            if !validate(guard, user, session).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub fn provider(
        &self,
        driver: impl Into<String>,
        factory: impl Fn(&Container, &Value) -> AuthResult<Arc<dyn UserProvider>>
        + Send
        + Sync
        + 'static,
    ) {
        self.extensions
            .write()
            .expect("auth extensions lock")
            .providers
            .insert(driver.into(), Arc::new(factory));
    }

    pub fn register_model<M: Model + Authenticatable>(&self, name: impl Into<String>) {
        let mut extensions = self.extensions.write().expect("auth extensions lock");
        extensions
            .model_serializers
            .insert(std::any::TypeId::of::<M>(), |user| {
                (user as &dyn std::any::Any)
                    .downcast_ref::<M>()
                    .expect("serializer registered for this model")
                    .to_array()
                    .map_err(AuthError::backend)
            });
        extensions
            .model_morph_classes
            .insert(std::any::TypeId::of::<M>(), |user| {
                (user as &dyn std::any::Any)
                    .downcast_ref::<M>()
                    .expect("morph resolver registered for this model")
                    .get_morph_class()
                    .map_err(AuthError::backend)
            });
        extensions
            .model_classes
            .insert(std::any::TypeId::of::<M>(), std::any::type_name::<M>());
        extensions.models.insert(
            name.into(),
            (
                std::any::type_name::<M>(),
                Arc::new(|container, config, read_primary| {
                    let manager = container.make::<DatabaseManager>()?;
                    let prototype = M::from_state(Default::default());
                    let name = config
                        .get("connection")
                        .and_then(Value::as_str)
                        .or_else(|| prototype.get_connection_name());
                    let connection = manager.connection(name)?;
                    let hasher = container.make::<dyn Hasher>()?;
                    Ok(Arc::new(
                        EloquentUserProvider::<M>::new(connection, hasher)
                            .with_primary_reads(read_primary),
                    ))
                }),
            ),
        );
    }

    /// Resolves the actual Eloquent discriminator through its registered model.
    ///
    /// Non-model identities return `None`; model morph-map errors are preserved.
    pub fn user_morph_class(&self, user: &dyn Authenticatable) -> AuthResult<Option<&'static str>> {
        self.load_model_type(user);
        let resolver = self
            .extensions
            .read()
            .expect("auth extensions lock")
            .model_morph_classes
            .get(&user.type_id())
            .copied();
        resolver.map(|resolve| resolve(user)).transpose()
    }

    /// Returns the registered concrete Eloquent class behind an erased identity.
    pub fn user_class(&self, user: &dyn Authenticatable) -> Option<&'static str> {
        self.load_model_type(user);
        self.extensions
            .read()
            .expect("auth extensions lock")
            .model_classes
            .get(&user.type_id())
            .copied()
    }

    /// Serializes the authenticated identity through its registered model.
    pub fn user_attributes(
        &self,
        user: &dyn Authenticatable,
    ) -> AuthResult<serde_json::Map<String, Value>> {
        self.load_model_type(user);
        let serializer = self
            .extensions
            .read()
            .expect("auth extensions lock")
            .model_serializers
            .get(&user.type_id())
            .copied();
        let mut attributes = match serializer {
            Some(serialize) => serialize(user)?,
            None => [(
                user.get_auth_identifier_name().to_owned(),
                serde_json::to_value(user.get_auth_identifier())?,
            )]
            .into_iter()
            .collect(),
        };
        attributes.remove(user.get_auth_password_name());
        attributes.remove(user.get_remember_token_name());
        Ok(attributes)
    }

    #[cfg(feature = "sanctum")]
    pub fn register_sanctum_model<M: crate::sanctum::HasApiTokens>(&self, name: impl Into<String>) {
        self.register_model::<M>(name);
        let mut extensions = self.extensions.write().expect("auth extensions lock");
        extensions
            .sanctum_models
            .insert(std::any::TypeId::of::<M>());
        extensions.sanctum_owners.insert(
            std::any::type_name::<M>(),
            Arc::new(|container, id| {
                Box::pin(async move {
                    let prototype = M::from_state(Default::default());
                    let connection = container
                        .make::<DatabaseManager>()?
                        .connection(prototype.get_connection_name())?;
                    let hasher = container.make::<dyn Hasher>()?;
                    EloquentUserProvider::<M>::new(connection, hasher)
                        .with_primary_reads(true)
                        .retrieve_by_model_key(id)
                        .await
                })
            }),
        );
    }

    #[cfg(feature = "sanctum")]
    pub(crate) fn supports_sanctum_tokens(&self, user: &dyn Authenticatable) -> bool {
        self.load_model_type(user);
        self.extensions
            .read()
            .expect("auth extensions lock")
            .sanctum_models
            .contains(&user.type_id())
    }

    pub(crate) fn guard_uses_driver(
        &self,
        request: &Request,
        name: &str,
        driver: &str,
    ) -> AuthResult<bool> {
        let (_, config) = self.guard_config(request, Some(name))?;
        Ok(text(&config, "driver")? == driver)
    }

    #[cfg(feature = "sanctum")]
    pub(crate) fn same_registered_model(&self, configured: &str, actual: &str) -> bool {
        if self.load_model_class(configured).is_err() || self.load_model_class(actual).is_err() {
            return false;
        }
        let extensions = self.extensions.read().expect("auth extensions lock");
        let models = &extensions.models;
        let configured_type = models.get(configured).map_or(configured, |(name, _)| *name);
        let actual_type = models.get(actual).map_or(actual, |(name, _)| *name);
        configured_type == actual_type
    }

    #[cfg(feature = "sanctum")]
    pub(crate) async fn retrieve_sanctum_owner(
        &self,
        model: &str,
        id: &super::AuthIdentifier,
    ) -> AuthResult<Option<Box<dyn Authenticatable>>> {
        self.load_model_class(model)?;
        let resolver = {
            let extensions = self.extensions.read().expect("auth extensions lock");
            let class = extensions
                .models
                .get(model)
                .map(|(class, _)| *class)
                .unwrap_or(model);
            extensions.sanctum_owners.get(class).cloned()
        };
        let Some(resolve) = resolver else {
            return Ok(None);
        };
        let container = self
            .container
            .upgrade()
            .ok_or(AuthError::Configuration("application scope"))?;
        // tokenable 是 Eloquent 多态关系，按模型主键读取，不按登录字段读取。
        resolve(&container, id).await
    }

    /// Registers a compiled guard resolver with guard name and configuration.
    /// The ordinary RequestGuard owns its request-local identity and resolution cache.
    pub fn extend(
        &self,
        driver: impl Into<String>,
        resolve: impl for<'a> Fn(&'a mut Request, &'a str, &'a Value) -> AuthFutureConfigured<'a>
        + Send
        + Sync
        + 'static,
    ) {
        self.extensions
            .write()
            .expect("auth extensions lock")
            .configured_requests
            .insert(driver.into(), Arc::new(resolve));
    }
    pub fn via_request(
        &self,
        driver: impl Into<String>,
        resolve: impl for<'a> Fn(
            &'a mut Request,
        )
            -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>>
        + Send
        + Sync
        + 'static,
    ) {
        self.extensions
            .write()
            .expect("auth extensions lock")
            .requests
            .insert(
                driver.into(),
                Arc::new(move |request| {
                    let result = resolve(request);
                    Box::pin(async move { result.await.map(|user| user.map(Arc::from)) })
                }),
            );
    }

    pub fn get_default_driver(&self) -> String {
        self.config
            .get("auth.defaults.guard")
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_else(|| "web".into())
    }

    pub(crate) fn config(&self) -> &dyn Repository {
        self.config.as_ref()
    }

    /// 判断当前请求是否已经成功构造过认证守卫。
    pub fn has_resolved_guards(&self, request: &Request) -> bool {
        AuthContext::get(request).is_some_and(|context| context.has_resolved_guards)
    }

    /// 重置本请求的驱动身份缓存；不退出登录，也不修改会话、Cookie或默认驱动。
    pub fn forget_guards(&self, request: &mut Request) {
        AuthContext::forget_guards(request);
    }

    pub fn should_use(&self, request: &mut Request, name: &str) -> AuthResult<()> {
        <Self as Factory>::should_use(self, request, name)
    }

    /// 注册所属应用的用户解析回调。
    pub fn resolve_users_using(&self, resolver: UserResolver) -> &Self {
        let previous = self
            .extensions
            .write()
            .expect("auth extensions lock")
            .user_resolver
            .replace(resolver);
        drop(previous);
        self
    }

    /// 返回应用用户解析器，调用时读取当前回调与请求的守卫选择。
    pub fn user_resolver(self: &Arc<Self>) -> UserResolver {
        let manager = self.clone();
        UserResolver(Arc::new(move |request, guard| {
            let manager = manager.clone();
            Box::pin(async move { manager.resolve_user(request, guard).await })
        }))
    }

    pub fn session_guard<'a>(
        &self,
        request: &'a mut Request,
        name: Option<&str>,
    ) -> AuthResult<SessionGuard<'a>> {
        let (name, config) = self.guard_config(request, name)?;
        if text(&config, "driver")? != "session" {
            return Err(AuthError::Configuration("stateful guard driver"));
        }
        self.session(request, name, &config)
    }

    /// Resolves the selected identity without borrowing the request after lookup.
    pub async fn user(
        &self,
        request: &mut Request,
    ) -> AuthResult<Option<Arc<dyn Authenticatable>>> {
        self.resolve_user(request, None).await
    }

    pub(super) fn test_user_for_guard(
        &self,
        request: &Request,
        guard: Option<&str>,
    ) -> AuthResult<Option<Arc<dyn Authenticatable>>> {
        use super::{configuration::SessionConfigured, native_request_guard::TestActors};

        let Some(actors) = request.extensions().get::<TestActors>() else {
            return Ok(None);
        };
        let owner = self
            .container
            .upgrade()
            .ok_or(AuthError::Configuration("application scope"))?;
        if !owner.bound::<SessionConfigured>() || self.guard_name(request, guard)? != "web" {
            return Ok(None);
        }
        let configured = owner.make::<SessionConfigured>()?;
        (configured.test_user)(actors)
    }

    pub(crate) async fn resolve_user(
        &self,
        request: &mut Request,
        guard: Option<&str>,
    ) -> AuthResult<Option<Arc<dyn Authenticatable>>> {
        if let Some(actor) = self.test_user_for_guard(request, guard)? {
            return Ok(Some(actor));
        }
        if AuthContext::get(request).is_none_or(|context| context.selected.is_none()) {
            let resolver = self
                .extensions
                .read()
                .expect("auth extensions lock")
                .user_resolver
                .clone();
            if let Some(resolver) = resolver {
                return (resolver.0)(request, guard).await;
            }
        }
        self.user_for_guard(request, guard).await
    }

    /// Reads an already resolved identity from the current HTTP request scope.
    ///
    /// This never invokes a guard or performs I/O. `None` selects the request's
    /// shouldUse override or the configured default; an explicit name is exact.
    /// Outside this application's request scope, or before resolution, returns None.
    pub fn resolved_user(&self, name: Option<&str>) -> Option<Arc<dyn Authenticatable>> {
        let container = self.container.upgrade()?;
        let context = crate::http::request_context::attribute(
            &container,
            std::any::type_name::<AuthContext>(),
        )?
        .downcast::<AuthContext>()
        .ok()?;
        context.resolved_user(name, &self.get_default_driver())
    }

    pub(crate) async fn user_for_guard(
        &self,
        request: &mut Request,
        name: Option<&str>,
    ) -> AuthResult<Option<Arc<dyn Authenticatable>>> {
        let (name, _) = self.guard_config(request, name)?;
        self.guard(request, Some(&name))?.user().await?;
        Ok(AuthContext::state(request, &name).and_then(|state| state.user.clone()))
    }

    #[cfg(feature = "sanctum")]
    pub(crate) fn apply_test_identity(request: &mut Request) {
        use crate::sanctum::{AccessToken, RequestTokens, TestIdentity};
        let Some(identity) = request.parts_mut().extensions.remove::<TestIdentity>() else {
            return;
        };
        AuthContext::set_shared(request, &identity.guard, Some(identity.user), false);
        AuthContext::mutable(request).selected = Some(identity.guard.clone());
        AuthContext::publish(request);
        RequestTokens::insert(
            request,
            &identity.guard,
            AccessToken::Test(identity.abilities),
        );
    }

    pub(crate) fn resolved_user_from_request(
        request: &Request,
        name: &str,
    ) -> Option<Arc<dyn Authenticatable>> {
        AuthContext::state(request, name)?.user.clone()
    }

    pub(crate) fn selected_guard(request: &Request) -> Option<&str> {
        AuthContext::get(request)?.selected.as_deref()
    }

    pub(crate) async fn database_session_user(
        &self,
        request: &mut Request,
    ) -> AuthResult<Option<crate::database::Value>> {
        use crate::contracts::session::Session as _;

        if self
            .container
            .upgrade()
            .is_some_and(|container| container.bound::<super::configuration::SessionConfigured>())
            && Self::selected_guard(request).is_none_or(|guard| guard == "web")
        {
            // 归属索引跟随实际保存的身份，不使用请求守卫或 acting_as 的临时用户。
            let id = request
                .session()?
                .get(super::USER_ID_KEY)
                .filter(|id| !id.is_null())
                .cloned()
                .map(serde_json::from_value::<super::AuthIdentifier>)
                .transpose()?;
            return Ok(Some(id.map_or(crate::database::Value::Null, Into::into)));
        }
        if Self::selected_guard(request).is_none()
            && self
                .config
                .get(&format!("auth.guards.{}", self.get_default_driver()))
                .is_none_or(|config| config.is_null())
        {
            return Ok(None);
        }
        let id = self.guard(request, None)?.id().await?;
        Ok(Some(id.map_or(crate::database::Value::Null, Into::into)))
    }

    pub(crate) fn guard_name(&self, request: &Request, name: Option<&str>) -> AuthResult<String> {
        self.guard_config(request, name).map(|(name, _)| name)
    }

    fn guard_config(&self, request: &Request, name: Option<&str>) -> AuthResult<(String, Value)> {
        let name = name
            .map(str::to_owned)
            .or_else(|| AuthContext::get(request).and_then(|context| context.selected.clone()))
            .unwrap_or_else(|| self.get_default_driver());
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        {
            return Err(AuthError::Configuration("guard name"));
        }
        let config = self.config.get(&format!("auth.guards.{name}"));
        #[cfg(feature = "sanctum")]
        let config = if name == "sanctum" {
            let mut config = config.unwrap_or_else(|| serde_json::json!({}));
            if let Some(overrides) = config.as_object_mut() {
                overrides
                    .entry("driver")
                    .or_insert_with(|| Value::from("sanctum"));
                overrides.entry("provider").or_insert(Value::Null);
            }
            Some(config)
        } else {
            config
        };
        let config = config.ok_or(AuthError::Configuration("guard"))?;
        Ok((name, config))
    }

    fn session<'a>(
        &self,
        request: &'a mut Request,
        name: String,
        config: &Value,
    ) -> AuthResult<SessionGuard<'a>> {
        let minutes = config
            .get("remember_duration")
            .and_then(Value::as_i64)
            .unwrap_or(576_000);
        if minutes <= 0 {
            return Err(AuthError::Configuration("remember duration"));
        }
        let rehash = self
            .config
            .get("hashing.rehash_on_login")
            .and_then(|value| value.as_bool())
            .unwrap_or(true);
        let fingerprint_on_login = match self.config.get("auth.session_fingerprint_on_login") {
            None => {
                name == "web"
                    && self.container.upgrade().is_some_and(|container| {
                        container.bound::<super::configuration::SessionConfigured>()
                    })
            }
            Some(Value::Bool(enabled)) => enabled,
            Some(_) => {
                return Err(AuthError::Configuration(
                    "auth.session_fingerprint_on_login",
                ));
            }
        };
        let fingerprint_on_login = fingerprint_on_login
            && super::credential_scope::guard_applies(self.config.as_ref(), &name)?;
        let provider = self.user_provider(text(config, "provider")?, fingerprint_on_login)?;
        AuthContext::mutable(request).has_resolved_guards = true;
        Ok(SessionGuard::new(name, provider, request).configure(
            minutes,
            rehash,
            fingerprint_on_login,
            self.container.clone(),
        ))
    }

    pub(super) fn password_reset_provider(&self) -> AuthResult<Arc<dyn UserProvider>> {
        let web = self
            .config
            .get("auth.guards.web")
            .ok_or(AuthError::Configuration("auth.guards.web"))?;
        if text(&web, "driver")? != "session" {
            return Err(AuthError::Configuration("密码重置需要 web 会话守卫"));
        }
        // 重置链接必须验证当前邮箱，不能从滞后的读库获取用户。
        self.user_provider(text(&web, "provider")?, true)
    }

    pub fn create_user_provider(&self, name: &str) -> AuthResult<Arc<dyn UserProvider>> {
        self.user_provider(name, false)
    }

    fn user_provider(&self, name: &str, read_primary: bool) -> AuthResult<Arc<dyn UserProvider>> {
        let config = self
            .config
            .get(&format!("auth.providers.{name}"))
            .ok_or(AuthError::Configuration("user provider"))?;
        let driver = text(&config, "driver")?;
        let container = self
            .container
            .upgrade()
            .ok_or(AuthError::Configuration("application scope"))?;
        let factory = self
            .extensions
            .read()
            .expect("auth extensions lock")
            .providers
            .get(driver)
            .cloned();
        if let Some(factory) = factory {
            return factory(&container, &config);
        }
        match driver {
            "eloquent" => {
                let model = text(&config, "model")?;
                self.load_model_class(model)?;
                let factory = {
                    let extensions = self.extensions.read().expect("auth extensions lock");
                    extensions
                        .models
                        .get(model)
                        .or_else(|| extensions.models.values().find(|(name, _)| *name == model))
                        .map(|(_, factory)| factory.clone())
                        .ok_or(AuthError::Configuration("compiled Eloquent model"))?
                };
                factory(&container, &config, read_primary)
            }
            "database" => {
                let manager = container.make::<DatabaseManager>()?;
                let connection =
                    manager.connection(config.get("connection").and_then(Value::as_str))?;
                let hasher = container.make::<dyn Hasher>()?;
                let provider =
                    DatabaseUserProvider::new(connection, hasher, text(&config, "table")?).columns(
                        config
                            .get("identifier")
                            .and_then(Value::as_str)
                            .unwrap_or("id"),
                        config
                            .get("password")
                            .and_then(Value::as_str)
                            .unwrap_or("password"),
                        config
                            .get("remember_token")
                            .and_then(Value::as_str)
                            .unwrap_or("remember_token"),
                    );
                Ok(Arc::new(provider.with_primary_reads(read_primary)))
            }
            _ => Err(AuthError::Configuration("user provider driver")),
        }
    }
}

impl Factory for AuthManager {
    fn guard<'a>(
        &self,
        request: &'a mut Request,
        name: Option<&str>,
    ) -> AuthResult<Box<dyn Guard + 'a>> {
        let (name, config) = self.guard_config(request, name)?;
        let driver = text(&config, "driver")?;
        match driver {
            "session" => Ok(Box::new(self.session(request, name, &config)?)),
            #[cfg(feature = "sanctum")]
            "sanctum" => {
                let container = self
                    .container
                    .upgrade()
                    .ok_or(AuthError::Configuration("application scope"))?;
                let settings =
                    crate::sanctum::Guard::new(name.clone(), self.config.as_ref(), &config)?;
                let resolve: Arc<Resolver> = Arc::new(move |request| {
                    let settings = settings.clone();
                    let container = container.clone();
                    Box::pin(async move { settings.resolve(&container, request).await })
                });
                Ok(Box::new(RequestGuard::new(name, request, resolve)))
            }
            "token" => {
                let provider = self.user_provider(text(&config, "provider")?, true)?;
                let column = config
                    .get("storage_key")
                    .and_then(Value::as_str)
                    .unwrap_or("api_token")
                    .to_owned();
                let hash = config.get("hash").and_then(Value::as_bool).unwrap_or(false);
                Ok(Box::new(TokenGuard::bind(
                    name, request, provider, column, hash,
                )))
            }
            driver => {
                let configured = self
                    .extensions
                    .read()
                    .expect("auth extensions lock")
                    .configured_requests
                    .get(driver)
                    .cloned();
                if let Some(configured) = configured {
                    let selected = name.clone();
                    let resolve: Arc<Resolver> = Arc::new(move |request| {
                        let selected = selected.clone();
                        let config = config.clone();
                        let configured = configured.clone();
                        Box::pin(async move {
                            configured(request, &selected, &config)
                                .await
                                .map(|user| user.map(Arc::from))
                        })
                    });
                    return Ok(Box::new(RequestGuard::new(name, request, resolve)));
                }
                let resolve = self
                    .extensions
                    .read()
                    .expect("auth extensions lock")
                    .requests
                    .get(driver)
                    .cloned()
                    .ok_or(AuthError::Configuration("guard driver"))?;
                Ok(Box::new(RequestGuard::new(name, request, resolve)))
            }
        }
    }

    fn should_use(&self, request: &mut Request, name: &str) -> AuthResult<()> {
        self.guard_config(request, Some(name))?;
        AuthContext::mutable(request).selected = Some(name.to_owned());
        AuthContext::publish(request);
        Ok(())
    }
}

fn text<'a>(config: &'a Value, key: &'static str) -> AuthResult<&'a str> {
    config
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or(AuthError::Configuration(key))
}
