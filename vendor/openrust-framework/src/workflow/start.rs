use std::{collections::BTreeMap, future::IntoFuture, marker::PhantomData};

use futures_util::future::BoxFuture;

use super::{
    __Registration, RunId, Workflow,
    advance::schedule,
    store::{Created, NewRun},
};
use crate::{
    Result, fail,
    queue::QueueFacade,
    time::{Moment, Timestamp},
};

/// 等待后创建持久化运行，并派发首次推进任务。
#[must_use = "必须等待启动请求"]
pub struct PendingStart<W, S = RunId> {
    workflow: W,
    connection: Option<String>,
    queue: Option<String>,
    delay: Option<Moment>,
    attributes: BTreeMap<String, String>,
    unique: Option<String>,
    purge: bool,
    tokens: Vec<String>,
    marker: PhantomData<fn() -> S>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Started {
    New(RunId),
    Existing(RunId),
    Pending(RunId),
}

impl Started {
    pub const fn id(self) -> RunId {
        match self {
            Self::New(id) | Self::Existing(id) | Self::Pending(id) => id,
        }
    }
}

impl<W: Workflow> PendingStart<W> {
    pub(super) fn new(workflow: W) -> Self {
        Self {
            workflow,
            connection: None,
            queue: None,
            delay: None,
            attributes: BTreeMap::new(),
            unique: None,
            purge: false,
            tokens: Vec::new(),
            marker: PhantomData,
        }
    }

    pub fn unique(self, key: impl Into<String>) -> PendingStart<W, Started> {
        PendingStart {
            workflow: self.workflow,
            connection: self.connection,
            queue: self.queue,
            delay: self.delay,
            attributes: self.attributes,
            unique: Some(key.into()),
            purge: self.purge,
            tokens: self.tokens,
            marker: PhantomData,
        }
    }
}

impl<W: Workflow, S> PendingStart<W, S> {
    pub fn on_connection(mut self, connection: impl Into<String>) -> Self {
        self.connection = Some(connection.into());
        self
    }

    pub fn on_queue(mut self, queue: impl Into<String>) -> Self {
        self.queue = Some(queue.into());
        self
    }

    pub fn delay(mut self, delay: impl Into<Moment>) -> Self {
        self.delay = Some(delay.into());
        self
    }

    pub fn attribute(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.attributes.insert(name.into(), value.into());
        self
    }

    pub fn claim(mut self, token: impl AsRef<str>) -> Self {
        self.tokens.push(token.as_ref().to_owned());
        self
    }

    pub fn purge_when_finished(mut self) -> Self {
        self.purge = true;
        self
    }

    async fn send(self) -> Result<Started> {
        __Registration::find(W::NAME)?;
        let connection = QueueFacade::connection(self.connection.as_deref())?;
        let queue = self
            .queue
            .or_else(|| W::queue().map(str::to_owned))
            .unwrap_or_else(|| connection.default_queue().to_owned());
        let connection = self
            .connection
            .unwrap_or_else(|| connection.get_connection_name());
        let id = RunId::generate();
        let mut rows = crate::queue::__queueable::ModelRows::new();
        let input =
            crate::queue::__queueable::store("workflow", W::NAME, &self.workflow, &mut rows)?;
        if let Some(recording) = super::fake::active()? {
            let pending = crate::database::Db::has_active_transaction()?;
            crate::database::Db::after_commit(move || async move {
                recording.record(W::NAME, input, rows, connection, queue);
                Ok(())
            })
            .await?;
            return Ok(if pending {
                Started::Pending(id)
            } else {
                Started::New(id)
            });
        }
        let now = super::now();
        let wake_at = self
            .delay
            .and_then(|delay| Timestamp::try_from(delay.time()).ok())
            .map_or(now, |at| at.max(now));
        let mut run = NewRun::__starting(
            id,
            W::NAME.to_owned(),
            input.to_string(),
            super::encode_context(crate::log::context::Context::repository()?.as_ref())?,
            (connection, queue),
            now,
        );
        run.wake_at = wake_at;
        run.attributes = self.attributes;
        run.unique = self.unique;
        run.purge = self.purge;
        run.tokens = self.tokens;
        let store = super::store().await?;
        let start = async move {
            match store.create(run.clone()).await? {
                Created::Saved => {}
                Created::Existing(existing) => return Ok(Started::Existing(existing)),
                Created::Taken { token, owner } => {
                    return Err(fail(format!("工作流 token {token} 已被运行 {owner} 占用")));
                }
            }
            schedule(
                id,
                &run.workflow,
                &run.connection,
                &run.queue,
                Some(wake_at),
            )
            .await?;
            Ok(Started::New(id))
        };
        if crate::database::Db::has_active_transaction()? {
            crate::database::Db::after_commit(move || async move {
                start
                    .await
                    .map(drop)
                    .map_err(|error| crate::database::DatabaseError::AfterCommit {
                        source: Box::new(std::io::Error::other(error.to_string())),
                    })
            })
            .await?;
            return Ok(Started::Pending(id));
        }
        start.await
    }
}

impl<W: Workflow> IntoFuture for PendingStart<W> {
    type Output = Result<RunId>;
    type IntoFuture = BoxFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move { self.send().await.map(Started::id) })
    }
}

impl<W: Workflow> IntoFuture for PendingStart<W, Started> {
    type Output = Result<Started>;
    type IntoFuture = BoxFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.send())
    }
}
