//! 站长在本机备份和迁入文章。来源文件不能决定写入账号或发布状态。
use crate::services::archive;
use clap::{Arg, Command};
use openrust::{
    console::{ArtisanCommand, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output},
    foundation::Application,
    support::facades::Artisan,
};
use tokio::{
    fs::{File, OpenOptions},
    io::{AsyncReadExt, AsyncWriteExt},
};

const LIMIT: u64 = 2 * 1024 * 1024;
struct Articles(CommandDefinition, bool);

pub(crate) fn commands() -> Result<(), ConsoleError> {
    let author = Arg::new("author")
        .long("author")
        .required(true)
        .help("目标站已有的文章作者编号");
    let path = Arg::new("path").required(true).help("本机 JSON 文件路径");
    Artisan::add(Box::new(Articles(
        CommandDefinition::new(
            Command::new("blog:backup")
                .about("备份一篇文章的当前草稿及关联编号到新文件")
                .arg(Arg::new("article").required(true))
                .arg(path.clone())
                .arg(author.clone()),
        ),
        true,
    )))?;
    Artisan::add(Box::new(Articles(
        CommandDefinition::new(
            Command::new("blog:import")
                .about("校验文章备份并迁入为新草稿")
                .arg(path)
                .arg(author)
                .arg(
                    Arg::new("from-author")
                        .long("from-author")
                        .help("来源站作者编号，默认与目标作者相同"),
                ),
        ),
        false,
    )))
}

fn number(value: Option<serde_json::Value>) -> Result<i64, ConsoleError> {
    value
        .and_then(|v| v.as_str()?.parse().ok())
        .filter(|v| *v > 0)
        .ok_or_else(|| ConsoleError::new("请提供有效的正整数编号"))
}

impl ArtisanCommand for Articles {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        _: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let author = number(input.option("author"))?;
            let path = input
                .argument("path")
                .and_then(|v| v.as_str().map(str::to_owned))
                .ok_or_else(|| ConsoleError::new("请指定文件路径"))?;
            let message = if self.1 {
                let article = number(input.argument("article"))?;
                let data = archive::backup(author, article).await.map_err(|_| {
                    ConsoleError::new("无法备份，请检查文章归属、导出权限及关联可见性")
                })?;
                let bytes = data.to_string();
                if bytes.len() as u64 > LIMIT {
                    return Err(ConsoleError::new("文章备份超过 2 MiB"));
                }
                let mut options = OpenOptions::new();
                options.create_new(true).write(true);
                #[cfg(unix)]
                options.mode(0o600);
                let mut file = options.open(&path).await.map_err(|_| {
                    ConsoleError::new("无法创建备份，请使用不存在的新文件并检查目录权限")
                })?;
                if file.write_all(bytes.as_bytes()).await.is_err() || file.sync_all().await.is_err()
                {
                    return Err(ConsoleError::new(
                        "备份未写完，请检查磁盘并清理不完整的文件",
                    ));
                }
                format!("已备份文章 {article}")
            } else {
                let source = match input.option("from-author") {
                    None | Some(serde_json::Value::Null) => author,
                    value => number(value)?,
                };
                let mut bytes = vec![];
                let file = File::open(path)
                    .await
                    .map_err(|_| ConsoleError::new("无法读取备份文件"))?;
                file.take(LIMIT + 1)
                    .read_to_end(&mut bytes)
                    .await
                    .map_err(|_| ConsoleError::new("读取备份失败"))?;
                if bytes.len() as u64 > LIMIT {
                    return Err(ConsoleError::new("文章备份超过 2 MiB"));
                }
                let data = serde_json::from_slice(&bytes)
                    .map_err(|_| ConsoleError::new("文章备份 JSON 无效"))?;
                let id = archive::import(author, source, data).await.map_err(|_| {
                    ConsoleError::new(
                        "迁入失败，请检查作者映射、导入权限、关联编号和旧短名是否冲突",
                    )
                })?;
                format!("已迁入草稿 {id}，请核对后送审")
            };
            output
                .write_raw(&format!("{message}\n"))
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            Ok(0)
        })
    }
}
