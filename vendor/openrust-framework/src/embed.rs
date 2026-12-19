//! 编译嵌入的包资源。

use std::{borrow::Cow, fmt, path::Path};

use cap_std::{ambient_authority, fs::Dir};

/// 通过 `embed!` 嵌入的静态文件及其源目录。
#[derive(Clone, Copy)]
pub struct Embedded {
    directory: &'static str,
    files: &'static [(&'static str, &'static [u8])],
}

impl Embedded {
    #[doc(hidden)]
    pub const fn __new(
        directory: &'static str,
        files: &'static [(&'static str, &'static [u8])],
    ) -> Self {
        Self { directory, files }
    }

    /// 按目录中的相对路径取得已嵌入的字节。
    pub fn get(&self, path: &str) -> Option<&'static [u8]> {
        let index = self
            .files
            .binary_search_by(|(name, _)| name.cmp(&path))
            .ok()?;
        Some(self.files[index].1)
    }

    /// 枚举已编译的相对路径和字节，供扩展发布与内置服务相同的资源。
    pub fn files(&self) -> impl Iterator<Item = (&'static str, &'static [u8])> {
        self.files.iter().copied()
    }

    pub(crate) fn directory(&self) -> &Path {
        Path::new(self.directory)
    }

    pub(crate) fn read(&self, path: &str, debug: bool) -> Option<Cow<'static, [u8]>> {
        if !plain_path(path) {
            return None;
        }
        let directory = Path::new(self.directory);
        if debug && directory.is_dir() {
            let root = Dir::open_ambient_dir(directory, ambient_authority()).ok()?;
            return root.read(path).ok().map(Cow::Owned);
        }
        self.get(path).map(Cow::Borrowed)
    }
}

impl fmt::Debug for Embedded {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Embedded")
            .field("directory", &self.directory)
            .field("files", &self.files.len())
            .finish()
    }
}

pub(crate) fn plain_path(path: &str) -> bool {
    path.split('/').all(|part| {
        !part.is_empty()
            && !part.starts_with('.')
            && !part.contains(['\\', ':'])
            && !part.bytes().any(|byte| byte.is_ascii_control())
    })
}
