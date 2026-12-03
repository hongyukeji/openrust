use std::{
    io::{self, Read as _, Write as _},
    path::PathBuf,
    sync::Arc,
};

use cap_std::{
    ambient_authority,
    fs::{Dir, OpenOptions},
};

use super::{
    CacheError, CacheResult, backend,
    engine::{Change, Engine, Record, key_digest, now},
    store::StoreCore,
};

/// Stores cache entries in a shared directory using locked atomic updates.
pub struct FileStore(StoreCore);

super::store::impl_store!(FileStore);

impl FileStore {
    pub fn new(path: PathBuf, lock_path: PathBuf) -> Self {
        let data = Arc::new(FileBackend::new(path.join("entries")));
        let locks = Arc::new(FileBackend::new(lock_path.join("locks")));
        Self(StoreCore::new(
            Engine::File(data),
            Engine::File(locks),
            String::new(),
            false,
            true,
        ))
    }
}

pub(super) struct FileBackend {
    path: PathBuf,
    durable: bool,
}

impl FileBackend {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            durable: false,
        }
    }

    fn lock_root(&self) -> io::Result<(Dir, std::fs::File)> {
        std::fs::create_dir_all(&self.path).map_err(io_context("create cache directory"))?;
        let root = Dir::open_ambient_dir(&self.path, ambient_authority())
            .map_err(io_context("open cache directory"))?;
        let gate = open_gate(&root).map_err(io_context("open cache gate"))?;
        if !gate.metadata()?.is_file() {
            return Err(io::Error::other("invalid cache gate"));
        }
        gate.lock().map_err(io_context("lock cache gate"))?;
        Ok((root, gate))
    }

    pub(super) fn change<T>(
        &self,
        key: &str,
        edit: impl FnOnce(Option<Record>) -> CacheResult<(Change, T)>,
    ) -> CacheResult<T> {
        let (root, _gate) = self.lock_root()?;
        let name = format!("{}.record", key_digest(key));
        let entry = match root.open_with(&name, private_options().read(true)) {
            Ok(mut file) => {
                if !file.metadata()?.is_file() {
                    return Err(backend(io::Error::other("invalid cache entry")));
                }
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes)?;
                let record: Record = serde_json::from_slice(&bytes).map_err(backend)?;
                if record.expires <= now()? {
                    root.remove_file(&name)?;
                    None
                } else {
                    Some(record)
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(backend(error)),
        };
        let present = entry.is_some();
        let (change, result) = edit(entry)?;
        match change {
            Change::Keep => {}
            Change::Remove if present => root.remove_file(&name)?,
            Change::Remove => {}
            Change::Write(record) => {
                let temporary = format!(".write-{:032x}", fastrand::u128(..));
                let mut options = private_options();
                options.write(true).create_new(true);
                let mut file = root
                    .open_with(&temporary, &options)
                    .map_err(io_context("create cache entry"))?;
                let written = (|| {
                    serde_json::to_writer(&mut file, &record).map_err(backend)?;
                    file.flush()?;
                    if self.durable {
                        file.into_std().sync_all()?;
                        return publish_durable(&self.path, &root, &temporary, &name)
                            .map_err(backend);
                    }
                    drop(file);
                    root.rename(&temporary, &root, name)
                        .map_err(io_context("publish cache entry"))
                        .map_err(backend)
                })();
                if written.is_err() {
                    let _ = root.remove_file(&temporary);
                }
                written?;
            }
        }
        Ok(result)
    }

    pub(super) fn flush(&self) -> CacheResult<()> {
        let (root, _gate) = self.lock_root()?;
        Self::flush_records(&root)
    }

    pub(super) fn flush_distinct(&self, other: &Self) -> CacheResult<()> {
        let (root, _gate) = self.lock_root()?;
        match std::fs::canonicalize(&other.path) {
            Ok(path) if path == std::fs::canonicalize(&self.path)? => {
                return Err(CacheError::LockStoreNotSeparate);
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(backend(error)),
        }
        Self::flush_records(&root)
    }

    fn flush_records(root: &Dir) -> CacheResult<()> {
        for entry in root.entries()? {
            let entry = entry?;
            let name = entry.file_name();
            if name
                .to_str()
                .and_then(|name| name.strip_suffix(".record"))
                .is_some_and(|name| {
                    name.len() == 64 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
                })
                && entry.file_type()?.is_file()
            {
                root.remove_file(name)?;
            }
        }
        Ok(())
    }
}

/// 复用文件缓存的跨进程原子更新，保存在普通缓存清理范围之外。
pub(crate) async fn change_durable<T: Send + 'static>(
    directory: PathBuf,
    key: String,
    update: impl FnOnce(Option<super::Value>) -> CacheResult<(Option<super::Value>, T)> + Send + 'static,
) -> CacheResult<T> {
    let digest = key_digest(&key);
    let backend = FileBackend {
        path: directory.join(&digest[..2]),
        durable: true,
    };
    tokio::task::spawn_blocking(move || {
        backend.change(&key, |record| {
            let (value, result) = update(record.map(|record| record.value))?;
            let change = value.map_or(Change::Keep, |value| {
                Change::Write(Record {
                    value,
                    expires: super::engine::FOREVER,
                })
            });
            Ok((change, result))
        })
    })
    .await
    .map_err(super::backend)?
}

#[cfg(unix)]
fn publish_durable(
    path: &std::path::Path,
    root: &Dir,
    source: &str,
    destination: &str,
) -> io::Result<()> {
    root.rename(source, root, destination)?;
    // 新目录的入口也须持久化，重启后才可继续信任此前的投递决定。
    for ancestor in path.ancestors().filter(|path| !path.as_os_str().is_empty()) {
        std::fs::File::open(ancestor)?.sync_all()?;
    }
    Ok(())
}

#[cfg(windows)]
fn publish_durable(
    path: &std::path::Path,
    _root: &Dir,
    source: &str,
    destination: &str,
) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };
    let path = path.canonicalize()?;
    let wide = |name| {
        path.join(name)
            .as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    let source = wide(source);
    let destination = wide(destination);
    // 路径在同一目录内，以 NUL 终止，在调用期间有效。
    if unsafe {
        MoveFileExW(
            source.as_ptr(),
            destination.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(any(unix, windows)))]
fn publish_durable(
    _path: &std::path::Path,
    _root: &Dir,
    _source: &str,
    _destination: &str,
) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(unix)]
fn open_gate(root: &Dir) -> io::Result<std::fs::File> {
    use rustix::fs::{Mode, OFlags, openat};
    let flags = OFlags::RDWR | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = match openat(root, ".gate", flags, Mode::empty()) {
        Ok(file) => file,
        Err(rustix::io::Errno::NOENT) => {
            // Exclusive creation keeps competing openers on the same lock inode.
            match openat(
                root,
                ".gate",
                flags | OFlags::CREATE | OFlags::EXCL,
                Mode::RUSR | Mode::WUSR,
            ) {
                Ok(file) => file,
                Err(rustix::io::Errno::EXIST) => openat(root, ".gate", flags, Mode::empty())?,
                Err(error) => return Err(error.into()),
            }
        }
        Err(error) => return Err(error.into()),
    };
    Ok(file.into())
}

#[cfg(not(unix))]
fn open_gate(root: &Dir) -> io::Result<std::fs::File> {
    root.open_with(
        ".gate",
        OpenOptions::new().read(true).write(true).create(true),
    )
    .map(cap_std::fs::File::into_std)
}

fn private_options() -> OpenOptions {
    #[allow(unused_mut)]
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt as _;
        options.mode(0o600).custom_flags(
            (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
        );
    }
    options
}

fn io_context(operation: &'static str) -> impl FnOnce(io::Error) -> io::Error {
    move |source| io::Error::new(source.kind(), CacheIoError { operation, source })
}

// 为缓存 I/O 补充操作说明，同时保留原始错误对象与种类。
#[derive(Debug)]
struct CacheIoError {
    operation: &'static str,
    source: io::Error,
}

impl std::fmt::Display for CacheIoError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.operation, self.source)
    }
}

impl std::error::Error for CacheIoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}
