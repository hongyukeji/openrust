//! 类型化特性开关及其作用域。

use std::{collections::BTreeMap, fmt, future::Future, sync::Arc};

use futures_util::future::BoxFuture;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value as Json;

mod any;
mod check;
mod middleware;
mod migration;
mod store;
pub use crate::feature_table as table;
#[doc(hidden)]
pub use any::__similar_name;
pub use any::{__Activate, __ActivateWith, __Flag, __For, AnyFlag, defined, find};
#[doc(hidden)]
pub use check::{Fakes, Memos};
pub use check::{fake, fake_using, load};
pub(crate) use middleware::template_value;
pub use middleware::{__RequestScope, RequireFeature, ShareFeatures};
#[doc(hidden)]
pub use migration::{__PACKAGE_FEATURE_MIGRATION_NAME, CreateFeaturesTable};
#[doc(hidden)]
pub use store::__registered_store;
pub use store::{Drivers, FeatureStore, StoredValues};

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
        const RICH: bool;
        fn inactive() -> Self;
        fn is_active(&self) -> bool;
        fn encode(&self) -> Result<Json>;
        fn decode(json: Json) -> Option<Self>;
        fn decode_input(json: Json) -> serde_json::Result<Self>;
    }

    impl Value for bool {
        const RICH: bool = false;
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
        fn decode_input(json: Json) -> serde_json::Result<Self> {
            serde_json::from_value(json)
        }
    }

    impl<T: Serialize + DeserializeOwned> Value for Option<T> {
        const RICH: bool = true;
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
        fn decode_input(json: Json) -> serde_json::Result<Self> {
            if json == Json::Bool(false) {
                return Ok(None);
            }
            serde_json::from_value(json).map(Some)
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
pub async fn __dependency<T: __ServiceDependency>(feature: &'static str) -> Result<T> {
    let resolve = async {
        let container = current_container().ok_or(BindingResolutionError::FacadeNotSet)?;
        T::resolve(&container).await
    };
    resolve.await.map_err(|error| {
        crate::Error::from_dependency(error).context(format!("特性 `{feature}` 的依赖注入失败"))
    })
}

#[doc(hidden)]
pub struct __Registration {
    pub name: &'static str,
    pub type_name: fn() -> &'static str,
    scope: fn() -> std::any::TypeId,
    scope_name: fn() -> &'static str,
    rich: bool,
    lookup: fn(&check::Check, any::Erased<'_>) -> Result<check::Lookup<Json>>,
    settle: any::Settle,
    write: for<'a> fn(any::Erased<'a>, Option<Json>) -> BoxFuture<'a, Result<()>>,
    write_everyone: fn(Option<Json>) -> BoxFuture<'static, Result<()>>,
}

inventory::collect!(__Registration);

#[doc(hidden)]
pub type __StoreFuture<'a, T> = BoxFuture<'a, Result<T>>;

#[doc(hidden)]
pub type __StoredValues = BTreeMap<(String, String), String>;

/// 将框架特性入口接入应用配置的存储实现。
#[doc(hidden)]
pub trait __Store: Send + Sync {
    fn get_many<'a>(
        &'a self,
        names: &'a [&'a str],
        scopes: &'a [ScopeKey],
    ) -> BoxFuture<'a, Result<__StoredValues>>;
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
    fn write_everyone<'a>(
        &'a self,
        name: &'a str,
        value: Option<Json>,
    ) -> BoxFuture<'a, Result<()>>;
    fn defined_for<'a>(&'a self, scope: &'a ScopeKey) -> BoxFuture<'a, Result<Vec<String>>>;
    fn stored_names(&self) -> BoxFuture<'_, Result<Vec<String>>>;
    fn purge<'a>(&'a self, names: &'a [&'a str]) -> BoxFuture<'a, Result<()>>;
    fn is_process_local(&self) -> Result<bool> {
        Ok(false)
    }
}

async fn store() -> Result<Arc<dyn __Store>> {
    let container = current_container().ok_or(BindingResolutionError::FacadeNotSet)?;
    Ok(container.resolve::<dyn __Store>().await?)
}

#[derive(Debug, Clone, Copy)]
pub struct Features<'a, S> {
    scope: Option<&'a S>,
}

impl<S: HasFeatures> Features<'_, S> {
    pub async fn active<F: __For<S>>(&self, flag: F) -> Result<bool> {
        self.value(flag).await.map(|value| F::__is_active(&value))
    }

    pub async fn value<F: __For<S>>(&self, flag: F) -> Result<F::Value> {
        flag.__value(self.scope).await
    }

    pub async fn activate<F: __For<S> + __Activate>(&self, flag: F) -> Result<()> {
        let value = flag.__active()?;
        flag.__write(self.scope, Some(value)).await
    }

    pub async fn activate_with<F: __For<S> + __ActivateWith<T>, T>(
        &self,
        flag: F,
        value: T,
    ) -> Result<()> {
        let value = flag.__with(value)?;
        flag.__write(self.scope, Some(value)).await
    }

    pub async fn deactivate<F: __For<S>>(&self, flag: F) -> Result<()> {
        flag.__write(self.scope, Some(F::__inactive())).await
    }

    pub async fn forget<F: __For<S>>(&self, flag: F) -> Result<()> {
        flag.__write(self.scope, None).await
    }

    pub async fn find(&self, name: &str) -> Result<Option<AnyFlag>> {
        any::find_for(self.scope, name).await
    }

    pub async fn all(&self) -> Result<serde_json::Map<String, Json>> {
        any::all_for(self.scope).await
    }
}

pub fn guest<S: HasFeatures>() -> Features<'static, S> {
    Features { scope: None }
}

pub async fn active<F: __For<Global>>(flag: F) -> Result<bool> {
    Global.features().active(flag).await
}

pub async fn value<F: __For<Global>>(flag: F) -> Result<F::Value> {
    Global.features().value(flag).await
}

pub async fn activate<F: __For<Global> + __Activate>(flag: F) -> Result<()> {
    Global.features().activate(flag).await
}

pub async fn activate_with<F: __For<Global> + __ActivateWith<T>, T>(
    flag: F,
    value: T,
) -> Result<()> {
    Global.features().activate_with(flag, value).await
}

pub async fn deactivate<F: __For<Global>>(flag: F) -> Result<()> {
    Global.features().deactivate(flag).await
}

pub async fn forget<F: __For<Global>>(flag: F) -> Result<()> {
    Global.features().forget(flag).await
}

pub async fn all() -> Result<serde_json::Map<String, Json>> {
    Global.features().all().await
}

#[derive(Debug)]
pub struct Everyone(());

pub fn everyone() -> Everyone {
    Everyone(())
}

impl Everyone {
    pub async fn activate<F: __Activate>(&self, flag: F) -> Result<()> {
        let value = flag.__active()?;
        flag.__write_everyone(Some(value)).await
    }

    pub async fn activate_with<F: __ActivateWith<T>, T>(&self, flag: F, value: T) -> Result<()> {
        let value = flag.__with(value)?;
        flag.__write_everyone(Some(value)).await
    }

    pub async fn deactivate<F: __Flag>(&self, flag: F) -> Result<()> {
        flag.__write_everyone(Some(F::__inactive())).await
    }

    pub async fn forget<F: __Flag>(&self, flag: F) -> Result<()> {
        flag.__write_everyone(None).await
    }
}
