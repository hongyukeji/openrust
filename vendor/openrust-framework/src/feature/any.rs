use std::{
    any::{Any, TypeId, type_name},
    fmt,
    future::Future,
    sync::Arc,
};

use futures_util::future::BoxFuture;
use serde_json::{Map, Value as Json};

use super::{
    __Registration, __Store, Feature, Global, HasFeatures, ScopeKey,
    check::{self, Check, Lookup},
    sealed::Value as _,
};
use crate::Result;

pub(super) type Erased<'a> = Option<&'a (dyn Any + Send + Sync)>;
pub(super) type Settle = for<'a> fn(
    &'a Check,
    &'a dyn __Store,
    Erased<'a>,
    ScopeKey,
    Option<String>,
) -> BoxFuture<'a, Result<Json>>;

impl __Registration {
    pub const fn new<F: Feature>() -> Self {
        Self {
            name: F::NAME,
            type_name: type_name::<F>,
            scope: TypeId::of::<F::Scope>,
            scope_name: type_name::<F::Scope>,
            rich: F::Value::RICH,
            lookup: |check, scope| match check.lookup::<F>(downcast::<F>(scope)) {
                Lookup::Decided(value) => Ok(Lookup::Decided(value.encode()?)),
                Lookup::Missing(key) => Ok(Lookup::Missing(key)),
            },
            settle: |check, store, scope, key, stored| {
                Box::pin(async move {
                    check
                        .settle::<F>(store, downcast::<F>(scope), key, stored)
                        .await?
                        .encode()
                })
            },
            write: |scope, value| {
                Box::pin(async move {
                    let value = decode_activation::<F>(value)?;
                    check::write::<F>(downcast::<F>(scope), value).await
                })
            },
            write_everyone: |value| {
                Box::pin(async move {
                    let value = decode_activation::<F>(value)?;
                    write_everyone(F::NAME, value).await
                })
            },
        }
    }
}

fn decode_activation<F: Feature>(value: Option<Json>) -> Result<Option<F::Value>> {
    value
        .map(F::Value::decode_input)
        .transpose()
        .map_err(|_| crate::abort_with(422, format!("特性 `{}` 的值类型不匹配", F::NAME)))
}

fn downcast<F: Feature>(scope: Erased<'_>) -> Option<&F::Scope> {
    scope.map(|scope| scope.downcast_ref().expect("调用方已检查特性的作用域"))
}

/// 通过名称访问编译声明或存储提供的特性。
#[derive(Clone)]
pub struct AnyFlag(Kind);

#[derive(Clone)]
pub(super) enum Kind {
    Defined(&'static __Registration),
    External(Arc<str>),
}

impl AnyFlag {
    pub fn name(&self) -> &str {
        match &self.0 {
            Kind::Defined(flag) => flag.name,
            Kind::External(name) => name,
        }
    }

    pub const fn is_external(&self) -> bool {
        matches!(self.0, Kind::External(_))
    }

    pub const fn is_rich(&self) -> bool {
        matches!(self.0, Kind::Defined(flag) if flag.rich)
    }

    pub fn is_for<S: HasFeatures>(&self) -> bool {
        match self.0 {
            Kind::Defined(flag) => (flag.scope)() == TypeId::of::<S>(),
            Kind::External(_) => true,
        }
    }

    fn expect_scope<S: HasFeatures>(flag: &__Registration) -> Result<()> {
        if (flag.scope)() != TypeId::of::<S>() {
            return Err(crate::fail(format!(
                "特性 {} 要求作用域 {}，当前作用域为 {}",
                flag.name,
                (flag.scope_name)(),
                type_name::<S>()
            )));
        }
        Ok(())
    }
}

impl fmt::Debug for AnyFlag {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("AnyFlag")
            .field(&self.name())
            .finish()
    }
}

pub fn find(name: &str) -> Option<AnyFlag> {
    inventory::iter::<__Registration>
        .into_iter()
        .find(|flag| flag.name == name)
        .map(|flag| AnyFlag(Kind::Defined(flag)))
}

pub fn defined() -> impl Iterator<Item = AnyFlag> {
    let mut flags = inventory::iter::<__Registration>
        .into_iter()
        .collect::<Vec<_>>();
    flags.sort_unstable_by_key(|flag| flag.name);
    flags.into_iter().map(|flag| AnyFlag(Kind::Defined(flag)))
}

#[doc(hidden)]
pub fn __similar_name(name: &str) -> Option<&'static str> {
    let normalized = name.replace('-', "_");
    inventory::iter::<__Registration>
        .into_iter()
        .map(|flag| flag.name)
        .filter(|candidate| candidate.replace('-', "_") == normalized)
        .min()
}

pub(super) async fn find_for<S: HasFeatures>(
    scope: Option<&S>,
    name: &str,
) -> Result<Option<AnyFlag>> {
    if let Some(flag) = find(name) {
        return Ok(Some(flag));
    }
    let names = super::store()
        .await?
        .defined_for(&check::key(scope))
        .await?;
    Ok(names
        .into_iter()
        .find(|candidate| candidate == name)
        .map(|name| AnyFlag(Kind::External(Arc::from(name)))))
}

pub(super) async fn all_for<S: HasFeatures>(scope: Option<&S>) -> Result<Map<String, Json>> {
    let store = super::store().await?;
    let flags = flags_for(scope, store.as_ref()).await?;
    values(&flags, store.as_ref()).await
}

pub(super) async fn shared_for<U: HasFeatures>(user: Option<&U>) -> Result<Map<String, Json>> {
    let store = super::store().await?;
    let mut flags = flags_for(user, store.as_ref()).await?;
    flags.extend(flags_for(Some(&Global), store.as_ref()).await?);
    flags.sort_by(|left, right| left.flag.name().cmp(right.flag.name()));
    values(&flags, store.as_ref()).await
}

struct ScopedFlag<'a> {
    flag: AnyFlag,
    scope: Erased<'a>,
    key: ScopeKey,
}

impl<'a> ScopedFlag<'a> {
    fn new<S: HasFeatures>(flag: AnyFlag, scope: Option<&'a S>, key: ScopeKey) -> Self {
        Self {
            flag,
            scope: scope.map(|scope| scope as &(dyn Any + Send + Sync)),
            key,
        }
    }
}

async fn flags_for<'a, S: HasFeatures>(
    scope: Option<&'a S>,
    store: &dyn __Store,
) -> Result<Vec<ScopedFlag<'a>>> {
    let key = check::key(scope);
    let mut flags = defined()
        .filter(|flag| flag.is_for::<S>())
        .collect::<Vec<_>>();
    for name in store.defined_for(&key).await? {
        if find(&name).is_none() && !flags.iter().any(|flag| flag.name() == name) {
            flags.push(AnyFlag(Kind::External(Arc::from(name))));
        }
    }
    Ok(flags
        .into_iter()
        .map(|flag| ScopedFlag::new(flag, scope, key.clone()))
        .collect())
}

async fn values(flags: &[ScopedFlag<'_>], store: &dyn __Store) -> Result<Map<String, Json>> {
    let check = Check::current()?;
    let mut resolved = vec![Json::Null; flags.len()];
    let mut pending = Vec::new();
    for (index, ScopedFlag { flag, scope, key }) in flags.iter().enumerate() {
        let lookup = match &flag.0 {
            Kind::Defined(flag) => (flag.lookup)(&check, *scope)?,
            Kind::External(name) => match check.memo(name, key) {
                Some(value) => Lookup::Decided(value),
                None => Lookup::Missing(key.clone()),
            },
        };
        match lookup {
            Lookup::Decided(value) => resolved[index] = value,
            Lookup::Missing(key) => pending.push((index, key)),
        }
    }
    if !pending.is_empty() {
        let mut names = pending
            .iter()
            .map(|(index, _)| flags[*index].flag.name())
            .collect::<Vec<_>>();
        names.sort_unstable();
        names.dedup();
        let mut keys = pending
            .iter()
            .map(|(_, key)| key.clone())
            .collect::<Vec<_>>();
        keys.sort_unstable();
        keys.dedup();
        let mut stored = store.get_many(&names, &keys).await?;
        for (index, key) in pending {
            let ScopedFlag { flag, scope, .. } = &flags[index];
            let record = stored.remove(&(flag.name().into(), key.as_str().into()));
            resolved[index] = match &flag.0 {
                Kind::Defined(flag) => (flag.settle)(&check, store, *scope, key, record).await?,
                Kind::External(name) => check.remember(
                    name,
                    key,
                    record
                        .as_deref()
                        .and_then(|json| serde_json::from_str(json).ok())
                        .unwrap_or(Json::Bool(false)),
                ),
            };
        }
    }
    let mut resolved = flags
        .iter()
        .zip(resolved)
        .map(|(entry, value)| (entry.flag.name().to_owned(), value))
        .collect::<Map<_, _>>();
    resolved.sort_keys();
    Ok(resolved)
}

#[doc(hidden)]
pub trait __Flag: Send + Sync {
    type Value: Send;
    fn __is_active(value: &Self::Value) -> bool;
    fn __inactive() -> Self::Value;
    fn __write_everyone(
        self,
        value: Option<Self::Value>,
    ) -> impl Future<Output = Result<()>> + Send;
}

#[doc(hidden)]
pub trait __For<S: HasFeatures>: __Flag {
    fn __value(self, scope: Option<&S>) -> impl Future<Output = Result<Self::Value>> + Send;
    fn __write(
        self,
        scope: Option<&S>,
        value: Option<Self::Value>,
    ) -> impl Future<Output = Result<()>> + Send;
}

#[doc(hidden)]
pub trait __Activate: __Flag {
    fn __active(&self) -> Result<Self::Value>;
}

#[doc(hidden)]
pub trait __ActivateWith<T>: __Flag {
    fn __with(&self, value: T) -> Result<Self::Value>;
}

impl<F: Feature> __Flag for F {
    type Value = F::Value;
    fn __is_active(value: &Self::Value) -> bool {
        value.is_active()
    }
    fn __inactive() -> Self::Value {
        F::Value::inactive()
    }
    async fn __write_everyone(self, value: Option<Self::Value>) -> Result<()> {
        write_everyone(F::NAME, value).await
    }
}

async fn write_everyone<V: super::sealed::Value>(name: &str, value: Option<V>) -> Result<()> {
    check::write_everyone(name, value.as_ref().map(V::encode).transpose()?).await
}

impl<F: Feature<Scope = S>, S: HasFeatures> __For<S> for F {
    async fn __value(self, scope: Option<&S>) -> Result<Self::Value> {
        check::value::<F>(scope).await
    }
    async fn __write(self, scope: Option<&S>, value: Option<Self::Value>) -> Result<()> {
        check::write::<F>(scope, value).await
    }
}

impl<F: Feature<Value = bool>> __Activate for F {
    fn __active(&self) -> Result<bool> {
        Ok(true)
    }
}

pub(super) struct Activation<T>(T);

impl<T> From<T> for Activation<T> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

impl<T: Clone> From<&T> for Activation<T> {
    fn from(value: &T) -> Self {
        Self(value.clone())
    }
}

impl<F, T, I> __ActivateWith<I> for F
where
    F: Feature<Value = Option<T>>,
    I: Into<Activation<T>>,
{
    fn __with(&self, value: I) -> Result<Self::Value> {
        Ok(Some(value.into().0))
    }
}

impl __Flag for &AnyFlag {
    type Value = Json;
    fn __is_active(value: &Json) -> bool {
        *value != Json::Bool(false)
    }
    fn __inactive() -> Json {
        Json::Bool(false)
    }
    async fn __write_everyone(self, value: Option<Json>) -> Result<()> {
        match &self.0 {
            Kind::Defined(flag) => (flag.write_everyone)(value).await,
            Kind::External(name) => check::write_everyone(name, value).await,
        }
    }
}

impl<S: HasFeatures> __For<S> for &AnyFlag {
    async fn __value(self, scope: Option<&S>) -> Result<Json> {
        if let Kind::Defined(flag) = self.0 {
            AnyFlag::expect_scope::<S>(flag)?;
        }
        let store = super::store().await?;
        let flags = [ScopedFlag::new(self.clone(), scope, check::key(scope))];
        let mut results = values(&flags, store.as_ref()).await?;
        Ok(results
            .remove(self.name())
            .expect("每个已查询特性都有返回值"))
    }
    async fn __write(self, scope: Option<&S>, value: Option<Json>) -> Result<()> {
        match &self.0 {
            Kind::Defined(flag) => {
                AnyFlag::expect_scope::<S>(flag)?;
                (flag.write)(scope.map(|scope| scope as &(dyn Any + Send + Sync)), value).await
            }
            Kind::External(name) => check::write_json(name, check::key(scope), value).await,
        }
    }
}

impl __Activate for &AnyFlag {
    fn __active(&self) -> Result<Json> {
        if self.is_rich() {
            return Err(crate::fail(format!(
                "特性 {} 须用 activate_with 提供值",
                self.name()
            )));
        }
        Ok(Json::Bool(true))
    }
}

impl<I: Into<Activation<Json>>> __ActivateWith<I> for &AnyFlag {
    fn __with(&self, value: I) -> Result<Json> {
        if !self.is_rich() && !self.is_external() {
            return Err(crate::fail(format!(
                "布尔特性 {} 须用 activate 启用",
                self.name()
            )));
        }
        let value = value.into().0;
        if value == Json::Bool(false) {
            return Err(crate::abort_with(
                422,
                format!(
                    "特性 `{}` 的值不能为 false，请使用 deactivate 停用",
                    self.name()
                ),
            ));
        }
        Ok(value)
    }
}

impl __Flag for AnyFlag {
    type Value = Json;
    fn __is_active(value: &Json) -> bool {
        <&AnyFlag>::__is_active(value)
    }
    fn __inactive() -> Json {
        <&AnyFlag>::__inactive()
    }
    async fn __write_everyone(self, value: Option<Json>) -> Result<()> {
        (&self).__write_everyone(value).await
    }
}

impl<S: HasFeatures> __For<S> for AnyFlag {
    async fn __value(self, scope: Option<&S>) -> Result<Json> {
        (&self).__value(scope).await
    }
    async fn __write(self, scope: Option<&S>, value: Option<Json>) -> Result<()> {
        (&self).__write(scope, value).await
    }
}

impl __Activate for AnyFlag {
    fn __active(&self) -> Result<Json> {
        <&AnyFlag>::__active(&self)
    }
}

impl<I: Into<Activation<Json>>> __ActivateWith<I> for AnyFlag {
    fn __with(&self, value: I) -> Result<Json> {
        <&AnyFlag>::__with(&self, value)
    }
}
