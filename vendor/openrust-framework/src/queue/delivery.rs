//! 消息投递任务共用的重试策略。

use std::{error::Error, fmt, time::Duration};

use super::{DispatchOptions, JobOptions};
use crate::{container::Container, contracts::container::Container as _, time::Moment};

/// 邮件、短信与通知的投递位置及延迟。
#[derive(Debug, Default, Clone)]
pub struct Placement {
    pub connection: Option<String>,
    pub queue: Option<String>,
    pub delay: Option<Moment>,
}

impl Placement {
    /// 显式指定的值优先，其次是发送方默认值，最后使用队列配置。
    pub fn resolve(
        &self,
        services: &Container,
        connection: Option<&str>,
        queue: Option<&str>,
    ) -> crate::Result<(String, String)> {
        let manager = services.make::<super::QueueManager>()?;
        Ok(manager.route_delivery(
            self.connection.as_deref().or(connection),
            self.queue.as_deref().or(queue),
        )?)
    }

    pub(crate) fn into_options(self) -> DispatchOptions {
        DispatchOptions {
            connection: self.connection,
            queue: self.queue,
            delay: self.delay.map(Into::into),
            ..Default::default()
        }
    }
}

pub fn options() -> JobOptions {
    with_defaults(JobOptions::default())
}

pub(crate) fn with_defaults(mut options: JobOptions) -> JobOptions {
    if options.retry_until.is_none() && options.retry_for.is_none() {
        options.max_tries.get_or_insert(3);
    }
    if options.backoff.is_empty() {
        options.backoff = vec![Duration::from_secs(10), Duration::from_secs(60)];
    }
    options
}

/// 供应商明确拒绝，重复投递无法修复。
#[derive(Debug)]
pub struct Refused(pub String);

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for Refused {}

pub fn refused(error: &crate::Error) -> bool {
    error.chain().any(permanent)
}

fn permanent(error: &(dyn Error + 'static)) -> bool {
    error.is::<Refused>()
        || error
            .downcast_ref::<Rejection>()
            .is_some_and(|error| error.refused)
        || error
            .downcast_ref::<crate::http::client::Error>()
            .is_some_and(crate::http::client::Error::is_permanent)
}

pub fn refused_source(mut error: &(dyn Error + 'static)) -> bool {
    loop {
        if permanent(error) {
            return true;
        }
        let Some(source) = error.source() else {
            return false;
        };
        error = source;
    }
}

/// HTTP 投递被明确拒绝；超时、冲突和限流仍允许重试。
pub fn refused_status(status: u16) -> bool {
    crate::http::client::is_permanent_status(status)
}

/// 仅明确不可恢复的拒绝终止任务，临时错误交还 Worker。
pub fn settle<T>(attempt: &super::Attempt, delivered: crate::Result<T>) -> crate::Result<()> {
    match delivered {
        Ok(_) => Ok(()),
        Err(error) if refused(&error) => {
            attempt.fail(error);
            Ok(())
        }
        Err(error) => Err(error),
    }
}

pub async fn dispatch<J: super::Job>(
    job: J,
    display_name: Option<&str>,
    connection: String,
    queue: String,
    delay: Option<Moment>,
) -> crate::Result<()> {
    let mut pending = super::dispatch(job)
        .on_connection(connection)
        .on_queue(queue);
    if let Some(name) = display_name {
        pending = pending.display_name(name);
    }
    if let Some(delay) = delay {
        pending = pending.delay(delay);
    }
    pending.await.map(drop)
}

/// 供应商的拒绝响应。调试摘要不包含消息正文。
pub struct Rejection {
    provider: &'static str,
    message_kind: &'static str,
    message: String,
    response: crate::http::client::Error,
    refused: bool,
}

impl Rejection {
    pub fn new(
        provider: &'static str,
        message_kind: &'static str,
        response: crate::http::client::Response,
        message: String,
    ) -> Self {
        Self {
            provider,
            message_kind,
            message,
            response: crate::http::client::Error::Status(Box::new(response)),
            refused: false,
        }
    }

    #[must_use]
    pub fn refused(mut self) -> Self {
        self.refused = true;
        self
    }
}

impl fmt::Debug for Rejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let status = self
            .response
            .response()
            .map(|response| response.status().as_u16());
        f.debug_struct("Rejection")
            .field("provider", &self.provider)
            .field("message_kind", &self.message_kind)
            .field("status", &status)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for Rejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} 拒绝了{}：{}；{}",
            self.provider, self.message_kind, self.response, self.message
        )
    }
}

impl Error for Rejection {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.response)
    }
}

pub(crate) fn http_error(status: u16, summary: String) -> Box<dyn Error + Send + Sync> {
    if refused_status(status) {
        Box::new(Refused(summary))
    } else {
        summary.into()
    }
}
