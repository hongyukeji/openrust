use std::{
    fs::File,
    io::{self, Read as _, Write as _},
    path::Path,
};

use serde::{Serialize, de::DeserializeOwned};
use sqlx::{mysql::MySqlConnectOptions, postgres::PgConnectOptions};

use crate::database::{
    test_mysql::{MySqlTestDatabase, MySqlTestIdentity},
    test_owners::{ServerTestOwner, TestDatabaseReopen},
    test_postgres::{PostgresTestDatabase, PostgresTestIdentity},
};

use super::test_slot_lease::{TestSlotLease, regular_file_or_missing};

#[derive(Clone)]
pub(super) enum ServerTestSource {
    Mysql(Box<MySqlConnectOptions>),
    Postgres(Box<PgConnectOptions>),
}

pub(super) enum ServerTestDatabase {
    Mysql(Box<MySqlTestDatabase>),
    Postgres(Box<PostgresTestDatabase>),
}

impl ServerTestDatabase {
    pub(super) fn name(&self) -> &str {
        match self {
            Self::Mysql(database) => database.name(),
            Self::Postgres(database) => database.name(),
        }
    }

    pub(super) fn owner(&self) -> ServerTestOwner {
        match self {
            Self::Mysql(database) => ServerTestOwner::Mysql(database.owner.clone()),
            Self::Postgres(database) => ServerTestOwner::Postgres(database.owner.clone()),
        }
    }

    pub(super) async fn close(self) -> io::Result<()> {
        match self {
            Self::Mysql(database) => database.close().await,
            Self::Postgres(database) => database.close().await,
        }
    }
}

impl ServerTestSource {
    pub(super) async fn create(&self) -> io::Result<ServerTestDatabase> {
        Ok(match self {
            Self::Mysql(options) => ServerTestDatabase::Mysql(Box::new(
                MySqlTestDatabase::create_from_options(options.as_ref().clone()).await?,
            )),
            Self::Postgres(options) => ServerTestDatabase::Postgres(Box::new(
                PostgresTestDatabase::create(options.as_ref().clone()).await?,
            )),
        })
    }

    fn receipt(&self) -> &str {
        match self {
            Self::Mysql(_) => "mysql",
            Self::Postgres(_) => "postgres",
        }
    }

    async fn reopen(&self, receipt: &Path) -> io::Result<TestDatabaseReopen<ServerTestDatabase>> {
        let invalid = || io::Error::other("测试槽位所有权记录无效");
        Ok(match self {
            Self::Mysql(options) => {
                let proof: MySqlTestIdentity = read_receipt(receipt)?;
                if !proof.is_valid() {
                    return Err(invalid());
                }
                MySqlTestDatabase::reopen(options.as_ref().clone(), proof)
                    .await?
                    .map(|database| ServerTestDatabase::Mysql(Box::new(database)))
            }
            Self::Postgres(options) => {
                let proof: PostgresTestIdentity = read_receipt(receipt)?;
                if !proof.is_valid() {
                    return Err(invalid());
                }
                PostgresTestDatabase::reopen(options.as_ref().clone(), proof)
                    .await?
                    .map(|database| ServerTestDatabase::Postgres(Box::new(database)))
            }
        })
    }
}

pub(super) struct ServerTestSlot {
    pub(super) database: ServerTestDatabase,
    lease: TestSlotLease,
}

impl ServerTestSlot {
    pub(super) async fn acquire(namespace: &str, source: &ServerTestSource) -> io::Result<Self> {
        for lease in TestSlotLease::candidates(namespace)? {
            let lease = lease?;
            let receipt = lease.path(source.receipt());
            if regular_file_or_missing(&receipt)? {
                match source.reopen(&receipt).await? {
                    TestDatabaseReopen::Ready(database) => return Ok(Self { database, lease }),
                    TestDatabaseReopen::Busy => continue,
                    TestDatabaseReopen::Missing => {}
                }
            }

            let mut database = source.create().await?;
            match &mut database {
                ServerTestDatabase::Mysql(database) => {
                    write_receipt(&receipt, &database.slot_identity())?;
                    database.retain();
                }
                ServerTestDatabase::Postgres(database) => {
                    database.lock_slot().await?;
                    write_receipt(&receipt, &database.identity())?;
                    database.retain();
                }
            }
            return Ok(Self { database, lease });
        }
        Err(io::Error::other("服务器测试库槽位编号已耗尽"))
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

fn read_receipt<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    const MAX_BYTES: u64 = 1024;
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("测试槽位所有权记录过大"));
    }
    Ok(serde_json::from_slice(&bytes)?)
}

fn write_receipt(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let parent = path.parent().expect("测试槽位缺少目录");
    let mut pending = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut pending, value)?;
    pending.flush()?;
    pending.as_file().sync_all()?;
    pending.persist(path)?;
    #[cfg(unix)]
    File::open(parent)?.sync_all()?;
    Ok(())
}
