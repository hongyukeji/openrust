use std::{fs, io, io::Write as _};

use sqlx::postgres::PgConnectOptions;

use crate::database::test_postgres::{
    PostgresTestDatabase, PostgresTestIdentity, PostgresTestReopen,
};

use super::test_slot_lease::{TestSlotLease, regular_file_or_missing};

pub(super) struct PostgresTestSlot {
    pub(super) database: Box<PostgresTestDatabase>,
    lease: TestSlotLease,
}

impl PostgresTestSlot {
    pub(super) async fn acquire(namespace: &str, options: &PgConnectOptions) -> io::Result<Self> {
        for lease in TestSlotLease::candidates(namespace)? {
            let lease = lease?;
            let receipt = lease.path("postgres");
            if regular_file_or_missing(&receipt)? {
                let proof: PostgresTestIdentity = serde_json::from_slice(&fs::read(&receipt)?)?;
                if !proof.is_valid() {
                    return Err(io::Error::other("PostgreSQL 测试槽位所有权记录无效"));
                }
                match PostgresTestDatabase::reopen(options.clone(), proof).await? {
                    PostgresTestReopen::Ready(database) => return Ok(Self { database, lease }),
                    PostgresTestReopen::Busy => continue,
                    PostgresTestReopen::Missing => {}
                }
            }

            let mut database = Box::new(PostgresTestDatabase::create(options.clone()).await?);
            let mut pending =
                tempfile::NamedTempFile::new_in(receipt.parent().expect("测试槽位缺少目录"))?;
            serde_json::to_writer(&mut pending, &database.identity())?;
            pending.flush()?;
            pending.as_file().sync_all()?;
            database.lock_slot().await?;
            pending.persist(receipt)?;
            database.retain();
            return Ok(Self { database, lease });
        }
        Err(io::Error::other("PostgreSQL 测试库槽位编号已耗尽"))
    }

    pub(super) fn activate(&mut self) {
        self.lease.activate();
    }

    pub(super) async fn close(self) -> io::Result<()> {
        let Self {
            database,
            mut lease,
        } = self;
        database.close().await?;
        lease.release();
        Ok(())
    }
}
