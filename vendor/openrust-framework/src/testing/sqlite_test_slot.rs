use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io,
    path::{Path, PathBuf},
};

use aws_lc_rs::digest::{Context, SHA256};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Map, Value as Json};

use crate::database::{
    Connection, DatabaseError, DatabaseResult, Value,
    query::Record,
    seeder::{__CompiledSeeder, SeedGraph},
};

const STATE: &str = "__test_database_refresh";

pub(super) struct SqliteSlot {
    lease: Option<File>,
    path: PathBuf,
    blocked: PathBuf,
    checked_out: bool,
}

impl SqliteSlot {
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

    pub(super) fn acquire(namespace: &str) -> io::Result<Self> {
        let parent = std::env::temp_dir()
            .canonicalize()?
            .join("application-test-databases");
        private_directory(&parent)?;
        let directory = parent.join(namespace);
        private_directory(&directory)?;
        for index in 1_u64.. {
            let base = directory.join(index.to_string());
            let lock = base.with_extension("lock");
            regular_file_or_missing(&lock)?;
            let lease = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(lock)?;
            match lease.try_lock() {
                Ok(()) => {}
                Err(TryLockError::WouldBlock) => continue,
                Err(TryLockError::Error(error)) => return Err(error),
            }
            let blocked = base.with_extension("blocked");
            if regular_file_or_missing(&blocked)? {
                continue;
            }
            let path = base.with_extension("sqlite");
            if !regular_file_or_missing(&path)? {
                File::create_new(&path)?;
            }
            return Ok(Self {
                lease: Some(lease),
                path,
                blocked,
                checked_out: false,
            });
        }
        unreachable!("SQLite 测试库槽位编号已耗尽");
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn activate(&mut self) {
        self.checked_out = true;
    }

    pub(super) fn release(&mut self) {
        self.checked_out = false;
    }

    pub(super) fn discard(&self) -> io::Result<()> {
        for suffix in ["-wal", "-shm", "-journal", ""] {
            let mut name = self.path.as_os_str().to_owned();
            name.push(suffix);
            let path = PathBuf::from(name);
            if regular_file_or_missing(&path)? {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }

    pub(super) async fn previous_baseline(
        connection: &Connection,
        fingerprint: &str,
    ) -> DatabaseResult<Option<SeedGraph>> {
        if !connection.get_schema_builder().has_table(STATE).await? {
            return Ok(None);
        }
        let rows = connection.table(STATE).get().await?;
        let [row] = rows.as_slice() else {
            return Ok(None);
        };
        let (Some(Value::Text(stamp)), Some(Value::Text(seeds))) =
            (row.get("fingerprint"), row.get("seeded"))
        else {
            return Ok(None);
        };
        if stamp != fingerprint {
            return Ok(None);
        }
        let Ok(seeds) = serde_json::from_str::<Vec<String>>(seeds) else {
            return Ok(None);
        };
        let mut baseline = SeedGraph::new();
        for seed in seeds {
            let mut matches = inventory::iter::<__CompiledSeeder>
                .into_iter()
                .map(|seeder| (seeder.path)())
                .filter(|path| *path == seed);
            let Some(path) = matches.next() else {
                return Ok(None);
            };
            if matches.next().is_some() || !baseline.insert(path) {
                return Ok(None);
            }
        }
        Ok(Some(baseline))
    }

    pub(super) async fn record(
        connection: &Connection,
        fingerprint: String,
        baseline: &SeedGraph,
    ) -> DatabaseResult<()> {
        connection
            .get_schema_builder()
            .create(STATE, |table| {
                table.text("fingerprint");
                table.text("seeded");
                Ok(())
            })
            .await?;
        let seeds = serde_json::to_string(baseline)
            .map_err(|_| DatabaseError::InvalidConfiguration("test database seed history"))?;
        connection
            .table(STATE)
            .insert(&[Record::from([
                ("fingerprint".into(), fingerprint.into()),
                ("seeded".into(), seeds.into()),
            ])])
            .await?;
        Ok(())
    }

    pub(super) async fn claim(connection: &Connection) -> DatabaseResult<()> {
        if connection.table(STATE).delete().await? != 1 {
            return Err(DatabaseError::UnsupportedOperation(
                "测试槽位准备记录已失效",
            ));
        }
        Ok(())
    }
}

impl Drop for SqliteSlot {
    fn drop(&mut self) {
        if self.checked_out
            && File::create_new(&self.blocked)
                .is_err_and(|error| error.kind() != io::ErrorKind::AlreadyExists)
        {
            // 未核实连接池关闭，且不能记录禁用状态，保留进程内文件锁。
            std::mem::forget(self.lease.take());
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

fn regular_file_or_missing(path: &Path) -> io::Result<bool> {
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
