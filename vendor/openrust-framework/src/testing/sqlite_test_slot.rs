use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

use super::test_slot_lease::{TestSlotLease, regular_file_or_missing};

pub(super) struct SqliteSlot {
    lease: TestSlotLease,
    path: PathBuf,
}

impl SqliteSlot {
    pub(super) fn acquire(namespace: &str) -> io::Result<Self> {
        let lease = TestSlotLease::candidates(namespace)?
            .next()
            .ok_or_else(|| io::Error::other("SQLite 测试库槽位编号已耗尽"))??;
        let path = lease.path("sqlite");
        if !regular_file_or_missing(&path)? {
            File::create_new(&path)?;
        }
        Ok(Self { lease, path })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn activate(&mut self) {
        self.lease.activate();
    }

    pub(super) fn release(&mut self) {
        self.lease.release();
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
}
