use std::{
    io,
    path::{Path, PathBuf},
    pin::Pin,
};

use bytes::Bytes;
use futures_util::Stream;

/// 调度任务的显示名称、命令、参数和频率。
#[derive(Clone, Debug, serde::Serialize)]
#[non_exhaustive]
pub struct TaskInfo {
    pub name: String,
    pub command: Option<String>,
    pub arguments: Vec<String>,
    pub expression: String,
}

/// 在完成钩子运行前记录的任务结果。
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct TaskResult {
    pub task: TaskInfo,
    pub exit_code: Option<i32>,
    pub error: Option<crate::Error>,
    pub duration: crate::time::ExactDuration,
    pub output: Option<TaskOutput>,
}

impl TaskResult {
    pub fn succeeded(&self) -> bool {
        self.exit_code == Some(0) && self.error.is_none()
    }
}

/// 由调度输出配置指定的文件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskOutput(pub(super) PathBuf);

impl TaskOutput {
    pub fn path(&self) -> &Path {
        &self.0
    }

    pub async fn text(&self) -> crate::Result<String> {
        Ok(String::from_utf8_lossy(&self.bytes().await?).into_owned())
    }

    pub async fn bytes(&self) -> crate::Result<Vec<u8>> {
        Ok(tokio::fs::read(&self.0).await?)
    }

    pub async fn stream(
        &self,
    ) -> crate::Result<Pin<Box<dyn Stream<Item = io::Result<Bytes>> + Send>>> {
        use tokio::io::AsyncReadExt as _;

        let file = tokio::fs::File::open(&self.0).await?;
        Ok(Box::pin(futures_util::stream::try_unfold(
            file,
            |mut file| async move {
                let mut buffer = bytes::BytesMut::with_capacity(64 * 1024);
                let count = file.read_buf(&mut buffer).await?;
                Ok((count != 0).then(|| (buffer.freeze(), file)))
            },
        )))
    }
}

impl AsRef<Path> for TaskOutput {
    fn as_ref(&self) -> &Path {
        self.path()
    }
}
