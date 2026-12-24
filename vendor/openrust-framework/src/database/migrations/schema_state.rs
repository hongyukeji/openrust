use std::{
    fs::{self, File},
    io::{self, Write as _},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, LazyLock},
};

use crate::{config::database::SslMode, database::mysql_native::Endpoint};
use tokio::process::Command;

use crate::database::{Connection, DatabaseError, DatabaseResult, connection::Pool};

use super::schema_dump::SchemaInput;

mod postgres;
mod sqlite;

pub(in crate::database) use postgres::PostgresSchemaTarget;

const UNSUPPORTED: DatabaseError = DatabaseError::UnsupportedSchema(
    "schema snapshots require a SQLite, MySQL, MariaDB, or PostgreSQL write connection",
);

pub(super) fn ensure_supported(connection: &Connection) -> DatabaseResult<()> {
    if connection.query_role == Some(crate::database::events::QueryRole::Read)
        || (!connection.is_sqlite()
            && connection
                .pools
                .generation()?
                .writer
                .0
                .iter()
                .any(|endpoint| endpoint.schema_credentials.is_none()))
    {
        return Err(UNSUPPORTED);
    }
    Ok(())
}

pub(in crate::database) struct SchemaCredentials {
    pub password: String,
    pub ssl_ca: Option<PathBuf>,
    pub ssl_identity: Option<(PathBuf, PathBuf)>,
}

pub(in crate::database) async fn client_command(
    connection: &Connection,
) -> DatabaseResult<Command> {
    let generation = connection.pools.generation()?;
    let endpoint = generation.writer.schema_endpoint().await?;
    if let Pool::NativeSqlite(pool) = &endpoint.pool {
        use rusqlite::OpenFlags;
        let options = pool.client_options();
        if options.flags.contains(OpenFlags::SQLITE_OPEN_MEMORY) {
            return Err(DatabaseError::UnsupportedOperation(
                "SQLite 内存数据库无法通过外部客户端访问",
            ));
        }
        if !Path::new(connection.get_database_name()).is_file() {
            return Err(DatabaseError::UnsupportedOperation(
                "SQLite 数据库文件不存在",
            ));
        }
        let mut command = Command::new("sqlite3");
        if options.flags.contains(OpenFlags::SQLITE_OPEN_READ_ONLY) {
            command.arg("-readonly");
        }
        command.arg(&options.filename);
        return Ok(command);
    }
    if let Pool::SqlServer(pool) = &endpoint.pool {
        return pool.client_command();
    }
    let credentials =
        endpoint
            .schema_credentials
            .as_ref()
            .ok_or(DatabaseError::UnsupportedOperation(
                "此数据库驱动未提供客户端启动配置",
            ))?;
    if let Some(target) = &endpoint.postgres_schema_target {
        return Ok(postgres::command("psql", target, credentials));
    }
    let state = SchemaState::resolve(&endpoint.pool, credentials, connection.is_mariadb()).await?;
    let program = if state.mariadb { "mariadb" } else { "mysql" };
    state.check_client(program).await?;
    let mut command = state.command(program);
    command.arg("--database").arg(state.database()?);
    Ok(command)
}

/// The selected MySQL or MariaDB write endpoint for the native schema tools.
pub(super) struct SchemaState<'a> {
    options: Arc<Endpoint>,
    credentials: &'a SchemaCredentials,
    mariadb: bool,
}

pub(super) async fn dump(
    connection: &Connection,
    path: &Path,
    migration_table: Option<&str>,
) -> DatabaseResult<()> {
    ensure_supported(connection)?;
    let generation = connection.pools.generation()?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(DatabaseError::SchemaIo)?;
    let mut staging = tempfile::NamedTempFile::new_in(parent).map_err(DatabaseError::SchemaIo)?;
    if connection.is_sqlite() {
        sqlite::dump(connection, path, migration_table, staging.as_file_mut()).await?;
    } else {
        let endpoint = generation.writer.schema_endpoint().await?;
        let credentials = endpoint.schema_credentials.as_ref().ok_or(UNSUPPORTED)?;
        if let Some(target) = &endpoint.postgres_schema_target {
            postgres::dump(
                connection,
                target,
                credentials,
                migration_table,
                staging.as_file_mut(),
            )
            .await?;
        } else {
            let state =
                SchemaState::resolve(&endpoint.pool, credentials, connection.is_mariadb()).await?;
            dump_mysql(connection, &state, migration_table, staging.as_file_mut()).await?;
        }
    }
    staging
        .as_file()
        .sync_all()
        .map_err(DatabaseError::SchemaIo)?;
    staging
        .persist(path)
        .map_err(|failure| DatabaseError::SchemaIo(failure.error))?;
    Ok(())
}

async fn dump_mysql(
    connection: &Connection,
    state: &SchemaState<'_>,
    migration_table: Option<&str>,
    output: &mut File,
) -> DatabaseResult<()> {
    let raw = tempfile::tempfile().map_err(DatabaseError::SchemaIo)?;
    let program = if state.mariadb {
        "mariadb-dump"
    } else {
        "mysqldump"
    };
    state.check_client(program).await?;
    let mut command = state.dump_command(program);
    command.args(["--routines", "--no-data", "--", state.database()?]);
    let mut raw = run_dump(command, program, raw).await?;

    remove_auto_increment(&mut raw, output)?;
    if let Some(table) = migration_table {
        let table = format!("{}{table}", connection.get_table_prefix());
        let mut command = state.dump_command(program);
        command.args([
            "--no-create-info",
            "--skip-triggers",
            "--skip-extended-insert",
            "--compact",
            "--complete-insert",
            "--",
            state.database()?,
            &table,
        ]);
        let mut ledger = run_dump(
            command,
            program,
            tempfile::tempfile().map_err(DatabaseError::SchemaIo)?,
        )
        .await?;
        io::copy(&mut ledger, output).map_err(DatabaseError::SchemaIo)?;
    }
    Ok(())
}

pub(super) async fn load(
    connection: &Connection,
    source: &SchemaInput<'_>,
    empty_ledger: Option<&str>,
) -> DatabaseResult<()> {
    if connection.is_sqlite() {
        return sqlite::load(connection, source, empty_ledger).await;
    }
    let generation = connection.pools.generation()?;
    let endpoint = generation.writer.schema_endpoint().await?;
    let credentials = endpoint.schema_credentials.as_ref().ok_or(UNSUPPORTED)?;
    if let Some(target) = &endpoint.postgres_schema_target {
        return postgres::load(target, credentials, source).await;
    }
    let state = SchemaState::resolve(&endpoint.pool, credentials, connection.is_mariadb()).await?;
    let program = if state.mariadb { "mariadb" } else { "mysql" };
    state.check_client(program).await?;
    let file = source.open()?;
    let mut command = state.command(program);
    command
        .args(["--binary-mode", "--local-infile=0"])
        .arg(format!("--database={}", state.database()?))
        .stdin(file);
    run(command, program).await
}

impl<'a> SchemaState<'a> {
    async fn resolve(
        pool: &Pool,
        credentials: &'a SchemaCredentials,
        mariadb: bool,
    ) -> DatabaseResult<Self> {
        let Pool::NativeMysql(pools) = pool else {
            return Err(UNSUPPORTED);
        };
        let (last, others) = pools.split_last().expect("configured MySQL pools");
        for pool in others {
            if pool.acquire().await.is_ok() {
                return Ok(Self {
                    options: pool.connect_options(),
                    credentials,
                    mariadb,
                });
            }
        }
        last.acquire().await?;
        Ok(Self {
            options: last.connect_options(),
            credentials,
            mariadb,
        })
    }

    fn database(&self) -> DatabaseResult<&str> {
        self.options
            .database
            .as_deref()
            .ok_or(DatabaseError::InvalidSchema("snapshot database"))
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command.arg("--no-defaults");
        if !self.mariadb {
            command.arg("--no-login-paths");
        }
        if let Some(socket) = self.options.socket.as_ref() {
            command.args(["--protocol=SOCKET", "--socket"]).arg(socket);
        } else {
            command.args([
                "--protocol=TCP",
                "--host",
                self.options.host.as_str(),
                "--port",
                &self.options.port.to_string(),
            ]);
        }
        let ssl = self.options.ssl_mode;
        if self.mariadb {
            // Without explicit verification, the native client can fall back to plaintext.
            command.args(["--ssl", "--ssl-verify-server-cert"]);
        } else {
            let mode = match ssl {
                SslMode::Disable => "DISABLED",
                SslMode::Allow | SslMode::Prefer => "PREFERRED",
                SslMode::Require => "REQUIRED",
                SslMode::VerifyCa => "VERIFY_CA",
                SslMode::VerifyFull => "VERIFY_IDENTITY",
            };
            command.args(["--ssl-mode", mode]);
        }
        command
            .args(["--user", self.options.username.as_str()])
            .env("MYSQL_PWD", &self.credentials.password)
            .kill_on_drop(true);
        if let Some(ca) = &self.credentials.ssl_ca {
            command.arg("--ssl-ca").arg(ca);
        }
        if let Some((cert, key)) = &self.credentials.ssl_identity {
            command
                .arg("--ssl-cert")
                .arg(cert)
                .arg("--ssl-key")
                .arg(key);
        }
        command
    }

    async fn check_client(&self, program: &'static str) -> DatabaseResult<()> {
        if !self.mariadb {
            return Ok(());
        }
        match self.options.ssl_mode {
            SslMode::Require => {}
            SslMode::VerifyFull if self.credentials.ssl_ca.is_some() => {}
            _ => {
                return Err(DatabaseError::UnsupportedSchema(
                    "MariaDB schema snapshots require TLS mode required or verify_identity with a CA",
                ));
            }
        }
        let version = Command::new(program)
            .args(["--no-defaults", "--version"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .env_remove("MYSQL_PWD")
            .kill_on_drop(true)
            .output()
            .await
            .map_err(|error| client_error(program, error))?;
        let version_banner = String::from_utf8_lossy(&version.stdout);
        let supported = version_banner.split_ascii_whitespace().any(|field| {
            let Some((version, _)) = field.split_once("-MariaDB") else {
                return false;
            };
            let mut parts = version.split('.');
            let major = parts.next().and_then(|part| part.parse::<u32>().ok());
            let minor = parts.next().and_then(|part| part.parse::<u32>().ok());
            major.zip(minor).is_some_and(|version| version >= (11, 4))
        });
        if !version.status.success() || !supported {
            return Err(DatabaseError::UnsupportedSchema(
                "MariaDB schema snapshots require MariaDB 11.4 or newer client tools",
            ));
        }
        Ok(())
    }

    fn dump_command(&self, program: &'static str) -> Command {
        let mut command = self.command(program);
        command.args([
            "--no-tablespaces",
            "--skip-add-locks",
            "--skip-comments",
            "--skip-set-charset",
            "--tz-utc",
        ]);
        if !self.mariadb {
            command.args(["--column-statistics=0", "--set-gtid-purged=OFF"]);
        }
        command
    }
}

async fn run_dump(
    mut command: Command,
    program: &'static str,
    mut output: File,
) -> DatabaseResult<File> {
    use std::io::Seek as _;
    command
        .stdin(Stdio::null())
        .stdout(output.try_clone().map_err(DatabaseError::SchemaIo)?);
    run(command, program).await?;
    output.rewind().map_err(DatabaseError::SchemaIo)?;
    Ok(output)
}

async fn run(mut command: Command, program: &'static str) -> DatabaseResult<()> {
    let status = command
        .stderr(Stdio::null())
        .status()
        .await
        .map_err(|error| client_error(program, error))?;
    if !status.success() {
        return Err(DatabaseError::SchemaProcess { program, status });
    }
    Ok(())
}

fn client_error(program: &str, error: io::Error) -> DatabaseError {
    if error.kind() != io::ErrorKind::NotFound {
        return DatabaseError::SchemaIo(error);
    }
    DatabaseError::UnsupportedSchema(match program {
        "mysql" => "mysql client is required for schema restore",
        "psql" => "psql client is required for PostgreSQL schema restore",
        "pg_restore" => "pg_restore client is required for PostgreSQL archive restore",
        "pg_dump" => "pg_dump client is required for PostgreSQL schema export",
        "mariadb" => "mariadb client is required for MariaDB schema restore",
        "mariadb-dump" => "mariadb-dump client is required for MariaDB schema export",
        _ => "mysqldump client is required for schema export",
    })
}

fn remove_auto_increment(source: &mut File, output: &mut File) -> DatabaseResult<()> {
    use std::io::{BufRead as _, BufReader};
    static TABLE_OPTIONS: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)^(\) ENGINE=[^ ]+) AUTO_INCREMENT=[0-9]+").expect("valid regex")
    });
    for line in BufReader::new(source).lines() {
        let line = line.map_err(DatabaseError::SchemaIo)?;
        let text = TABLE_OPTIONS.replace(&line, "$1");
        writeln!(output, "{text}").map_err(DatabaseError::SchemaIo)?;
    }
    Ok(())
}

#[cfg(test)]
mod client_command_tests {
    use super::*;
    use crate::database::{connectors::ConnectionFactory, events::QueryRole};
    use serde_json::json;
    use std::ffi::OsStr;

    #[tokio::test]
    async fn sql_server_client_command_uses_the_selected_endpoint() {
        let config = json!({
            "driver": "sqlsrv",
            "database": "reporting",
            "username": "reader",
            "password": "fixture-secret",
            "write": {"host": "writer.example", "port": 1434},
            "read": {"host": "::1", "port": 1533, "username": "replica"}
        });
        let factory = ConnectionFactory;
        for (role, server, username) in [
            (None, "tcp:writer.example,1434", "reader"),
            (Some(QueryRole::Read), "tcp:[::1],1533", "replica"),
        ] {
            let config = config.clone();
            let connection = factory
                .make_for_role("reports", Path::new("."), role, None, None, move || {
                    Ok(config.clone())
                })
                .unwrap();
            let command = client_command(&connection).await.unwrap();
            let command = command.as_std();
            assert_eq!(command.get_program(), "sqlcmd");
            assert_eq!(
                command.get_args().collect::<Vec<_>>(),
                [
                    "-S",
                    server,
                    "-d",
                    "reporting",
                    "-U",
                    username,
                    "--encrypt-connection=true",
                ]
                .map(OsStr::new)
            );
            assert_eq!(
                command.get_envs().collect::<Vec<_>>(),
                [
                    (OsStr::new("OSQLPASSWORD"), None),
                    (
                        OsStr::new("SQLCMDPASSWORD"),
                        Some(OsStr::new("fixture-secret")),
                    ),
                ]
            );
        }
    }

    #[tokio::test]
    async fn sql_server_client_command_rejects_unrepresentable_trust_and_authentication() {
        let factory = ConnectionFactory;
        for (config, expected) in [
            (
                json!({"driver": "sqlsrv", "ssl_ca": "certs/private-ca.pem"}),
                "ssl_ca",
            ),
            (json!({"driver": "sqlsrv", "username": ""}), "用户名"),
        ] {
            let connection = factory.make("sqlsrv", config, Path::new(".")).unwrap();
            let error = client_command(&connection).await.unwrap_err();
            assert!(error.to_string().contains(expected));
        }
    }
}
