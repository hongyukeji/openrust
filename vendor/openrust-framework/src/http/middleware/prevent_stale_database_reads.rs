use std::time::Duration;

use crate::{
    contracts::{http::Middleware, session::Session as _},
    database::Db,
    http::{HttpError, HttpFuture, BorrowedNext, Request, Response},
    time::{Timestamp, ZonedDateTimeArithmetic},
};

const LAST_WRITE: &str = "_database_modified_at";

/// 同一会话近期写入后，让默认连接的读取暂时使用写库。
/// 应在 Web 组启动会话后运行。只读请求不会延长窗口。
#[derive(Debug, Clone, Copy)]
pub struct PreventStaleDatabaseReads(Duration);

impl PreventStaleDatabaseReads {
    #[must_use]
    pub fn new(window: impl Into<ZonedDateTimeArithmetic>) -> Self {
        Self(crate::task::exact_duration(window))
    }
}

impl Default for PreventStaleDatabaseReads {
    fn default() -> Self {
        Self(Duration::from_secs(2))
    }
}

impl Middleware for PreventStaleDatabaseReads {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if self.0.is_zero() {
                return Ok(next.run(request).await);
            }
            let last_write = request
                .session()?
                .get(LAST_WRITE)
                .and_then(|value| value.as_str())
                .and_then(|value| value.parse::<Timestamp>().ok());
            let connection = Db::default_connection()?;
            if let Some(last_write) = last_write {
                let cutoff = crate::time::clock_timestamp()
                    .checked_sub(self.0)
                    .unwrap_or(Timestamp::MIN);
                if last_write > cutoff {
                    connection.use_write_connection_when_reading(true);
                }
            }
            let response = next.run(request).await;
            if connection.has_modified_records() {
                request.session_mut()?.put(
                    LAST_WRITE,
                    serde_json::Value::String(crate::time::clock_timestamp().to_string()),
                )?;
            }
            Ok(response)
        })
    }
}
