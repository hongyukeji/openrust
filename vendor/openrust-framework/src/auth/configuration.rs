use std::{any::TypeId, collections::BTreeSet, sync::Arc};

use serde_json::{Map, Value};

use crate::{
    container::{Container, ServiceKey},
    contracts::{
        auth::Authenticatable, config::Repository, container::Container as _,
        foundation::Application as _,
    },
    database::eloquent::Model,
    foundation::Application,
    routing::{HandlerId, RouteHandler},
    support::ProviderResult,
};

use super::{
    __Page, __PageKind, AuthError, AuthManager, AuthResult, EloquentUserProvider, Pages,
    UserProvider, native_email_verification::verifies_email, native_provider::NativeProvider,
    native_request_guard::TestActors,
};

/// 声明会话守卫使用的用户提供器。
pub trait SessionUsers {
    type User: Send + Sync + 'static;

    #[doc(hidden)]
    fn session_actor(user: Arc<Self::User>) -> AuthResult<Arc<dyn Authenticatable>>;

    #[doc(hidden)]
    fn definition() -> Option<Arc<dyn std::any::Any + Send + Sync>> {
        None
    }

    #[doc(hidden)]
    fn prepare(_: Arc<Container>) -> super::AuthFuture<'static, crate::Result<()>> {
        Box::pin(async { Ok(()) })
    }

    #[doc(hidden)]
    const LEGACY_PAGES: bool = false;

    #[doc(hidden)]
    fn id_column() -> &'static str {
        "id"
    }

    #[doc(hidden)]
    fn register(
        app: &Application,
        manager: &AuthManager,
        settings: &mut Map<String, Value>,
    ) -> ProviderResult;
}

impl<M: Model + Authenticatable> SessionUsers for EloquentUserProvider<M> {
    type User = M;
    const LEGACY_PAGES: bool = true;

    fn session_actor(user: Arc<M>) -> AuthResult<Arc<dyn Authenticatable>> {
        Ok(user)
    }

    fn id_column() -> &'static str {
        M::metadata().primary_key_name()
    }

    fn register(
        _: &Application,
        manager: &AuthManager,
        settings: &mut Map<String, Value>,
    ) -> ProviderResult {
        let model = std::any::type_name::<M>();
        manager.register_model::<M>(model);
        settings.insert("driver".into(), Value::from("eloquent"));
        settings.insert("model".into(), Value::from(model));
        Ok(())
    }
}

impl<P: UserProvider> SessionUsers for P {
    type User = P::User;

    fn definition() -> Option<Arc<dyn std::any::Any + Send + Sync>> {
        Some(Arc::new(super::guard::Definition::<P::User> {
            provider: |container| {
                Box::pin(async move {
                    Ok(NativeProvider::<P>::resolve(container).await?
                        as Arc<dyn super::Provider<P::User>>)
                })
            },
        }))
    }

    fn prepare(container: Arc<Container>) -> super::AuthFuture<'static, crate::Result<()>> {
        Box::pin(async move {
            NativeProvider::<P>::resolve(container).await?;
            Ok(())
        })
    }

    fn session_actor(user: Arc<P::User>) -> AuthResult<Arc<dyn Authenticatable>> {
        Ok(super::Authenticatable::__session_user((*user).clone())?.into())
    }

    fn id_column() -> &'static str {
        P::__id_column()
    }

    fn register(
        app: &Application,
        manager: &AuthManager,
        settings: &mut Map<String, Value>,
    ) -> ProviderResult {
        let driver = std::any::type_name::<P>();
        if let Some(model) = P::__register_model(manager) {
            settings.insert("driver".into(), Value::from("eloquent"));
            settings.insert("model".into(), Value::from(model));
            return Ok(());
        }
        let owner = Arc::downgrade(&app.container_handle());
        manager.provider(driver, move |_, _| {
            Ok(Arc::new(NativeProvider::<P>::new(owner.clone())))
        });
        settings.insert("driver".into(), Value::from(driver));
        settings.remove("model");
        Ok(())
    }
}

/// 应用的类型化认证配置。
#[derive(Default)]
pub struct AuthConfig {
    session: Option<(SessionRegistration, SessionConfigured)>,
    duplicate_session: bool,
    page_crates: AuthPageCrates,
}

type SessionRegistration =
    fn(&Application, &AuthManager, &mut Map<String, Value>) -> ProviderResult;

type TestUserResolver = fn(&TestActors) -> AuthResult<Option<Arc<dyn Authenticatable>>>;

pub(super) struct SessionConfigured {
    definition: Option<Arc<dyn std::any::Any + Send + Sync>>,
    pub(super) prepare: fn(Arc<Container>) -> super::AuthFuture<'static, crate::Result<()>>,
    pub(super) user: &'static str,
    pub(super) user_type: TypeId,
    pub(super) id_column: &'static str,
    pub(super) verifies_email: bool,
    pub(super) legacy_pages: bool,
    pub(super) test_user: TestUserResolver,
}

#[derive(Default)]
pub(crate) struct AuthPageCrates {
    discovered: BTreeSet<String>,
    pub(super) explicit: Vec<(__PageKind, HandlerId, &'static str)>,
}

impl AuthPageCrates {
    pub(crate) fn contains(&self, name: &str) -> bool {
        self.discovered.contains(name)
    }
}

impl AuthConfig {
    /// 为 `web` 会话守卫配置用户模型或应用内注册的类型化提供器。
    pub fn session<P: SessionUsers>(&mut self) -> &mut Self {
        self.duplicate_session |= self.session.is_some();
        self.session = Some((
            P::register,
            SessionConfigured {
                definition: P::definition(),
                user: std::any::type_name::<P::User>(),
                user_type: TypeId::of::<P::User>(),
                prepare: P::prepare,
                id_column: P::id_column(),
                verifies_email: verifies_email::<P::User>(),
                legacy_pages: P::LEGACY_PAGES,
                test_user: |actors| {
                    actors
                        .session_user::<P::User>()
                        .map(P::session_actor)
                        .transpose()
                },
            },
        ));
        self
    }

    /// 在路由装配时核对指定 crate 中标记的认证页面。重复选择同一 crate 只生效一次。
    pub fn discover(&mut self, crate_name: &str) -> &mut Self {
        self.page_crates.discovered.insert(crate_name.to_owned());
        self
    }

    #[doc(hidden)]
    pub fn __page<H: RouteHandler<T>, T>(
        &mut self,
        kind: __PageKind,
        handler: H,
        location: &'static str,
    ) {
        self.page_crates
            .explicit
            .push((kind, HandlerId::of(handler), location));
    }

    #[doc(hidden)]
    pub fn finish(self) -> Result<(Registry, Vec<String>), Vec<String>> {
        let mut pages = Pages::default();
        let mut conflicts = Vec::new();
        if self.duplicate_session {
            conflicts.push("类型化会话守卫只能声明一次".into());
        }
        for &(kind, handler, location) in &self.page_crates.explicit {
            pages.mark(kind, handler, location, &mut conflicts);
        }
        let mut marks = inventory::iter::<__Page>
            .into_iter()
            .filter(|mark| self.page_crates.contains(mark.crate_name))
            .collect::<Vec<_>>();
        marks.sort_unstable_by_key(|mark| (mark.crate_name, mark.location));
        for mark in marks {
            pages.mark(mark.kind, (mark.handler)(), mark.location, &mut conflicts);
        }
        if !conflicts.is_empty() {
            return Err(conflicts);
        }
        let session = self.session.as_ref().map(|(_, session)| session);
        let problems = pages.verification_problems(session);
        Ok((Registry::new(pages, session), problems))
    }

    pub(crate) fn install(self, app: &Application, config: &dyn Repository) -> ProviderResult {
        let container = app.container();
        if !self.page_crates.discovered.is_empty() || !self.page_crates.explicit.is_empty() {
            let mut crates = self.page_crates;
            if container.bound::<AuthPageCrates>() {
                let previous = container.make::<AuthPageCrates>()?;
                crates
                    .discovered
                    .extend(previous.discovered.iter().cloned());
                crates.explicit.extend_from_slice(&previous.explicit);
            }
            container.instance(Arc::new(crates))?;
        }

        let Some((registration, session)) = self.session else {
            return Ok(());
        };
        if self.duplicate_session || container.has(ServiceKey::typed::<SessionConfigured>()) {
            return Err(AuthError::Configuration("类型化会话守卫只能声明一次").into());
        }

        let mut settings = config
            .get("auth")
            .unwrap_or_else(|| Value::Object(Map::new()));
        let settings_map = settings
            .as_object_mut()
            .ok_or(AuthError::Configuration("auth"))?;
        section(settings_map, "defaults")?
            .entry("guard")
            .or_insert_with(|| Value::from("web"));
        let guards = section(settings_map, "guards")?;
        let web = section(guards, "web")?;
        web.insert("driver".into(), Value::from("session"));
        web.insert("provider".into(), Value::from("users"));

        let providers = section(settings_map, "providers")?;
        let users = section(providers, "users")?;
        let manager = container.make::<AuthManager>()?;
        registration(app, &manager, users)?;
        config.set("auth", settings)?;
        container.instance(Arc::new(session))?;
        Ok(())
    }
}

/// 应用的会话定义与认证页面。
pub struct Registry {
    definition: Option<Arc<dyn std::any::Any + Send + Sync>>,
    pub pages: Pages,
}

impl Registry {
    fn new(pages: Pages, session: Option<&SessionConfigured>) -> Self {
        Self {
            pages,
            definition: session.and_then(|session| session.definition.clone()),
        }
    }

    pub(crate) fn install(
        container: &Container,
        pages: Pages,
    ) -> Result<(), crate::contracts::container::BindingResolutionError> {
        let session = container
            .bound::<SessionConfigured>()
            .then(|| container.make::<SessionConfigured>())
            .transpose()?;
        container.instance(Arc::new(Self::new(pages, session.as_deref())))?;
        Ok(())
    }

    pub fn definition<U: super::Authenticatable>(
        &self,
    ) -> crate::Result<Arc<super::guard::Definition<U>>> {
        self.definition
            .clone()
            .and_then(|definition| definition.downcast().ok())
            .ok_or_else(|| AuthError::Configuration("该用户类型未配置原生会话提供器").into())
    }
}

impl std::fmt::Debug for Registry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registry")
            .field("pages", &self.pages)
            .finish_non_exhaustive()
    }
}

fn section<'a>(
    parent: &'a mut Map<String, Value>,
    key: &'static str,
) -> AuthResult<&'a mut Map<String, Value>> {
    parent
        .entry(key)
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or(AuthError::Configuration(key))
}
