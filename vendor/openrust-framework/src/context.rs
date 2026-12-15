//! 当前应用执行作用域中的公开及隐藏数据。

mod memo;
pub(crate) use memo::Memos;
pub use memo::{once, once_for};

use std::{future::Future, sync::Arc};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{
    log::context::{Context as Facade, Repository},
    task::CapturedScope,
};

/// 可传递给独立异步任务的当前执行作用域。克隆共享同一作用域。
#[derive(Clone)]
pub struct Context(Arc<CapturedScope>);

impl Context {
    pub(crate) fn command_span(&self) -> tracing::Span {
        self.0.command_span.clone()
    }

    pub fn current() -> Option<Self> {
        CapturedScope::capture().map(|scope| Self(Arc::new(scope)))
    }

    pub fn scope<F: Future>(self, future: F) -> impl Future<Output = F::Output> {
        self.0.bind_shared(future)
    }

    pub(crate) fn is_current_request(&self) -> bool {
        self.0.is_current_request()
    }

    #[must_use]
    pub fn is_request(&self) -> bool {
        self.0.is_request()
    }
}

#[track_caller]
fn repository() -> Arc<Repository> {
    Facade::repository().expect("当前任务没有应用上下文")
}

#[track_caller]
pub fn add(key: &str, value: impl Serialize) {
    let repository = repository();
    match serde_json::to_value(value) {
        Ok(value) => repository.add(key, value),
        Err(error) => tracing::error!(key, %error, "上下文数据无法序列化为 JSON"),
    }
}

#[track_caller]
pub fn add_hidden(key: &str, value: impl Serialize) {
    let repository = repository();
    match serde_json::to_value(value) {
        Ok(value) => repository.add_hidden(key, value),
        Err(error) => tracing::error!(key, %error, "隐藏上下文数据无法序列化为 JSON"),
    }
}

#[track_caller]
#[must_use]
pub fn get<T: DeserializeOwned>(key: &str) -> Option<T> {
    serde_json::from_value(repository().only(&[key]).remove(key)?).ok()
}

#[track_caller]
#[must_use]
pub fn get_hidden<T: DeserializeOwned>(key: &str) -> Option<T> {
    serde_json::from_value(repository().only_hidden(&[key]).remove(key)?).ok()
}

#[track_caller]
#[must_use]
pub fn has(key: &str) -> bool {
    repository().has(key)
}

#[track_caller]
pub fn forget(key: &str) {
    repository().forget(key);
}

#[track_caller]
pub fn forget_hidden(key: &str) {
    repository().forget_hidden(key);
}

#[track_caller]
#[must_use]
pub fn all() -> Map<String, Value> {
    repository().all()
}
