use std::{future::Future, sync::Arc};

use futures_util::future::BoxFuture;
use serde::{Serialize, de::DeserializeOwned};

use super::Run;
use crate::{Error, Result, fail};

#[doc(hidden)]
pub trait __WorkflowResult {
    type Output: Serialize + DeserializeOwned + Send + 'static;
    fn into_result(self) -> Result<Self::Output>;
}

impl __WorkflowResult for () {
    type Output = ();
    fn into_result(self) -> Result<()> {
        Ok(())
    }
}

impl<T: Serialize + DeserializeOwned + Send + 'static> __WorkflowResult for Result<T> {
    type Output = T;
    fn into_result(self) -> Result<T> {
        self
    }
}

#[doc(hidden)]
pub async fn __resolve_dependency<T: crate::container::__ServiceDependency>() -> Result<T> {
    let container =
        crate::support::facades::current_container().ok_or_else(|| fail("缺少工作流应用上下文"))?;
    Ok(T::resolve(&container).await?)
}

/// 可从持久化输入恢复的工作流声明。
pub trait Workflow: crate::queue::Queueable {
    const NAME: &'static str;
    type Output: Serialize + DeserializeOwned + Send + 'static;

    fn queue() -> Option<&'static str> {
        None
    }

    fn handle(self, run: &Run) -> impl Future<Output = Result<Self::Output>> + Send;

    fn failed(self, _error: &Error) -> impl Future<Output = Result<()>> + Send {
        async { Ok(()) }
    }

    fn start(self) -> super::PendingStart<Self> {
        super::PendingStart::new(self)
    }
}

type Handler =
    fn(String, Arc<Run>) -> BoxFuture<'static, Result<BoxFuture<'static, Result<String>>>>;
type Failed = for<'a> fn(String, &'a Error) -> BoxFuture<'a, Result<()>>;

/// 编译期工作流注册表，供各应用进程共同识别持久化名称。
#[doc(hidden)]
pub struct __Registration {
    pub(super) name: &'static str,
    pub(super) handle: Handler,
    pub(super) failed: Failed,
}

impl __Registration {
    pub const fn new<W: Workflow>() -> Self {
        Self {
            name: W::NAME,
            handle: handle::<W>,
            failed: failed::<W>,
        }
    }

    pub(crate) fn find(name: &str) -> Result<&'static Self> {
        inventory::iter::<Self>
            .into_iter()
            .find(|entry| entry.name == name)
            .ok_or_else(|| fail(format!("未注册工作流 {name}")))
    }

    pub(super) fn validate() -> Result<()> {
        let mut names = std::collections::HashSet::new();
        for registration in inventory::iter::<Self> {
            if registration.name.is_empty() || !names.insert(registration.name) {
                return Err(fail(format!(
                    "无效或重复的工作流名称 {}",
                    registration.name
                )));
            }
        }
        Ok(())
    }
}

inventory::collect!(__Registration);

fn handle<W: Workflow>(
    input: String,
    run: Arc<Run>,
) -> BoxFuture<'static, Result<BoxFuture<'static, Result<String>>>> {
    Box::pin(async move {
        let workflow = W::__restore(serde_json::from_str(&input)?).await?;
        Ok(Box::pin(async move {
            let output = workflow.handle(&run).await?;
            Ok(serde_json::to_string(&output)?)
        }) as BoxFuture<'static, Result<String>>)
    })
}

fn failed<'a, W: Workflow>(input: String, error: &'a Error) -> BoxFuture<'a, Result<()>> {
    Box::pin(async move {
        let workflow = W::__restore(serde_json::from_str(&input)?).await?;
        workflow.failed(error).await
    })
}
