use std::time::Duration;

use crate::session::{SessionFuture, SessionResult};

/// Stores encoded session payloads for a configured lifetime.
pub trait SessionHandler: Send + Sync {
    fn read<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<Option<Vec<u8>>>>;

    fn write<'a>(
        &'a mut self,
        id: &'a str,
        payload: &'a [u8],
    ) -> SessionFuture<'a, SessionResult<()>>;

    fn destroy<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<()>>;

    /// 清理匹配已失效凭据的其他会话。按用户索引筛选后，仍须核对会话正文。
    fn destroy_other_sessions<'a>(
        &'a mut self,
        _user_id: &'a crate::database::Value,
        _except: &'a str,
        _matches: &'a (dyn Fn(&[u8]) -> bool + Send + Sync),
    ) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async { Ok(()) })
    }

    fn gc(&mut self, max_lifetime: Duration) -> SessionFuture<'_, SessionResult<Option<u64>>>;
}
