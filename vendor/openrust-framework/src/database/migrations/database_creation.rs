use std::{fs, io, path::PathBuf, sync::Arc};

use sqlx::{
    Connection as _,
    mysql::MySqlDatabaseError,
    postgres::{PgConnection, PgDatabaseError},
    sqlite::SqliteError,
};

use crate::database::{
    Connection, DatabaseError, DatabaseResult, connection::Pool, connection_pools::PoolGeneration,
};

const SQLITE_CANTOPEN: u32 = 14;

#[derive(Clone, Copy)]
pub(super) enum MissingDatabase {
    Sqlite,
    Mysql,
    Postgres,
}

impl MissingDatabase {
    pub(super) fn from_error(error: &DatabaseError) -> Option<Self> {
        if let DatabaseError::Sqlite { source, .. } = error {
            return (source.sqlite_error_code() == Some(rusqlite::ErrorCode::CannotOpen))
                .then_some(Self::Sqlite);
        }
        if let DatabaseError::Postgres { source, .. } = error {
            return (source.code() == Some(&tokio_postgres::error::SqlState::INVALID_CATALOG_NAME))
                .then_some(Self::Postgres);
        }
        if let DatabaseError::Mysql { source, .. } = error {
            return matches!(source, mysql_async::Error::Server(error) if error.code == 1049)
                .then_some(Self::Mysql);
        }
        let DatabaseError::Driver { source, .. } = error else {
            return None;
        };
        let error = source.as_database_error()?;
        if error.try_downcast_ref::<SqliteError>().is_some()
            && error
                .code()
                .and_then(|code| code.parse::<u32>().ok())
                .is_some_and(|code| code & 0xff == SQLITE_CANTOPEN)
        {
            return Some(Self::Sqlite);
        }
        if error
            .try_downcast_ref::<MySqlDatabaseError>()
            .is_some_and(|error| error.number() == 1049)
        {
            return Some(Self::Mysql);
        }
        error
            .try_downcast_ref::<PgDatabaseError>()
            .filter(|error| error.code() == "3D000")
            .map(|_| Self::Postgres)
    }

    pub(super) fn prepare(
        self,
        connection: &Connection,
    ) -> DatabaseResult<Option<DatabaseCreation>> {
        let generation = connection.pools.generation()?;
        if generation.creation_database.as_deref() != Some(connection.get_database_name()) {
            return Ok(None);
        }
        let verb = match (self, &generation.writer.last().pool) {
            (Self::Sqlite, Pool::Sqlite(_) | Pool::NativeSqlite(_)) => {
                let path = PathBuf::from(connection.get_database_name());
                return Ok(match fs::symlink_metadata(&path) {
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        Some(DatabaseCreation::Sqlite(path))
                    }
                    _ => None,
                });
            }
            (Self::Mysql, Pool::Mysql(_) | Pool::NativeMysql(_)) => "create database if not exists",
            (Self::Postgres, Pool::Postgres(..) | Pool::NativePostgres(_))
                if connection.get_database_name() != "postgres" =>
            {
                "create database"
            }
            _ => return Ok(None),
        };
        let target = connection.grammar.quote(connection.get_database_name())?;
        Ok(Some(DatabaseCreation::Server {
            generation,
            sql: format!("{verb} {target}"),
        }))
    }
}

pub(super) enum DatabaseCreation {
    Sqlite(PathBuf),
    Server {
        generation: Arc<PoolGeneration>,
        sql: String,
    },
}

impl DatabaseCreation {
    pub(super) async fn create(self) -> DatabaseResult<()> {
        let (generation, sql) = match self {
            Self::Sqlite(path) => return create_sqlite_database(path).await,
            Self::Server { generation, sql } => (generation, sql),
        };
        if let Pool::NativePostgres(pool) = &generation.writer.last().pool {
            return pool.create_database(&sql).await;
        }
        if let Pool::Postgres(pool, _) = &generation.writer.last().pool {
            let options = pool.connect_options().as_ref().clone().database("postgres");
            return tokio::time::timeout(pool.options().get_acquire_timeout(), async {
                let mut session =
                    PgConnection::connect_with(&options)
                        .await
                        .map_err(DatabaseError::driver(
                            "connect to PostgreSQL maintenance database",
                        ))?;
                sqlx::raw_sql(sqlx::AssertSqlSafe(sql.as_str()))
                    .execute(&mut session)
                    .await
                    .map_err(DatabaseError::driver("create database"))?;
                Ok(())
            })
            .await
            .map_err(|_| DatabaseError::pool_timeout("create database"))?;
        }
        create_mysql_database(&generation, &sql).await
    }
}

async fn create_sqlite_database(path: PathBuf) -> DatabaseResult<()> {
    let result = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .await;
    match result {
        Ok(_) => Ok(()),
        Err(error)
            if error.kind() == io::ErrorKind::AlreadyExists
                && fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file()) =>
        {
            Ok(())
        }
        Err(error) => Err(DatabaseError::SchemaIo(error)),
    }
}

async fn create_mysql_database(generation: &PoolGeneration, sql: &str) -> DatabaseResult<()> {
    let writer = generation.writer.last();
    let Some(credentials) = writer.schema_credentials.as_ref() else {
        return Err(DatabaseError::UnsupportedSchema(
            "creating a missing MySQL database",
        ));
    };
    // Pool::acquire reports the last endpoint's error when every attempt fails.
    let (selected, timeout, native_driver) = match &writer.pool {
        Pool::Mysql(pools) => {
            let pool = pools.last().expect("configured MySQL write pools");
            (
                std::sync::Arc::new(crate::database::mysql_native::Endpoint::from_sqlx(
                    &pool.connect_options(),
                )),
                pool.options().get_acquire_timeout(),
                false,
            )
        }
        Pool::NativeMysql(pools) => {
            let pool = pools.last().expect("configured MySQL write pools");
            (pool.connect_options(), pool.timeout(), true)
        }
        _ => {
            return Err(DatabaseError::UnsupportedSchema(
                "creating a missing MySQL database",
            ));
        }
    };
    crate::database::mysql_native::create_database(
        &selected,
        credentials,
        timeout,
        sql,
        native_driver,
    )
    .await
}

#[cfg(test)]
#[path = "../../../tests/unit/database_creation.rs"]
mod tests;
