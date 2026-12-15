use std::{fmt, ops::Deref};

use super::{Disk, StorageManager, manager};
use crate::Result;

/// 在当前应用首次解析磁盘之前，用独立的临时目录替代具名盘。
pub fn fake(name: &str) -> Result<FakeDisk> {
    manager().fake(name)
}

impl StorageManager {
    pub fn fake(&self, name: &str) -> Result<FakeDisk> {
        Ok(FakeDisk(Disk(self.0.fake(name)?, None)))
    }
}

#[derive(Clone)]
pub struct FakeDisk(Disk);

impl fmt::Debug for FakeDisk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FakeDisk").finish_non_exhaustive()
    }
}

impl Deref for FakeDisk {
    type Target = Disk;

    fn deref(&self) -> &Disk {
        &self.0
    }
}

impl FakeDisk {
    async fn check_exists(&self, path: &str) -> bool {
        self.exists(path)
            .await
            .unwrap_or_else(|error| panic!("检查存储文件 `{path}` 是否存在时失败：{error}"))
    }

    pub async fn assert_exists(&self, path: &str) {
        assert!(self.check_exists(path).await, "存储文件 `{path}` 不存在");
    }

    pub async fn assert_missing(&self, path: &str) {
        assert!(!self.check_exists(path).await, "存储文件 `{path}` 仍然存在");
    }

    pub async fn assert_contents(&self, path: &str, expected: impl AsRef<[u8]>) {
        let contents = self
            .get(path)
            .await
            .unwrap_or_else(|error| panic!("读取存储文件 `{path}` 失败：{error}"));
        assert_eq!(
            contents.as_ref(),
            expected.as_ref(),
            "存储文件 `{path}` 内容不符"
        );
    }
}
