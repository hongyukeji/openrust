use std::{future::IntoFuture, sync::Arc};

use futures_util::future::BoxFuture;

use super::{ErasedStore, Manager, RunId, RunInfo, events::RunCancelled, store};
use crate::{
    Result, fail,
    foundation::Application,
    support::facades::{App, Event, Facade},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Resumed {
    Delivered,
    NotFound,
    Pending,
}

/// 向持有 token 的工作流提交类型化恢复值，并在需要时唤醒运行。
pub fn resume<T: serde::Serialize>(
    token: impl Into<super::Token<T>>,
    value: T,
) -> impl std::future::Future<Output = Result<Resumed>> + Send + 'static {
    let token = String::from(token.into());
    let value = serde_json::to_string(&value);
    async move {
        let value = value?;
        let store = store().await?;
        let deliver = async move {
            match store.resume(&token, value).await? {
                super::store::Delivery::NotFound => Ok(Resumed::NotFound),
                super::store::Delivery::Queued(_) => Ok(Resumed::Delivered),
                super::store::Delivery::Due(id) => {
                    if let Some(run) = store.find(id).await?
                        && run.accepts_wakeup(None)
                    {
                        super::advance::schedule(
                            id,
                            &run.workflow,
                            &run.connection,
                            &run.queue,
                            None,
                        )
                        .await?;
                    }
                    Ok(Resumed::Delivered)
                }
            }
        };
        if crate::database::Db::has_active_transaction()? {
            crate::database::Db::after_commit(move || async move {
                deliver.await.map(drop).map_err(|error: crate::Error| {
                    crate::database::DatabaseError::AfterCommit {
                        source: error.into(),
                    }
                })
            })
            .await?;
            return Ok(Resumed::Pending);
        }
        deliver.await
    }
}

async fn run_info(store: &dyn ErasedStore, id: RunId) -> Result<Option<RunInfo>> {
    let Some(run) = store.find(id).await? else {
        return Ok(None);
    };
    let entries = store.entries(id).await?;
    Ok(Some(RunInfo::new(run, entries)))
}

/// 查询工作流运行及步骤快照。
pub async fn find(id: RunId) -> Result<Option<RunInfo>> {
    run_info(&*store().await?, id).await
}

/// 查询当前正在等待指定 token 的运行。
pub async fn waiting_for(token: impl AsRef<str>) -> Result<Option<RunInfo>> {
    let store = store().await?;
    match store.waiting(token.as_ref()).await? {
        Some(id) => run_info(&*store, id).await,
        None => Ok(None),
    }
}

/// 创建取消请求；在等待返回值时执行。
pub fn cancel(id: RunId) -> PendingCancel {
    let app = App::get_facade_application()
        .map_err(crate::Error::from)
        .and_then(|app| app.ok_or_else(|| fail("缺少工作流应用上下文")));
    PendingCancel {
        app,
        id,
        reason: None,
        filter: None,
    }
}

#[must_use = "必须等待取消请求以执行操作"]
pub struct PendingCancel {
    app: Result<Arc<Application>>,
    id: RunId,
    reason: Option<String>,
    filter: Option<store::Filter>,
}

impl PendingCancel {
    /// 仅在运行仍符合筛选条件时取消，忽略列表数量上限。
    pub fn matching(mut self, filter: store::Filter) -> Self {
        self.filter = Some(filter);
        self
    }

    pub fn reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }
}

impl IntoFuture for PendingCancel {
    type Output = Result<bool>;
    type IntoFuture = BoxFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let app = self.app?;
            let active = Arc::clone(&app);
            App::set_facade_application(Some(&active), async move {
                let store = app.make::<Manager>().await?.store()?;
                let Some(run) = store.find(self.id).await? else {
                    return Ok(false);
                };
                let now = crate::time::clock_timestamp();
                let cancelled = match self.filter {
                    Some(filter) => {
                        store
                            .cancel_matching(self.id, self.reason.clone(), now, filter)
                            .await?
                    }
                    None => store.cancel(self.id, self.reason.clone(), now).await?,
                };
                if !cancelled {
                    return Ok(false);
                }
                Event::dispatch(RunCancelled {
                    run_id: self.id,
                    workflow: run.workflow,
                    reason: self.reason,
                })
                .await?;
                Ok(true)
            })
            .await
        })
    }
}
