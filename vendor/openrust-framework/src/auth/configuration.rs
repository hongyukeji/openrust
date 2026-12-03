use std::sync::Arc;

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

use super::{AuthError, AuthManager, AuthResult, EloquentUserProvider};

/// 用于声明会话守卫所属的 Eloquent 用户模型。
pub trait SessionUsers {
    type User: Model + Authenticatable;
}

impl<M: Model + Authenticatable> SessionUsers for EloquentUserProvider<M> {
    type User = M;
}

/// 应用的类型化认证配置。
#[derive(Default)]
pub struct AuthConfig {
    session: Option<SessionRegistration>,
    duplicate_session: bool,
}

struct SessionRegistration {
    model: &'static str,
    register: fn(&AuthManager, &'static str),
}

pub(super) struct SessionConfigured;

impl AuthConfig {
    /// 使用已编译的模型配置 `web` 会话守卫和 `users` 提供器。
    pub fn session<P: SessionUsers>(&mut self) -> &mut Self {
        self.duplicate_session |= self.session.is_some();
        self.session = Some(SessionRegistration {
            model: std::any::type_name::<P::User>(),
            register: |auth, name| auth.register_model::<P::User>(name),
        });
        self
    }

    pub(crate) fn install(self, app: &Application, config: &dyn Repository) -> ProviderResult {
        let Some(registration) = self.session else {
            return Ok(());
        };
        let container = app.container();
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
        users.insert("driver".into(), Value::from("eloquent"));
        users.insert("model".into(), Value::from(registration.model));
        let manager = container.make::<AuthManager>()?;
        config.set("auth", settings)?;
        (registration.register)(&manager, registration.model);
        container.instance(Arc::new(SessionConfigured))?;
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
