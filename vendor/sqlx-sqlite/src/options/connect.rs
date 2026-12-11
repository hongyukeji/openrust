use crate::{SqliteConnectOptions, SqliteConnection};
use log::LevelFilter;
use sqlx_core::config;
use sqlx_core::connection::ConnectOptions;
use sqlx_core::error::Error;
use sqlx_core::executor::Executor;
use sqlx_core::sql_str::AssertSqlSafe;
use std::fmt::Write;
use std::str::FromStr;
use std::time::{Duration, Instant};
use url::Url;

impl ConnectOptions for SqliteConnectOptions {
    type Connection = SqliteConnection;

    fn from_url(url: &Url) -> Result<Self, Error> {
        // SQLite URL parsing is handled specially;
        // we want to treat the following URLs as equivalent:
        //
        // * sqlite:foo.db
        // * sqlite://foo.db
        //
        // If we used `Url::path()`, the latter would return an empty string
        // because `foo.db` gets parsed as the hostname.
        Self::from_str(url.as_str())
    }

    fn to_url_lossy(&self) -> Url {
        self.build_url()
    }

    async fn connect(&self) -> Result<Self::Connection, Error>
    where
        Self::Connection: Sized,
    {
        let mut conn = SqliteConnection::establish(self).await?;

        self.apply_pragmas(&mut conn).await?;

        if !self.collations.is_empty() {
            let mut locked = conn.lock_handle().await?;

            for collation in &self.collations {
                collation.create(&mut locked.guard.handle)?;
            }
        }

        Ok(conn)
    }

    fn log_statements(mut self, level: LevelFilter) -> Self {
        self.log_settings.log_statements(level);
        self
    }

    fn log_slow_statements(mut self, level: LevelFilter, duration: Duration) -> Self {
        self.log_settings.log_slow_statements(level, duration);
        self
    }

    fn __unstable_apply_driver_config(
        self,
        config: &config::drivers::Config,
    ) -> crate::Result<Self> {
        self.apply_driver_config(&config.sqlite)
    }
}

impl SqliteConnectOptions {
    #[doc(hidden)]
    pub fn native_connection_settings(
        &self,
    ) -> Result<(String, i32, Duration, usize, Vec<String>), Error> {
        let params = crate::connection::establish::EstablishParams::from_options(self)?;
        let pragmas = self
            .pragmas
            .iter()
            .filter_map(|(key, value)| {
                value
                    .as_ref()
                    .map(|value| format!("PRAGMA {key} = {value}"))
            })
            .collect();
        Ok((
            params.filename.into_string().map_err(Error::config)?,
            params.open_flags,
            self.busy_timeout,
            self.statement_cache_capacity,
            pragmas,
        ))
    }

    async fn apply_pragmas(&self, conn: &mut SqliteConnection) -> Result<(), Error> {
        let mut batch = String::new();
        for (key, value) in &self.pragmas {
            let Some(value) = value else { continue };
            if key == "journal_mode"
                && (value.eq_ignore_ascii_case("wal") || value.eq_ignore_ascii_case("'wal'"))
                && !self.busy_timeout.is_zero()
            {
                if !batch.is_empty() {
                    conn.execute(AssertSqlSafe(std::mem::take(&mut batch)))
                        .await?;
                }
                // 并发打开文件时，切换到 WAL 可能在调用 SQLite 的忙碌处理器前返回。
                let sql = format!("PRAGMA journal_mode = {value}");
                let started = Instant::now();
                let mut result = conn.execute(AssertSqlSafe(sql.as_str())).await;
                while matches!(&result, Err(Error::Database(error)) if error.code().as_deref() == Some("5"))
                {
                    let remaining = self.busy_timeout.saturating_sub(started.elapsed());
                    if remaining.is_zero() {
                        break;
                    }
                    let retry = async {
                        sqlx_core::rt::sleep(Duration::from_millis(5)).await;
                        conn.execute(AssertSqlSafe(sql.as_str())).await
                    };
                    let Ok(retried) = sqlx_core::rt::timeout(remaining, retry).await else {
                        break;
                    };
                    result = retried;
                }
                result?;
            } else {
                write!(batch, "PRAGMA {key} = {value}; ").ok();
            }
        }
        if !batch.is_empty() {
            conn.execute(AssertSqlSafe(batch)).await?;
        }
        Ok(())
    }

    /// Collect all `PRAMGA` commands into a single string
    pub(crate) fn pragma_string(&self) -> String {
        let mut string = String::new();

        for (key, opt_value) in &self.pragmas {
            if let Some(value) = opt_value {
                write!(string, "PRAGMA {key} = {value}; ").ok();
            }
        }

        string
    }
}
