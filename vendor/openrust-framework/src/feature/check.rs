use std::{
    any::Any,
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, PoisonError},
};

use serde_json::Value as Json;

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
pub struct Memos(Mutex<HashMap<&'static str, HashMap<ScopeKey, Json>>>);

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

enum Lookup<V> {
    Decided(V),
    Missing(ScopeKey),
}

struct Check {
    fakes: Arc<Fakes>,
    memos: Arc<Memos>,
}

impl Check {
    fn current() -> Result<Self> {
        let container = current_container().ok_or(BindingResolutionError::FacadeNotSet)?;
        Ok(Self {
            fakes: container.make()?,
            memos: container.make()?,
        })
    }

    fn lookup<F: Feature>(&self, scope: Option<&F::Scope>) -> Lookup<F::Value> {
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
        let memo = self
            .memos
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(F::NAME)
            .and_then(|scopes| scopes.get(&key))
            .cloned();
        match memo.and_then(F::Value::decode) {
            Some(value) => Lookup::Decided(value),
            None => Lookup::Missing(key),
        }
    }

    async fn settle<F: Feature>(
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
        let json = self
            .memos
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(F::NAME)
            .or_default()
            .entry(key)
            .or_insert(json)
            .clone();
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
        .get_many(F::NAME, std::slice::from_ref(&key))
        .await?
        .remove(key.as_str());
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
    let mut stored = store.get_many(F::NAME, &keys).await?;
    for (scope, key) in pending {
        let existing = stored.remove(key.as_str());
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
    let check = Check::current()?;
    let key = key(scope);
    let value = value
        .as_ref()
        .map(super::sealed::Value::encode)
        .transpose()?;
    super::store()
        .await?
        .write(F::NAME, &key, value.clone())
        .await?;
    let mut memos = check.memos.0.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(value) = value {
        memos.entry(F::NAME).or_default().insert(key, value);
    } else if let Some(scopes) = memos.get_mut(F::NAME) {
        scopes.remove(&key);
    }
    Ok(())
}

fn key<S: HasFeatures>(scope: Option<&S>) -> ScopeKey {
    scope.map_or_else(
        || ScopeKey("__feature_null".into()),
        HasFeatures::feature_key,
    )
}
