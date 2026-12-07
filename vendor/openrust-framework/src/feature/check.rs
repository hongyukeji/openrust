use std::{
    any::Any,
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, PoisonError},
};

use serde_json::{Map, Value as Json};

use super::{__Store, Feature, HasFeatures, ScopeKey, sealed::Value as _};
use crate::{
    Result,
    contracts::container::{BindingResolutionError, Container as _},
    support::facades::current_container,
};

type Using<F> =
    Box<dyn for<'a> Fn(<F as Feature>::__Input<'a>) -> <F as Feature>::Value + Send + Sync>;

#[derive(Clone)]
enum Fake {
    Value(Json),
    Using(Arc<dyn Any + Send + Sync>),
}

/// 当前应用的特性替身。
#[derive(Default)]
pub struct Fakes(Mutex<HashMap<&'static str, Fake>>);

/// 当前执行上下文已读取或写入的持久值。
#[derive(Default)]
pub struct Memos {
    values: Mutex<HashMap<String, HashMap<ScopeKey, Json>>>,
    shared: Mutex<Option<Map<String, Json>>>,
}

impl Memos {
    pub(super) fn share(&self, values: Map<String, Json>) {
        *self.shared.lock().unwrap_or_else(PoisonError::into_inner) = Some(values);
    }

    pub(super) fn shared_value(&self, name: &str) -> Option<Option<Json>> {
        self.shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|values| values.get(name).cloned())
    }
}

impl Fakes {
    #[track_caller]
    fn current() -> Arc<Self> {
        current_container()
            .expect("特性替身须在应用上下文中安装")
            .make::<Self>()
            .expect("应用尚未注册特性替身")
    }
}

#[track_caller]
pub fn fake<F: Feature>(_: F, value: F::Value) {
    let json = value
        .encode()
        .unwrap_or_else(|error| panic!("特性 {} 的替身值无法序列化：{error}", F::NAME));
    let previous = Fakes::current()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(F::NAME, Fake::Value(json));
    drop(previous);
}

#[track_caller]
pub fn fake_using<F: Feature>(
    _: F,
    using: impl for<'a> Fn(F::__Input<'a>) -> F::Value + Send + Sync + 'static,
) {
    let using: Using<F> = Box::new(using);
    let previous = Fakes::current()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(F::NAME, Fake::Using(Arc::new(using)));
    drop(previous);
}

pub(super) enum Lookup<V> {
    Decided(V),
    Missing(ScopeKey),
}

pub(super) struct Check {
    fakes: Arc<Fakes>,
    memos: Arc<Memos>,
}

impl Check {
    pub(super) fn current() -> Result<Self> {
        let container = current_container().ok_or(BindingResolutionError::FacadeNotSet)?;
        Ok(Self {
            fakes: container.make()?,
            memos: container.make()?,
        })
    }

    pub(super) fn lookup<F: Feature>(&self, scope: Option<&F::Scope>) -> Lookup<F::Value> {
        let fake = self
            .fakes
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(F::NAME)
            .cloned();
        match fake {
            Some(Fake::Value(json)) => {
                if let Some(value) = F::Value::decode(json) {
                    return Lookup::Decided(value);
                }
            }
            Some(Fake::Using(using)) => {
                let using = using
                    .downcast_ref::<Using<F>>()
                    .expect("特性替身按声明类型注册");
                return Lookup::Decided(F::__input(scope).map_or_else(F::Value::inactive, using));
            }
            None => {}
        }
        if let Some(value) = F::__before(scope) {
            return Lookup::Decided(value);
        }
        if F::__input(scope).is_none() {
            return Lookup::Decided(F::Value::inactive());
        }
        let key = key(scope);
        match self.memo(F::NAME, &key).and_then(F::Value::decode) {
            Some(value) => Lookup::Decided(value),
            None => Lookup::Missing(key),
        }
    }

    pub(super) fn memo(&self, name: &str, key: &ScopeKey) -> Option<Json> {
        self.memos
            .values
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(name)
            .and_then(|scopes| scopes.get(key))
            .cloned()
    }

    pub(super) fn remember(&self, name: &str, key: ScopeKey, json: Json) -> Json {
        self.memos
            .values
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(name.to_owned())
            .or_default()
            .entry(key)
            .or_insert(json)
            .clone()
    }

    pub(super) async fn settle<F: Feature>(
        &self,
        store: &dyn __Store,
        scope: Option<&F::Scope>,
        key: ScopeKey,
        stored: Option<String>,
    ) -> Result<F::Value> {
        let stored_json = stored
            .as_deref()
            .and_then(|text| serde_json::from_str::<Json>(text).ok());
        let json = match stored_json.filter(|json| F::Value::decode(json.clone()).is_some()) {
            Some(json) => json,
            None => {
                let resolve = F::__resolve(scope).expect("已核对特性的作用域参数");
                let value = resolve.await?.encode()?;
                store
                    .save_resolved(
                        F::NAME,
                        &key,
                        |json| F::Value::decode(json.clone()).is_some(),
                        value,
                        stored.is_some(),
                    )
                    .await?
            }
        };
        let json = self.remember(F::NAME, key, json);
        F::Value::decode(json)
            .ok_or_else(|| crate::fail(format!("特性 {} 的存储值无法解码", F::NAME)))
    }
}

pub(super) async fn value<F: Feature>(scope: Option<&F::Scope>) -> Result<F::Value> {
    let check = Check::current()?;
    let key = match check.lookup::<F>(scope) {
        Lookup::Decided(value) => return Ok(value),
        Lookup::Missing(key) => key,
    };
    let store = super::store().await?;
    let stored = store
        .get_many(&[F::NAME], std::slice::from_ref(&key))
        .await?
        .remove(&(F::NAME.into(), key.as_str().into()));
    check.settle::<F>(store.as_ref(), scope, key, stored).await
}

pub async fn load<'scope, F: Feature>(
    _: F,
    scopes: impl IntoIterator<Item = &'scope F::Scope>,
) -> Result<()> {
    let check = Check::current()?;
    let mut seen = HashSet::new();
    let pending = scopes
        .into_iter()
        .filter_map(|scope| match check.lookup::<F>(Some(scope)) {
            Lookup::Missing(key) if seen.insert(key.clone()) => Some((scope, key)),
            _ => None,
        })
        .collect::<Vec<_>>();
    if pending.is_empty() {
        return Ok(());
    }
    let store = super::store().await?;
    let keys = pending
        .iter()
        .map(|(_, key)| key.clone())
        .collect::<Vec<_>>();
    let mut stored = store.get_many(&[F::NAME], &keys).await?;
    for (scope, key) in pending {
        let existing = stored.remove(&(F::NAME.into(), key.as_str().into()));
        check
            .settle::<F>(store.as_ref(), Some(scope), key, existing)
            .await?;
    }
    Ok(())
}

pub(super) async fn write<F: Feature>(
    scope: Option<&F::Scope>,
    value: Option<F::Value>,
) -> Result<()> {
    if F::__input(scope).is_none() {
        return Err(crate::fail(format!("特性 {} 不接受游客作用域", F::NAME)));
    }
    let value = value
        .as_ref()
        .map(super::sealed::Value::encode)
        .transpose()?;
    write_json(F::NAME, key(scope), value).await
}

pub(super) async fn write_json(name: &str, key: ScopeKey, value: Option<Json>) -> Result<()> {
    let check = Check::current()?;
    super::store()
        .await?
        .write(name, &key, value.clone())
        .await?;
    let mut memos = check
        .memos
        .values
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(value) = value {
        memos.entry(name.to_owned()).or_default().insert(key, value);
    } else if let Some(scopes) = memos.get_mut(name) {
        scopes.remove(&key);
    }
    Ok(())
}

pub(super) async fn write_everyone(name: &str, value: Option<Json>) -> Result<()> {
    let check = Check::current()?;
    super::store().await?.write_everyone(name, value).await?;
    check
        .memos
        .values
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(name);
    Ok(())
}

pub(super) fn key<S: HasFeatures>(scope: Option<&S>) -> ScopeKey {
    scope.map_or_else(
        || ScopeKey("__feature_null".into()),
        HasFeatures::feature_key,
    )
}
