//! 类型化队列回调，在所属链或批次到达终态时恢复输入。

use std::future::Future;

use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Batch, MissingModels, Queueable};
use crate::{Error, Result};

pub trait Callback: Queueable {
    const NAME: &'static str;
    const FAIL_WHEN_MISSING_MODELS: bool = false;
}

pub trait Then: Callback {
    fn then(self, batch: &Batch) -> impl Future<Output = Result<()>> + Send;
}

pub trait Catch: Callback {
    fn catch(self, batch: Option<&Batch>, error: &Error)
    -> impl Future<Output = Result<()>> + Send;
}

pub trait ChainCatch: Catch {}

pub trait Finally: Callback {
    fn finally(self, batch: &Batch) -> impl Future<Output = Result<()>> + Send;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum ChainCatchEntry {
    Named(String),
    Typed(EncodedCallback),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncodedCallback {
    callback: String,
    data: Value,
    #[serde(skip)]
    pub(super) dispatched_rows: Option<std::sync::Arc<super::__queueable::ModelRows>>,
}

impl PartialEq for EncodedCallback {
    fn eq(&self, other: &Self) -> bool {
        self.callback == other.callback && self.data == other.data
    }
}

impl EncodedCallback {
    pub fn new<C: Callback>(callback: C) -> Result<Self> {
        let mut rows = super::__queueable::ModelRows::default();
        let data = super::__queueable::store("callback", C::NAME, &callback, &mut rows)?;
        Ok(Self {
            callback: C::NAME.to_owned(),
            data,
            dispatched_rows: Some(std::sync::Arc::new(rows)),
        })
    }

    pub(crate) fn name(&self) -> &str {
        &self.callback
    }

    pub(super) fn decode_dispatched<C: Callback>(&self) -> std::sync::Arc<C> {
        let rows = self.dispatched_rows.as_ref().expect("回调缺少派发快照");
        std::sync::Arc::new(
            C::__assemble(self.data.clone(), rows)
                .unwrap_or_else(|error| panic!("回调 {} 恢复失败：{error}", C::NAME)),
        )
    }

    pub async fn run(&self, point: Point<'_>) -> Result<()> {
        let mut entries = inventory::iter::<__CallbackRegistration>
            .into_iter()
            .filter(|entry| entry.name == self.callback);
        let entry = entries
            .next()
            .ok_or_else(|| crate::fail(format!("未注册队列回调 {}", self.callback)))?;
        if entries.next().is_some() {
            return Err(crate::fail(format!("队列回调名称重复 {}", self.callback)));
        }
        let data = self.data.clone();
        let (method, future) = match point {
            Point::Then(batch) => ("then", entry.then.map(|call| call(data, batch))),
            Point::Catch(batch, error) => {
                ("catch", entry.catch.map(|call| call(data, batch, error)))
            }
            Point::Finally(batch) => ("finally", entry.finally.map(|call| call(data, batch))),
        };
        let future = future
            .ok_or_else(|| crate::fail(format!("队列回调 {} 缺少 {method} 方法", self.callback)))?;
        crate::errors::panic::catch(false, future)
            .await
            .map_err(|error| error.into_error())?
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Point<'a> {
    Then(&'a Batch),
    Catch(Option<&'a Batch>, &'a Error),
    Finally(&'a Batch),
}

type OnBatch = for<'a> fn(Value, &'a Batch) -> BoxFuture<'a, Result<()>>;
type OnCatch = for<'a> fn(Value, Option<&'a Batch>, &'a Error) -> BoxFuture<'a, Result<()>>;

#[doc(hidden)]
pub struct __CallbackRegistration {
    pub(super) name: &'static str,
    pub(super) type_name: fn() -> &'static str,
    then: Option<OnBatch>,
    catch: Option<OnCatch>,
    finally: Option<OnBatch>,
}

impl __CallbackRegistration {
    pub const fn new<C: Callback>() -> Self {
        Self {
            name: C::NAME,
            type_name: std::any::type_name::<C>,
            then: None,
            catch: None,
            finally: None,
        }
    }

    pub const fn then<C: Then>(mut self) -> Self {
        self.then = Some(run_then::<C>);
        self
    }

    pub const fn catch<C: Catch>(mut self) -> Self {
        self.catch = Some(run_catch::<C>);
        self
    }

    pub const fn finally<C: Finally>(mut self) -> Self {
        self.finally = Some(run_finally::<C>);
        self
    }
}

inventory::collect!(__CallbackRegistration);

async fn restore<C: Callback>(data: Value) -> Result<Option<C>> {
    match C::__restore(data).await {
        Ok(callback) => Ok(Some(callback)),
        Err(error)
            if error.downcast_ref::<MissingModels>().is_some() && !C::FAIL_WHEN_MISSING_MODELS =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn run_then<C: Then>(data: Value, batch: &Batch) -> BoxFuture<'_, Result<()>> {
    Box::pin(async move {
        if let Some(callback) = restore::<C>(data).await? {
            callback.then(batch).await?;
        }
        Ok(())
    })
}

fn run_catch<'a, C: Catch>(
    data: Value,
    batch: Option<&'a Batch>,
    error: &'a Error,
) -> BoxFuture<'a, Result<()>> {
    Box::pin(async move {
        if let Some(callback) = restore::<C>(data).await? {
            callback.catch(batch, error).await?;
        }
        Ok(())
    })
}

fn run_finally<C: Finally>(data: Value, batch: &Batch) -> BoxFuture<'_, Result<()>> {
    Box::pin(async move {
        if let Some(callback) = restore::<C>(data).await? {
            callback.finally(batch).await?;
        }
        Ok(())
    })
}
