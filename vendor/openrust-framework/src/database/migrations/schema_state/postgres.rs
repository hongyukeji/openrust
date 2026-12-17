use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
    process::Stdio,
};

use tokio::process::Command;

use crate::database::{Connection, DatabaseError, DatabaseResult, Value, schema::SchemaFallback};

use super::{SchemaCredentials, SchemaInput, run, run_dump};

pub(in crate::database) struct PostgresSchemaTarget {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub database: String,
    pub sslmode: &'static str,
    pub identity: Option<(PathBuf, PathBuf)>,
}

pub(super) async fn dump(
    connection: &Connection,
    target: &PostgresSchemaTarget,
    credentials: &SchemaCredentials,
    migration_table: Option<&str>,
    output: &mut File,
) -> DatabaseResult<()> {
    let mut definitions = dump_command(target, credentials);
    definitions.arg("--schema-only");
    let mut streams = vec![definitions];
    if let Some(table) = migration_table {
        let table = ledger_pattern(connection, table).await?;
        let mut ledger = dump_command(target, credentials);
        ledger.args(["--data-only", "--strict-names", "--table", &table]);
        streams.push(ledger);
    }
    for command in streams {
        let raw = tempfile::tempfile().map_err(DatabaseError::SchemaIo)?;
        let mut raw = run_dump(command, "pg_dump", raw).await?;
        io::copy(&mut raw, output).map_err(DatabaseError::SchemaIo)?;
    }
    Ok(())
}

async fn ledger_pattern(connection: &Connection, reference: &str) -> DatabaseResult<String> {
    let builder = connection.get_schema_builder();
    let (schema, table) = builder.parse_schema_and_table(reference, SchemaFallback::None)?;
    let table = connection
        .grammar
        .quote(&format!("{}{table}", connection.get_table_prefix()))?;
    let target = match schema {
        Some(schema) => format!("{}.{table}", connection.grammar.quote(schema)?),
        None => table.clone(),
    };
    let rows = connection.select_from_write_connection(
        "select n.nspname::text as name from pg_catalog.pg_class c join pg_catalog.pg_namespace n on n.oid = c.relnamespace where c.oid = pg_catalog.to_regclass(?)",
        &[target.into()],
    ).await?;
    let Some(Value::Text(schema)) = rows.first().and_then(|row| row.get("name")) else {
        return Err(DatabaseError::InvalidSchema("snapshot migration ledger"));
    };
    Ok(format!("{}.{table}", connection.grammar.quote(schema)?))
}

pub(super) async fn load(
    target: &PostgresSchemaTarget,
    credentials: &SchemaCredentials,
    source: &SchemaInput<'_>,
) -> DatabaseResult<()> {
    let (program, mut command) = restore_command(target, credentials, source.path());
    let file = source.open()?;
    command.stdin(file).stdout(Stdio::null());
    run(command, program).await
}

fn dump_command(target: &PostgresSchemaTarget, credentials: &SchemaCredentials) -> Command {
    let mut command = command("pg_dump", target, credentials);
    command.args(["--no-owner", "--no-acl"]);
    command
}

fn restore_command(
    target: &PostgresSchemaTarget,
    credentials: &SchemaCredentials,
    path: &Path,
) -> (&'static str, Command) {
    if path.extension().is_some_and(|extension| extension == "sql") {
        let mut command = command("psql", target, credentials);
        command.args([
            "--no-psqlrc",
            "--set=ON_ERROR_STOP=1",
            "--single-transaction",
            "--file=-",
        ]);
        ("psql", command)
    } else {
        let mut command = command("pg_restore", target, credentials);
        command.args([
            "--no-owner",
            "--no-acl",
            "--clean",
            "--if-exists",
            "--single-transaction",
        ]);
        ("pg_restore", command)
    }
}

pub(super) fn command(
    program: &str,
    target: &PostgresSchemaTarget,
    credentials: &SchemaCredentials,
) -> Command {
    // libpq also accepts connection strings as database names. Quote each selected
    // option inside a single connection string so names remain literal values.
    let conninfo = format!(
        "host={} port={} user={} dbname={} sslmode={}",
        conninfo_value(&target.host),
        target.port,
        conninfo_value(&target.username),
        conninfo_value(&target.database),
        target.sslmode,
    );
    let mut command = Command::new(program);
    command
        .arg("--no-password")
        .arg("--dbname")
        .arg(conninfo)
        .env("PGPASSWORD", &credentials.password)
        .env_remove("PGHOSTADDR")
        .env_remove("PGOPTIONS")
        .env_remove("PGSERVICE")
        .env_remove("PGSSLCERT")
        .env_remove("PGSSLKEY")
        .kill_on_drop(true);
    if let Some(ca) = &credentials.ssl_ca {
        command.env("PGSSLROOTCERT", ca);
    }
    if let Some((cert, key)) = &target.identity {
        command.env("PGSSLCERT", cert).env("PGSSLKEY", key);
    }
    command
}

fn conninfo_value(value: &str) -> String {
    format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"))
}

#[cfg(test)]
#[path = "../../../../tests/unit/postgres_schema_state.rs"]
mod tests;
