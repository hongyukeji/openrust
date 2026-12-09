use std::time::Duration;

use crate::session::{SessionFuture, SessionResult};

/// 保存时的会话来源。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Write {
    /// 本次请求没有读取到持久会话，或已经生成新 ID。
    New,
    /// 本次请求读取到了持久会话。该记录不存在时跳过更新。
    Existing,
}

/// Stores encoded session payloads for a configured lifetime.
pub trait SessionHandler: Send + Sync {
    fn read<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<Option<Vec<u8>>>>;

    fn write<'a>(
        &'a mut self,
        id: &'a str,
        payload: &'a [u8],
    ) -> SessionFuture<'a, SessionResult<()>>;

    /// 按来源保存会话。支持条件更新的驱动应原子处理 `Write::Existing`。
    fn write_with_mode<'a>(
        &'a mut self,
        id: &'a str,
        payload: &'a [u8],
        _mode: Write,
    ) -> SessionFuture<'a, SessionResult<()>> {
        self.write(id, payload)
    }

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
