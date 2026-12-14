use std::{any::TypeId, collections::BTreeSet, sync::Arc};

use serde_json::{Map, Value};

use crate::{
    container::ServiceKey,
    contracts::{
        auth::Authenticatable, config::Repository, container::Container as _,
        foundation::Application as _,
    },
    database::eloquent::Model,
    foundation::Application,
    support::ProviderResult,
};

use super::{
    AuthError, AuthManager, AuthResult, EloquentUserProvider, UserProvider,
    native_email_verification::verifies_email, native_provider::NativeProvider,
    native_request_guard::TestActors,
};

/// 声明会话守卫使用的用户提供器。
pub trait SessionUsers {
    type User: Authenticatable;

    #[doc(hidden)]
    const LEGACY_PAGES: bool = false;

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

    fn register(
        app: &Application,
        manager: &AuthManager,
        settings: &mut Map<String, Value>,
    ) -> ProviderResult {
        let driver = std::any::type_name::<P>();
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
    page_crates: BTreeSet<String>,
}

type SessionRegistration =
    fn(&Application, &AuthManager, &mut Map<String, Value>) -> ProviderResult;

pub(super) struct SessionConfigured {
    pub(super) user: &'static str,
    pub(super) user_type: TypeId,
    pub(super) request_id_column: fn(&crate::http::Request) -> Option<String>,
    pub(super) verifies_email: bool,
    pub(super) legacy_pages: bool,
    pub(super) test_user: fn(&TestActors) -> Option<Arc<dyn Authenticatable>>,
}

#[derive(Default)]
pub(crate) struct AuthPageCrates(BTreeSet<String>);

impl AuthPageCrates {
    pub(crate) fn contains(&self, name: &str) -> bool {
        self.0.contains(name)
    }
}

impl AuthConfig {
    /// 为 `web` 会话守卫配置用户模型或应用内注册的类型化提供器。
    pub fn session<P: SessionUsers>(&mut self) -> &mut Self {
        self.duplicate_session |= self.session.is_some();
        self.session = Some((
            P::register,
            SessionConfigured {
                user: std::any::type_name::<P::User>(),
                user_type: TypeId::of::<P::User>(),
                request_id_column: super::native_request_guard::id_column::<P::User>,
                verifies_email: verifies_email::<P::User>(),
                legacy_pages: P::LEGACY_PAGES,
                test_user: TestActors::session_user::<P::User>,
            },
        ));
        self
    }

    /// 在路由装配时核对指定 crate 中标记的认证页面。重复选择同一 crate 只生效一次。
    pub fn discover(&mut self, crate_name: &str) -> &mut Self {
        self.page_crates.insert(crate_name.to_owned());
        self
    }

    pub(crate) fn install(self, app: &Application, config: &dyn Repository) -> ProviderResult {
        let container = app.container();
        if !self.page_crates.is_empty() {
            let mut crates = self.page_crates;
            if container.bound::<AuthPageCrates>() {
                crates.extend(container.make::<AuthPageCrates>()?.0.iter().cloned());
            }
            container.instance(Arc::new(AuthPageCrates(crates)))?;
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
