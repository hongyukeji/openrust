//! 只清理超过保留期的导入源文件和导出结果。独立于业务模块，停用资源后仍能清理。
use super::{TABLE, now, remove_source};
use openrust::{
    console::{ArtisanCommand, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output},
    database::query::Values,
    foundation::Application,
    http::HttpError,
    support::facades::{Artisan, Db},
};

struct Prune(CommandDefinition);

pub(crate) fn commands() -> Result<(), ConsoleError> {
    Artisan::add(Box::new(Prune(CommandDefinition::new(
        clap::Command::new("admin:transfers:prune")
            .about("删除过期的后台导入源文件与导出结果，保留任务回执"),
    ))))
}

impl ArtisanCommand for Prune {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        _: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let (removed, failed) = clean()
                .await
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            output
                .write_raw(&format!(
                    "已清理 {removed} 份导入导出文件，失败 {failed} 份\n"
                ))
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            Ok(i32::from(failed > 0))
        })
    }
}

async fn clean() -> Result<(u64, u64), HttpError> {
    let until = now();
    let mut after = 0_i64;
    let mut removed = 0;
    let mut failed = 0;
    loop {
        let rows = Db::table(TABLE)?
            .use_write_pdo()
            .where_not_null("file_key")
            .where_in("direction", vec!["import".into(), "export".into()])
            .r#where("expires_at", "<=", until)
            .r#where("id", ">", after)
            .order_by("id")
            .limit(100)
            .get_rows()
            .await?;
        if rows.is_empty() {
            return Ok((removed, failed));
        }
        for row in rows {
            after = row.try_get::<i64>("id")?;
            Db::table(TABLE)?
                .r#where("id", "=", after)
                .where_in(
                    "status",
                    vec!["failed".into(), "preparing".into(), "queued".into()],
                )
                .update(Values::new().set("status", "expired"))
                .await?;
            if remove_source(&row).await.is_ok() {
                removed += 1;
            } else {
                failed += 1;
            }
        }
    }
}
