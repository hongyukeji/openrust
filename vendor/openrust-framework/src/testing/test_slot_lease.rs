use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io,
    path::{Path, PathBuf},
};

use aws_lc_rs::digest::{Context, SHA256};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Map, Value as Json};

use crate::database::seeder::__CompiledSeeder;

pub(super) struct TestSlotLease {
    file: Option<File>,
    base: PathBuf,
    checked_out: bool,
}

impl TestSlotLease {
    pub(super) fn namespace(
        root: &Path,
        connection: &str,
        source: &Map<String, Json>,
        seeder: Option<&'static __CompiledSeeder>,
    ) -> io::Result<String> {
        let settings =
            serde_json::to_vec(&(connection, source, seeder.map(|seeder| (seeder.path)())))?;
        let mut hash = Context::new(&SHA256);
        let root = root.as_os_str().as_encoded_bytes();
        hash.update(&root.len().to_le_bytes());
        hash.update(root);
        hash.update(&settings);
        Ok(URL_SAFE_NO_PAD.encode(hash.finish().as_ref()))
    }

    pub(super) fn candidates(
        namespace: &str,
    ) -> io::Result<impl Iterator<Item = io::Result<Self>>> {
        let parent = std::env::temp_dir()
            .canonicalize()?
            .join("application-test-databases");
        private_directory(&parent)?;
        let directory = parent.join(namespace);
        private_directory(&directory)?;
        Ok((1_u64..).filter_map(move |index| {
            Self::try_acquire(directory.join(index.to_string())).transpose()
        }))
    }

    fn try_acquire(base: PathBuf) -> io::Result<Option<Self>> {
        let lock = base.with_extension("lock");
        regular_file_or_missing(&lock)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(error),
        }
        if regular_file_or_missing(&base.with_extension("blocked"))? {
            return Ok(None);
        }
        Ok(Some(Self {
            file: Some(file),
            base,
            checked_out: false,
        }))
    }

    pub(super) fn path(&self, extension: &str) -> PathBuf {
        self.base.with_extension(extension)
    }

    pub(super) fn activate(&mut self) {
        self.checked_out = true;
    }

    pub(super) fn release(&mut self) {
        self.checked_out = false;
    }
}

impl Drop for TestSlotLease {
    fn drop(&mut self) {
        if self.checked_out
            && File::create_new(self.path("blocked"))
                .is_err_and(|error| error.kind() != io::ErrorKind::AlreadyExists)
        {
            // 未核实连接池关闭，且不能记录禁用状态，保留进程内文件锁。
            std::mem::forget(self.file.take());
        }
    }
}

fn private_directory(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    match builder.create(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    let metadata = path.symlink_metadata()?;
    if !metadata.is_dir() {
        return Err(io::Error::other("测试槽位目录不是普通目录"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(io::Error::other("测试槽位目录必须是私有目录"));
        }
    }
    Ok(())
}

pub(super) fn regular_file_or_missing(path: &Path) -> io::Result<bool> {
    match path.symlink_metadata() {
        Ok(metadata) if metadata.is_file() => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt as _;
                if metadata.nlink() != 1 {
                    return Err(io::Error::other("测试槽位文件不能使用硬链接"));
                }
            }
            Ok(true)
        }
        Ok(_) => Err(io::Error::other("测试槽位只允许普通文件")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}
