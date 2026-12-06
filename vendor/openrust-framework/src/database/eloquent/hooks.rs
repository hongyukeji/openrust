use std::future::Future;

use crate::database::DatabaseResult;

/// 声明式模型在数据库写入前执行的钩子。
#[diagnostic::on_unimplemented(
    message = "模型 `{Self}` 声明了 `#[model(hooks)]`，需要实现 `Hooks`"
)]
pub trait Hooks: Sized + Send + Sync + 'static {
    /// 删除模型对应的记录前执行。返回错误可终止本次删除。
    fn deleting(&self) -> impl Future<Output = DatabaseResult<()>> + Send {
        async { Ok(()) }
    }
}
