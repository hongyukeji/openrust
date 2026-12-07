//! 类型化特性开关及其作用域。

use std::{collections::BTreeMap, fmt, future::Future, sync::Arc};

use futures_util::future::BoxFuture;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value as Json;

mod check;
#[doc(hidden)]
pub use check::{Fakes, Memos};
pub use check::{fake, fake_using, load};

use crate::{
    Result, auth::Authenticatable, container::__ServiceDependency,
    contracts::container::BindingResolutionError, support::facades::current_container,
};

#[doc(hidden)]
pub use inventory as __inventory;
pub use openrust_routing_macros::flag;

/// 存储使用的作用域标识。类型名和标识应在部署之间保持稳定。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScopeKey(String);

impl ScopeKey {
    pub fn new(kind: &str, id: impl fmt::Display) -> Self {
        Self(format!("{kind}|{id}"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ScopeKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

pub trait HasFeatures: Sized + Send + Sync + 'static {
    fn feature_key(&self) -> ScopeKey;

    fn features(&self) -> Features<'_, Self> {
        Features { scope: Some(self) }
    }
}

impl<U: Authenticatable> HasFeatures for U {
    fn feature_key(&self) -> ScopeKey {
        let path = std::any::type_name::<U>();
        let kind = path
            .split('<')
            .next()
            .unwrap_or(path)
            .rsplit("::")
            .next()
            .unwrap_or(path);
        let id = serde_json::to_value(self.auth_id()).expect("用户标识须能序列化为 JSON");
        match id {
            Json::String(text) => ScopeKey::new(kind, text),
            other => ScopeKey::new(kind, other),
        }
    }
}

pub trait OptionalFeatures<S: HasFeatures> {
    fn features(&self) -> Features<'_, S>;
}

impl<S: HasFeatures> OptionalFeatures<S> for Option<S> {
    fn features(&self) -> Features<'_, S> {
        Features {
            scope: self.as_ref(),
        }
    }
}

impl<S: HasFeatures> OptionalFeatures<S> for Option<&S> {
    fn features(&self) -> Features<'_, S> {
        Features { scope: *self }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Global;

impl HasFeatures for Global {
    fn feature_key(&self) -> ScopeKey {
        ScopeKey("__feature_global".into())
    }
}

pub trait Feature: Copy + Send + Sync + 'static {
    const NAME: &'static str;
    type Scope: HasFeatures;
    type Value: Value;
    #[doc(hidden)]
    type __Input<'a>;
    #[doc(hidden)]
    fn __input(scope: Option<&Self::Scope>) -> Option<Self::__Input<'_>>;
    #[doc(hidden)]
    fn __before(scope: Option<&Self::Scope>) -> Option<Self::Value>;
    #[doc(hidden)]
    fn __resolve(
        scope: Option<&Self::Scope>,
    ) -> Option<impl Future<Output = Result<Self::Value>> + Send>;
}

pub trait Value: Clone + Send + Sync + 'static + sealed::Value {}

impl Value for bool {}
impl<T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static> Value for Option<T> {}

mod sealed {
    use super::{DeserializeOwned, Json, Result, Serialize};

    pub trait Value: Sized {
        fn inactive() -> Self;
        fn is_active(&self) -> bool;
        fn encode(&self) -> Result<Json>;
        fn decode(json: Json) -> Option<Self>;
    }

    impl Value for bool {
        fn inactive() -> Self {
            false
        }
        fn is_active(&self) -> bool {
            *self
        }
        fn encode(&self) -> Result<Json> {
            Ok(Json::Bool(*self))
        }
        fn decode(json: Json) -> Option<Self> {
            Some(json != Json::Bool(false))
        }
    }

    impl<T: Serialize + DeserializeOwned> Value for Option<T> {
        fn inactive() -> Self {
            None
        }
        fn is_active(&self) -> bool {
            self.is_some()
        }

        fn encode(&self) -> Result<Json> {
            let Some(value) = self else {
                return Ok(Json::Bool(false));
            };
            let json = serde_json::to_value(value)?;
            if json == Json::Bool(false) {
                return Err(crate::fail("特性的值不能序列化为保留的停用标记 false"));
            }
            Ok(json)
        }

        fn decode(json: Json) -> Option<Self> {
            if json == Json::Bool(false) {
                return Some(None);
            }
            serde_json::from_value(json).ok().map(Some)
        }
    }
}

#[doc(hidden)]
pub trait __Outcome {
    type Value: Value;
    fn into_result(self) -> Result<Self::Value>;
}

impl<V: Value> __Outcome for V {
    type Value = V;
    fn into_result(self) -> Result<V> {
        Ok(self)
    }
}

impl<V: Value> __Outcome for Result<V> {
    type Value = V;
    fn into_result(self) -> Result<V> {
        self
    }
}

#[doc(hidden)]
pub async fn __dependency<T: __ServiceDependency>() -> Result<T> {
    let container = current_container().ok_or(BindingResolutionError::FacadeNotSet)?;
    Ok(T::resolve(&container).await?)
}

#[doc(hidden)]
pub struct __Registration {
    pub name: &'static str,
    pub crate_name: &'static str,
}

inventory::collect!(__Registration);

#[doc(hidden)]
pub type __StoreFuture<'a, T> = BoxFuture<'a, Result<T>>;

/// 将框架特性入口接入应用配置的存储实现。
#[doc(hidden)]
pub trait __Store: Send + Sync {
    fn get_many<'a>(
        &'a self,
        name: &'a str,
        scopes: &'a [ScopeKey],
    ) -> BoxFuture<'a, Result<BTreeMap<String, String>>>;
    fn save_resolved<'a>(
        &'a self,
        name: &'a str,
        scope: &'a ScopeKey,
        valid: fn(&Json) -> bool,
        value: Json,
        replace: bool,
    ) -> BoxFuture<'a, Result<Json>>;
    fn write<'a>(
        &'a self,
        name: &'a str,
        scope: &'a ScopeKey,
        value: Option<Json>,
    ) -> BoxFuture<'a, Result<()>>;
}

async fn store() -> Result<Arc<dyn __Store>> {
    let container = current_container().ok_or(BindingResolutionError::FacadeNotSet)?;
    Ok(container.resolve::<dyn __Store>().await?)
}

pub struct Features<'a, S> {
    scope: Option<&'a S>,
}

impl<S: HasFeatures> Features<'_, S> {
    pub async fn active<F: Feature<Scope = S>>(&self, flag: F) -> Result<bool> {
        self.value(flag)
            .await
            .map(|value| sealed::Value::is_active(&value))
    }

    pub async fn value<F: Feature<Scope = S>>(&self, _: F) -> Result<F::Value> {
        check::value::<F>(self.scope).await
    }

    pub async fn activate<F: Feature<Scope = S, Value = bool>>(&self, flag: F) -> Result<()> {
        self.write(flag, Some(true)).await
    }

    pub async fn activate_with<F, T>(&self, flag: F, value: T) -> Result<()>
    where
        F: Feature<Scope = S, Value = Option<T>>,
        Option<T>: Value,
    {
        self.write(flag, Some(Some(value))).await
    }

    pub async fn deactivate<F: Feature<Scope = S>>(&self, flag: F) -> Result<()> {
        self.write(flag, Some(sealed::Value::inactive())).await
    }

    pub async fn forget<F: Feature<Scope = S>>(&self, flag: F) -> Result<()> {
        self.write(flag, None).await
    }

    async fn write<F: Feature<Scope = S>>(&self, _: F, value: Option<F::Value>) -> Result<()> {
        check::write::<F>(self.scope, value).await
    }
}

pub fn guest<S: HasFeatures>() -> Features<'static, S> {
    Features { scope: None }
}

pub async fn active<F: Feature<Scope = Global>>(flag: F) -> Result<bool> {
    Global.features().active(flag).await
}

pub async fn value<F: Feature<Scope = Global>>(flag: F) -> Result<F::Value> {
    Global.features().value(flag).await
}

pub async fn activate<F: Feature<Scope = Global, Value = bool>>(flag: F) -> Result<()> {
    Global.features().activate(flag).await
}

pub async fn activate_with<F, T>(flag: F, value: T) -> Result<()>
where
    F: Feature<Scope = Global, Value = Option<T>>,
    Option<T>: Value,
{
    Global.features().activate_with(flag, value).await
}

pub async fn deactivate<F: Feature<Scope = Global>>(flag: F) -> Result<()> {
    Global.features().deactivate(flag).await
}

pub async fn forget<F: Feature<Scope = Global>>(flag: F) -> Result<()> {
    Global.features().forget(flag).await
}
