use std::time::Duration;

use crate::queue::{Delay, Payload, QueueFuture, QueueResult};

use super::{ClearableQueue, Job};

/// Counts observed together on a queue connection.
#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct QueueMetrics {
    pub size: u64,
    pub pending: Option<u64>,
    pub delayed: Option<u64>,
    pub reserved: Option<u64>,
    pub oldest_pending: Option<u64>,
    /// 由实际读取计数的驱动标记，经过托管或故障转移连接时仍保留。
    pub approximate: bool,
}

/// Dispatches and reserves jobs on a queue connection.
pub trait Queue: Send + Sync {
    fn get_connection_name(&self) -> String;

    /// 延迟工厂在检查可选能力之前提供实际驱动。普通连接无需额外解析。
    #[doc(hidden)]
    fn resolve_driver(&self) -> Option<QueueFuture<'_, QueueResult<std::sync::Arc<dyn Queue>>>> {
        None
    }

    /// 可选的实际连接投影，不要求所有自定义队列具有静态生命周期。
    fn into_any(
        self: std::sync::Arc<Self>,
    ) -> Option<std::sync::Arc<dyn std::any::Any + Send + Sync>> {
        None
    }

    fn clearable(&self) -> Option<&dyn ClearableQueue> {
        None
    }

    fn default_queue(&self) -> &str {
        "default"
    }

    fn size<'a>(&'a self, queue: Option<&'a str>) -> QueueFuture<'a, QueueResult<u64>>;

    fn metrics<'a>(&'a self, queue: Option<&'a str>) -> QueueFuture<'a, QueueResult<QueueMetrics>> {
        Box::pin(async move {
            Ok(QueueMetrics {
                size: self.size(queue).await?,
                ..QueueMetrics::default()
            })
        })
    }

    fn pending_size<'a>(
        &'a self,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<u64>>> {
        Box::pin(async move { Ok(self.metrics(queue).await?.pending) })
    }

    fn delayed_size<'a>(
        &'a self,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<u64>>> {
        Box::pin(async move { Ok(self.metrics(queue).await?.delayed) })
    }

    fn reserved_size<'a>(
        &'a self,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<u64>>> {
        Box::pin(async move { Ok(self.metrics(queue).await?.reserved) })
    }

    fn creation_time_of_oldest_pending_job<'a>(
        &'a self,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<u64>>> {
        Box::pin(async move { Ok(self.metrics(queue).await?.oldest_pending) })
    }

    /// 按输入顺序派发独立任务；驱动可合并同一队列的写入。
    fn bulk<'a>(&'a self, queue: &'a str, jobs: &'a [Payload]) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            for job in jobs {
                self.push(job, Some(queue)).await?;
            }
            Ok(())
        })
    }

    fn push<'a>(
        &'a self,
        payload: &'a Payload,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<String>>>;

    fn later<'a>(
        &'a self,
        delay: Delay,
        payload: &'a Payload,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<String>>>;

    fn push_in_transaction<'a>(
        &'a self,
        payload: &'a Payload,
        queue: Option<&'a str>,
        delay: Option<Delay>,
        _transaction: &'a mut crate::database::Transaction,
    ) -> QueueFuture<'a, QueueResult<Option<String>>> {
        match delay {
            Some(delay) => self.later(delay, payload, queue),
            None => self.push(payload, queue),
        }
    }

    fn pop<'a>(
        &'a self,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<Box<dyn Job>>>>;
    /// Reserves an available job or waits up to the supplied limit on blocking drivers.
    fn pop_within<'a>(
        &'a self,
        queue: Option<&'a str>,
        _wait: Duration,
    ) -> QueueFuture<'a, QueueResult<Option<Box<dyn Job>>>> {
        self.pop_now(queue)
    }

    fn pop_now<'a>(
        &'a self,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<Box<dyn Job>>>> {
        self.pop(queue)
    }
}
