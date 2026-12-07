use std::{
    collections::HashMap,
    fmt,
    sync::{Arc, Mutex, PoisonError},
};

use crate::{
    container::Container,
    contracts::container::Container as _,
    support::{ProviderResult, facades::current_container},
};

use super::{Email, Error, Provider, Token, User};

/// 在当前应用中启用第三方登录测试替身。持有返回值时替身一直有效。
#[track_caller]
pub fn fake() -> SocialFake {
    let owner = current_container().expect("social::fake() 需要应用作用域");
    let stack = owner.make::<Fakes>().expect("应用未装配第三方登录测试替身");
    let recording = Arc::new(Recording::default());
    stack
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(recording.clone());
    SocialFake { stack, recording }
}

/// 当前应用的测试替身及其断言入口。释放后恢复之前的替身或真实登录。
#[must_use = "持有第三方登录替身，直到使用它的测试请求执行完毕"]
pub struct SocialFake {
    stack: Arc<Fakes>,
    recording: Arc<Recording>,
}

impl SocialFake {
    pub fn with(self, provider: impl Into<Provider>, user: impl Into<User>) -> Self {
        let provider = provider.into();
        let mut user = user.into();
        user.provider = provider.clone();
        self.recording
            .outcomes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(provider, Outcome::User(Box::new(user)));
        self
    }

    pub fn denied(self, provider: impl Into<Provider>) -> Self {
        self.recording
            .outcomes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(provider.into(), Outcome::Denied);
        self
    }

    #[track_caller]
    pub fn assert_redirected(&self, provider: impl Into<Provider>) {
        let provider = provider.into();
        let redirects = self
            .recording
            .redirects
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        assert!(
            redirects.contains(&provider),
            "预期跳转到 `{provider}`，实际跳转记录为 {redirects:?}"
        );
    }
}

impl fmt::Debug for SocialFake {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let redirects = self
            .recording
            .redirects
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        formatter
            .debug_struct("SocialFake")
            .field("redirects", &*redirects)
            .finish_non_exhaustive()
    }
}

impl Drop for SocialFake {
    fn drop(&mut self) {
        self.stack
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|recording| !Arc::ptr_eq(recording, &self.recording));
    }
}

/// 用于设置替身用户资料的构造器。
#[derive(Debug, Clone)]
#[must_use]
pub struct FakeUser(User);

impl User {
    pub fn fake(id: impl Into<String>) -> FakeUser {
        FakeUser(Self {
            provider: Provider::GOOGLE,
            id: id.into(),
            name: None,
            nickname: None,
            email: None,
            avatar: None,
            token: Token {
                access: "fake-token".into(),
                refresh: None,
                expires_at: None,
                scopes: Vec::new(),
            },
            raw: serde_json::Value::Null,
        })
    }
}

impl FakeUser {
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.0.name = Some(name.into());
        self
    }

    pub fn raw(mut self, raw: serde_json::Value) -> Self {
        self.0.raw = raw;
        self
    }

    pub fn verified_email(mut self, address: impl Into<String>) -> Self {
        self.0.email = Some(Email {
            address: address.into(),
            verified: true,
        });
        self
    }

    pub fn unverified_email(mut self, address: impl Into<String>) -> Self {
        self.0.email = Some(Email {
            address: address.into(),
            verified: false,
        });
        self
    }
}

impl From<FakeUser> for User {
    fn from(user: FakeUser) -> Self {
        user.0
    }
}

#[derive(Default)]
struct Fakes(Mutex<Vec<Arc<Recording>>>);

pub(super) fn active(owner: &Container) -> Result<Option<Arc<Recording>>, Error> {
    let stack = owner.make::<Fakes>().map_err(|_| Error::Unavailable)?;
    let recording = stack
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .last()
        .cloned();
    Ok(recording)
}

pub(crate) fn register(container: &Container) -> ProviderResult {
    container.singleton::<Fakes, _>(|_| Ok(Arc::default()))?;
    Ok(())
}

#[derive(Default)]
pub(super) struct Recording {
    outcomes: Mutex<HashMap<Provider, Outcome>>,
    redirects: Mutex<Vec<Provider>>,
}

#[derive(Clone)]
enum Outcome {
    User(Box<User>),
    Denied,
}

impl Recording {
    pub(super) fn record_redirect(&self, provider: Provider) {
        self.redirects
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(provider);
    }

    pub(super) fn user(&self, provider: &Provider) -> Result<User, Error> {
        let outcome = self
            .outcomes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(provider)
            .cloned();
        match outcome {
            Some(Outcome::User(user)) => Ok(*user),
            Some(Outcome::Denied) => Err(Error::Denied),
            None => panic!(
                "`social::fake()` 缺少 `{provider}` 的用户配置，请使用 `.with()` 或 `.denied()`"
            ),
        }
    }
}
