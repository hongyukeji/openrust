use std::{
    path::{Path, PathBuf},
    str::FromStr,
    sync::Arc,
    time::Duration,
};

use serde_json::{Map, Value};
use sqlx::{
    ConnectOptions as _, Connection as _,
    mysql::{MySqlConnectOptions, MySqlPoolOptions, MySqlSslMode},
    postgres::{PgConnectOptions, PgPoolOptions},
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};

use super::super::{
    Connection, DatabaseError, DatabaseResult, configuration_url_parser,
    connection::Pool,
    connection_pools::{
        ConnectionPools, PoolEndpoint, PoolGeneration, PoolGroup, PoolLifetime,
        ping_sqlx_connection,
    },
    events::QueryRole,
    query::grammars::Grammar,
    schema::{SqliteJsonTypes, TableOptions},
    test_mysql::{MySqlTestConnectOptions, MySqlTestOwner, TestPool as MySqlTestPool},
    test_owners::ServerTestOwner,
    test_postgres::{PostgresTestOwner, TestPool as PostgresTestPool},
};

/// Creates logical connections from configuration and driver connectors.
pub struct ConnectionFactory;

impl ConnectionFactory {
    pub(in crate::database) fn configuration(
        value: Value,
    ) -> DatabaseResult<crate::config::database::ConnectionConfig> {
        use crate::config::database::{ConnectionConfig, Source};
        use crate::database::{AssertSqlSafe, SqlSafeStr as _};
        use crate::time::ExactDuration;

        let settings = match value {
            Value::Object(settings) => settings,
            Value::String(url) => return Ok(ConnectionConfig::new(url)),
            _ => return Err(invalid("database.connections")),
        };
        let mut options = Options(settings);
        let mut config = ConnectionConfig::new("");
        config.max_connections = u32::try_from(options.integer("max_connections", 10)?)
            .map_err(|_| invalid("max_connections"))?;
        config.time_precision = u8::try_from(options.integer("time_precision", 6)?)
            .map_err(|_| invalid("time_precision"))?;
        config.sticky = options.boolean("sticky", true)?;
        config.acquire_timeout = ExactDuration::new(
            options
                .duration("acquire_timeout", 30)?
                .unwrap_or(Duration::from_secs(30)),
        );
        config.idle_timeout = options
            .duration("idle_timeout", 600)?
            .map(ExactDuration::new);
        config.max_lifetime = options
            .duration("max_lifetime", 1800)?
            .map(ExactDuration::new);
        config.init_sql = options
            .init_sql()?
            .iter()
            .map(|sql| AssertSqlSafe(sql.clone()).into_sql_str())
            .collect();
        for key in [
            "max_connections",
            "time_precision",
            "sticky",
            "acquire_timeout",
            "idle_timeout",
            "max_lifetime",
            "init_sql",
        ] {
            options.0.remove(key);
        }
        // 仅转换类型化端点，保留传统读写配置中的其他驱动选项。
        for (key, endpoint) in [("read", &mut config.read), ("write", &mut config.write)] {
            if let Some(value) = options.0.get(key)
                && value
                    .as_object()
                    .is_some_and(|map| map.len() == 1 && map.contains_key("hosts"))
                && let Ok(parsed) = serde_json::from_value(value.clone())
            {
                *endpoint = Some(parsed);
                options.0.remove(key);
            }
        }
        config.source = match options.0.get("url") {
            Some(Value::String(url)) if options.0.len() == 1 => Source::Url(url.clone()),
            _ => Source::Configured(options.0),
        };
        Ok(config)
    }

    pub fn make(&self, name: &str, config: Value, root: &Path) -> DatabaseResult<Connection> {
        self.make_for_role(name, root, None, None, None, move || Ok(config.clone()))
    }

    pub(in crate::database) fn make_for_role(
        &self,
        name: &str,
        root: &Path,
        role: Option<QueryRole>,
        server_test_owner: Option<ServerTestOwner>,
        snapshot: Option<Arc<crate::config::database::ConnectionConfig>>,
        reload: impl Fn() -> DatabaseResult<Value> + Send + Sync + 'static,
    ) -> DatabaseResult<Connection> {
        let raw = reload()?;
        let configuration = match snapshot {
            Some(snapshot) => snapshot,
            None => Arc::new(Self::configuration(raw.clone())?),
        };
        let options = resolve(raw, root, role, server_test_owner.as_ref())?;
        let sqlite = matches!(
            options.pools.writer.first().pool,
            Pool::Sqlite(_) | Pool::NativeSqlite(_)
        );
        let root = root.to_owned();
        Ok(Connection {
            settings: Arc::new(crate::database::connection::ConnectionSettings {
                config: options.config,
                configuration,
                table_options: options.table_options,
                postgres_dont_drop: options.postgres_dont_drop,
                postgres_schemas: options.postgres_schemas,
                database: options.database,
            }),
            name: name.into(),
            time_precision: options.time_precision,
            prefix_indexes: options.prefix_indexes,
            sqlite_json_types: options.sqlite_json_types,
            grammar: options.grammar,
            pools: Arc::new(ConnectionPools::new(
                options.pools,
                server_test_owner.clone(),
                move || {
                    let fresh = resolve(reload()?, &root, role, server_test_owner.as_ref())?.pools;
                    if matches!(
                        fresh.writer.first().pool,
                        Pool::Sqlite(_) | Pool::NativeSqlite(_)
                    ) != sqlite
                    {
                        return Err(invalid("reconnecting with a different database driver"));
                    }
                    Ok(fresh)
                },
            )),
            sqlite,
            sticky: options.sticky,
            outside_transaction: false,
            has_direct_connection: options.has_direct_connection,
            model_timezone: jiff::tz::TimeZone::UTC,
            model_container: std::sync::Weak::new(),
            schema_defaults: Arc::default(),
            routing: Arc::default(),
            transaction_identity: Arc::new(()),
            track_modifications: true,
            query_duration: Arc::default(),
            query_role: role,
            query_log: Arc::default(),
            test_query_counts: None,
            before_executing: Arc::default(),
            manager_before_executing: Arc::default(),
            manager_query_listeners: Arc::default(),
            query_listeners: Arc::default(),
            before_transaction: Arc::default(),
            manager_before_transaction: Arc::default(),
        })
    }
}

struct ConnectionOptions {
    config: Arc<Value>,
    time_precision: Option<u8>,
    database: Arc<str>,
    grammar: Grammar,
    prefix_indexes: bool,
    sqlite_json_types: SqliteJsonTypes,
    table_options: Arc<TableOptions>,
    postgres_dont_drop: Arc<[String]>,
    postgres_schemas: Arc<[String]>,
    sticky: bool,
    has_direct_connection: bool,
    pools: PoolGeneration,
}

fn resolve(
    config: Value,
    root: &Path,
    role: Option<QueryRole>,
    server_test_owner: Option<&ServerTestOwner>,
) -> DatabaseResult<ConnectionOptions> {
    tokio::runtime::Handle::try_current().map_err(|_| invalid("Tokio runtime"))?;
    let mut base = configuration_url_parser::parse(config)?;
    let read = base.remove("read");
    let write = base.remove("write");
    let direct = base.remove("direct").filter(|value| {
        base.get("driver").and_then(Value::as_str) == Some("pgsql")
            && match value {
                Value::Null | Value::Bool(false) => false,
                Value::Object(config) => !config.is_empty(),
                Value::Array(configs) => !configs.is_empty(),
                Value::String(url) => !url.is_empty(),
                _ => true,
            }
    });
    let has_direct_connection = direct.is_some();
    let use_direct = role == Some(QueryRole::Direct) && has_direct_connection;
    if use_direct {
        base.remove("pooled");
        base.remove("emulate_prepares");
    } else if has_direct_connection {
        base.insert("pooled".into(), Value::Bool(true));
    }
    let sticky = Options(base.clone()).boolean("sticky", true)?;
    let mut writers = if use_direct {
        let mut options = merge(&base, direct, "direct")?;
        options.0.remove("pooled");
        if options.string("driver", "")? != "pgsql" {
            return Err(invalid("direct driver"));
        }
        vec![options]
    } else {
        endpoint_options(&base, write, "write")?
    };
    let mut readers = read
        .filter(|value| !value.is_null() && role != Some(QueryRole::Direct))
        .map(|read| endpoint_options(&base, Some(read), "read"))
        .transpose()?;
    let (mut database, mut writer) = build_endpoint_group(&writers, root, server_test_owner, true)?;
    let mut reader = readers
        .as_ref()
        .map(|options| build_endpoint_group(options, root, server_test_owner, false))
        .transpose()?;
    let primary_write = &writers[0];
    let prefix = primary_write.string("prefix", "")?;
    let grammar = match &writer.first().pool {
        Pool::Mysql(_) | Pool::NativeMysql(_)
            if primary_write.string("driver", "")? == "mariadb" =>
        {
            Grammar::mariadb(prefix)
        }
        Pool::Mysql(_) | Pool::NativeMysql(_) => {
            Grammar::mysql(prefix, primary_write.boolean("use_upsert_alias", false)?)
        }
        Pool::Sqlite(_) | Pool::NativeSqlite(_) => Grammar::sqlite(prefix),
        Pool::Postgres(..) | Pool::NativePostgres(_) => Grammar::postgres(prefix)
            .with_truncate_cascade(primary_write.boolean("cascade_on_truncate", true)?),
        Pool::SqlServer(_) => Grammar::sql_server(prefix),
    };
    match role {
        Some(QueryRole::Read) => {
            if let Some((read_database, read_pool)) = reader.take() {
                database = read_database;
                writer = read_pool;
                writers = readers.take().expect("已配置读库端点");
            }
        }
        Some(QueryRole::Write) => reader = None,
        Some(QueryRole::Direct) | None => {}
    }
    let write_options = &writers[0];
    let time_precision = match write_options.0.get("time_precision") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_u64()
                .filter(|value| *value <= 6)
                .ok_or_else(|| invalid("time_precision"))? as u8,
        ),
    };
    let configured = |key| -> DatabaseResult<Option<String>> {
        let value = write_options.string(key, "")?;
        Ok((!value.is_empty()).then(|| value.to_owned()))
    };
    let table_options = match &writer.first().pool {
        Pool::Mysql(_) | Pool::NativeMysql(_) => TableOptions {
            charset: configured("charset")?,
            collation: configured("collation")?,
            engine: configured("engine")?,
        },
        Pool::Postgres(..) | Pool::NativePostgres(_) => TableOptions {
            charset: configured("charset")?,
            ..TableOptions::default()
        },
        _ => TableOptions::default(),
    };
    let sqlite_json_types =
        if matches!(writer.first().pool, Pool::Sqlite(_) | Pool::NativeSqlite(_)) {
            SqliteJsonTypes {
                json: write_options.boolean("use_native_json", false)?,
                jsonb: write_options.boolean("use_native_jsonb", false)?,
            }
        } else {
            SqliteJsonTypes::default()
        };
    let can_create = match &writer.first().pool {
        Pool::Sqlite(_) | Pool::NativeSqlite(_) if database != ":memory:" => {
            let url = write_options.string("sqlite_url", "")?;
            writers.len() == 1 && !sqlite_read_only(write_options, url)?
        }
        Pool::Mysql(_) | Pool::NativeMysql(_) | Pool::Postgres(..) | Pool::NativePostgres(_) => {
            base.get("database").and_then(Value::as_str) == Some(database.as_str())
                && writers.iter().all(|options| {
                    options.0.get("database").and_then(Value::as_str) == Some(database.as_str())
                })
        }
        _ => false,
    };
    let creation_database = (role != Some(QueryRole::Read) && can_create).then(|| database.clone());
    let postgres_dont_drop = if matches!(
        writer.first().pool,
        Pool::Postgres(..) | Pool::NativePostgres(_)
    ) {
        match write_options.0.get("dont_drop") {
            None | Some(Value::Null) => vec!["spatial_ref_sys".into()].into(),
            Some(Value::Array(tables)) => tables
                .iter()
                .map(|table| {
                    table
                        .as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| invalid("dont_drop"))
                })
                .collect::<DatabaseResult<Vec<_>>>()?
                .into(),
            _ => return Err(invalid("dont_drop")),
        }
    } else {
        Arc::default()
    };
    let postgres_schemas = if matches!(
        writer.first().pool,
        Pool::Postgres(..) | Pool::NativePostgres(_)
    ) {
        let options = write_options;
        let username = options.string("username", "root")?;
        postgres_search_path(options)?
            .into_iter()
            .map(|schema| {
                if schema == "$user" {
                    username.to_owned()
                } else {
                    schema
                }
            })
            .collect::<Vec<_>>()
            .into()
    } else {
        Arc::default()
    };
    Ok(ConnectionOptions {
        config: Arc::new(Value::Object(write_options.0.clone())),
        time_precision,
        database: database.into(),
        grammar,
        prefix_indexes: write_options.boolean("prefix_indexes", false)?,
        table_options: Arc::new(table_options),
        postgres_dont_drop,
        postgres_schemas,
        sqlite_json_types,
        sticky,
        has_direct_connection,
        pools: PoolGeneration {
            writer,
            creation_database,
            reader: reader.map(|(_, pool)| pool),
            established: Default::default(),
        },
    })
}

fn endpoint_options(
    base: &Map<String, Value>,
    input: Option<Value>,
    role: &'static str,
) -> DatabaseResult<Vec<Options>> {
    use crate::config::database::{Endpoint, Host};

    let input = match input {
        Some(input) if input.get("hosts").is_some() => input,
        legacy => return merge(base, legacy, role).map(|options| vec![options]),
    };
    let mut endpoint: Endpoint = serde_json::from_value(input).map_err(|_| invalid(role))?;
    if endpoint.hosts.is_empty() {
        return Ok(vec![Options(base.clone())]);
    }
    fastrand::shuffle(&mut endpoint.hosts);
    endpoint
        .hosts
        .into_iter()
        .map(|host| match host {
            Host::Address(address) => {
                let driver = base.get("driver").and_then(Value::as_str);
                if !matches!(driver, Some("mysql" | "mariadb" | "pgsql" | "sqlsrv")) {
                    return Err(invalid(role));
                }
                let (host, port) = parse_endpoint_address(&address).ok_or_else(|| invalid(role))?;
                let mut options = base.clone();
                options.remove("unix_socket");
                options.insert("host".into(), host.into());
                if let Some(port) = port {
                    options.insert("port".into(), port.into());
                }
                Ok(Options(options))
            }
            Host::Url(url) => {
                let mut options = configuration_url_parser::parse(Value::String(url))?;
                if options.get("driver") != base.get("driver") {
                    return Err(invalid(role));
                }
                for key in [
                    "max_connections",
                    "acquire_timeout",
                    "idle_timeout",
                    "max_lifetime",
                    "init_sql",
                    "sticky",
                    "native_driver",
                    "pooled",
                    "emulate_prepares",
                    "prefix",
                    "prefix_indexes",
                    "mask_bindings",
                    "time_precision",
                ] {
                    if let Some(value) = base.get(key) {
                        options.insert(key.into(), value.clone());
                    }
                }
                Ok(Options(options))
            }
        })
        .collect()
}

fn parse_endpoint_address(address: &str) -> Option<(String, Option<u16>)> {
    let (host, port) = if let Some(bracketed) = address.strip_prefix('[') {
        let (host, suffix) = bracketed.split_once(']')?;
        let ip = host.parse::<std::net::Ipv6Addr>().ok()?;
        let port = if suffix.is_empty() {
            None
        } else {
            Some(suffix.strip_prefix(':')?.parse::<u16>().ok()?)
        };
        (ip.to_string(), port)
    } else if let Ok(ip) = address.parse::<std::net::Ipv6Addr>() {
        (ip.to_string(), None)
    } else {
        let (name, port) = match address.rsplit_once(':') {
            Some((name, port)) => (name, Some(port.parse::<u16>().ok()?)),
            None => (address, None),
        };
        (url::Host::parse(name).ok()?.to_string(), port)
    };
    (port != Some(0)).then_some((host, port))
}

fn build_endpoint_group(
    options: &[Options],
    root: &Path,
    owner: Option<&ServerTestOwner>,
    writer: bool,
) -> DatabaseResult<(String, PoolGroup)> {
    let mut endpoints = Vec::with_capacity(options.len());
    let mut database = String::new();
    for options in options {
        let (name, pool) = make_pool(options, root, owner)?;
        let mut endpoint = PoolEndpoint {
            pool,
            schema_credentials: None,
            postgres_schema_target: None,
            postgres_maintenance: None,
        };
        if writer {
            match &endpoint.pool {
                Pool::Mysql(_) | Pool::NativeMysql(_) => {
                    endpoint.schema_credentials = Some(mysql_credentials(options, root)?);
                }
                Pool::Postgres(..) | Pool::NativePostgres(_) => {
                    endpoint.schema_credentials =
                        Some(super::super::migrations::SchemaCredentials {
                            password: options.string("password", "")?.to_owned(),
                            ssl_ca: postgres_ssl_ca(options, root)?,
                            ssl_identity: None,
                        });
                    endpoint.postgres_schema_target =
                        Some(postgres_schema_endpoint(options, root, &name)?);
                    if matches!(&endpoint.pool, Pool::Postgres(..)) {
                        // 保留已选写端，仅在确实需要建库时读取原生 TLS 身份。
                        let selected = Options(options.0.clone());
                        let root = root.to_owned();
                        endpoint.postgres_maintenance =
                            Some(Box::new(move || native_postgres_options(&selected, &root)));
                    }
                }
                _ => {}
            }
        }
        if endpoints.is_empty() {
            database = name;
        }
        endpoints.push(endpoint);
    }
    Ok((database, PoolGroup(endpoints)))
}

fn postgres_schema_endpoint(
    options: &Options,
    root: &Path,
    database: &str,
) -> DatabaseResult<super::super::migrations::PostgresSchemaTarget> {
    let sslmode = postgres_ssl_mode(options)?.as_str();
    let socket = unix_socket(options, root)?;
    let host = match socket.as_deref() {
        Some(socket) => socket.to_str().ok_or_else(|| invalid("unix_socket"))?,
        None => options.string("host", "127.0.0.1")?,
    };
    Ok(super::super::migrations::PostgresSchemaTarget {
        host: host.to_owned(),
        port: u16::try_from(options.integer("port", 5432)?).map_err(|_| invalid("port"))?,
        username: options.string("username", "root")?.to_owned(),
        database: database.to_owned(),
        sslmode,
        identity: postgres_identity(options, root)?,
    })
}

fn merge(
    base: &Map<String, Value>,
    override_config: Option<Value>,
    role: &'static str,
) -> DatabaseResult<Options> {
    let mut options = base.clone();
    let selected = match override_config {
        None | Some(Value::Null) => return Ok(Options(options)),
        Some(Value::Array(configs)) if !configs.is_empty() => {
            let index = fastrand::usize(..configs.len());
            configs
                .into_iter()
                .nth(index)
                .ok_or_else(|| invalid(role))?
        }
        Some(config) => config,
    };
    let selected = configuration_url_parser::parse(selected)?;
    options.extend(selected);
    Ok(Options(options))
}

fn make_pool(
    config: &Options,
    root: &Path,
    server_test_owner: Option<&ServerTestOwner>,
) -> DatabaseResult<(String, Pool)> {
    let driver = config.string("driver", "")?;
    if let Some(owner) = server_test_owner {
        if !owner.active() {
            return Err(invalid(owner.closed_message()));
        }
        if owner.driver() != driver {
            return Err(invalid("测试库连接驱动与所有权不一致"));
        }
    }
    let max = u32::try_from(config.integer("max_connections", 10)?)
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| invalid("max_connections"))?;
    let timeout = config
        .duration("acquire_timeout", 30)?
        .unwrap_or(Duration::from_secs(30));
    match driver {
        "sqlite" => sqlite(config, root, max, timeout),
        "mysql" | "mariadb" => {
            let owner = match server_test_owner {
                Some(ServerTestOwner::Mysql(owner)) => Some(owner),
                _ => None,
            };
            mysql(config, root, max, timeout, owner)
        }
        "pgsql" => {
            let owner = match server_test_owner {
                Some(ServerTestOwner::Postgres(owner)) => Some(owner),
                _ => None,
            };
            postgres(config, root, max, timeout, owner)
        }
        "sqlsrv" => sql_server(config, root, max, timeout),
        _ => Err(DatabaseError::UnsupportedDriver),
    }
}

struct Options(Map<String, Value>);

fn sql_server(
    options: &Options,
    root: &Path,
    max: u32,
    timeout: Duration,
) -> DatabaseResult<(String, Pool)> {
    let port = u16::try_from(options.integer("port", 1433)?)
        .ok()
        .filter(|port| *port > 0)
        .ok_or_else(|| invalid("port"))?;
    let database = options.string("database", "master")?;
    let mut config = tiberius::Config::new();
    config.host(options.string("host", "localhost")?);
    config.port(port);
    config.database(database);
    config.authentication(tiberius::AuthMethod::sql_server(
        options.string("username", "sa")?,
        options.string("password", "")?,
    ));
    config.encryption(tiberius::EncryptionLevel::Required);
    let ca = options.string("ssl_ca", "")?;
    if !ca.is_empty() {
        config.trust_cert_ca(root.join(ca).to_str().ok_or_else(|| invalid("ssl_ca"))?);
    }
    crate::tls::install_crypto_provider();
    Ok((
        database.into(),
        Pool::SqlServer(super::super::sql_server::Pool::new(config, max, timeout)),
    ))
}
impl Options {
    fn init_sql(&self) -> DatabaseResult<Arc<[String]>> {
        match self.0.get("init_sql") {
            None | Some(Value::Null) => Ok(Arc::from([])),
            Some(Value::Array(statements)) => statements
                .iter()
                .map(|statement| {
                    statement
                        .as_str()
                        .filter(|sql| !sql.trim().is_empty() && !sql.contains('\0'))
                        .map(str::to_owned)
                        .ok_or_else(|| invalid("init_sql"))
                })
                .collect::<DatabaseResult<Vec<_>>>()
                .map(Arc::from),
            _ => Err(invalid("init_sql")),
        }
    }

    fn pool_lifetime(&self) -> DatabaseResult<PoolLifetime> {
        Ok(PoolLifetime {
            idle_timeout: self.duration("idle_timeout", 600)?,
            max_lifetime: self.duration("max_lifetime", 1800)?,
        })
    }

    fn duration(&self, key: &'static str, seconds: u64) -> DatabaseResult<Option<Duration>> {
        let duration = match self.0.get(key) {
            None => Duration::from_secs(seconds),
            Some(Value::Null) => return Ok(None),
            Some(Value::Number(number)) => number
                .as_u64()
                .map(Duration::from_secs)
                .ok_or_else(|| invalid(key))?,
            Some(value) => serde::Deserialize::deserialize(value).map_err(|_| invalid(key))?,
        };
        if duration.is_zero() || std::time::Instant::now().checked_add(duration).is_none() {
            return Err(invalid(key));
        }
        Ok(Some(duration))
    }

    fn string<'a>(&'a self, key: &'static str, default: &'a str) -> DatabaseResult<&'a str> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(Value::String(value)) => Ok(value),
            _ => Err(invalid(key)),
        }
    }

    fn integer(&self, key: &'static str, default: u64) -> DatabaseResult<u64> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(value) => value.as_u64().ok_or_else(|| invalid(key)),
        }
    }

    fn boolean(&self, key: &'static str, default: bool) -> DatabaseResult<bool> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(value) => value.as_bool().ok_or_else(|| invalid(key)),
        }
    }
}

fn invalid(key: &'static str) -> DatabaseError {
    DatabaseError::InvalidConfiguration(key)
}

struct PostgresPreparation {
    cache_capacity: usize,
    native: bool,
    emulate: bool,
}

impl PostgresPreparation {
    fn from_config(config: &Options) -> DatabaseResult<Self> {
        let pooled = config.boolean("pooled", false)?;
        let explicit_driver = config
            .0
            .get("native_driver")
            .is_some_and(|value| !value.is_null());
        let native = config.boolean("native_driver", true)?;
        // 事务池默认使用无名语句。有明确驱动选择的连接保留原有缓存默认值。
        let default_capacity = if pooled && !explicit_driver { 0 } else { 100 };
        let cache_capacity =
            usize::try_from(config.integer("statement_cache_capacity", default_capacity)?)
                .map_err(|_| invalid("statement_cache_capacity"))?;
        let emulate =
            config.boolean("emulate_prepares", pooled && !native && cache_capacity != 0)?;
        if explicit_driver && native && emulate {
            return Err(invalid("emulate_prepares"));
        }
        Ok(Self {
            cache_capacity,
            native: native && !emulate,
            emulate,
        })
    }
}

fn postgres(
    config: &Options,
    root: &Path,
    max: u32,
    timeout: Duration,
    owner: Option<&Arc<PostgresTestOwner>>,
) -> DatabaseResult<(String, Pool)> {
    let database = config.string("database", "openrust")?.to_owned();
    let lifetime = config.pool_lifetime()?;
    let init_sql = config.init_sql()?;
    let preparation = PostgresPreparation::from_config(config)?;
    if preparation.native {
        let mut pool = super::super::postgres_native::Pool::new(
            native_postgres_options(config, root)?,
            max,
            timeout,
            lifetime,
            init_sql,
            preparation.cache_capacity,
        );
        if let Some(owner) = owner {
            pool = pool.with_test_owner(owner);
            owner.attach(PostgresTestPool::Native(pool.clone()));
        }
        return Ok((database, Pool::NativePostgres(pool)));
    }
    let options = postgres_connect_options(config, root, &preparation)?;
    let active_owner = owner.cloned();
    let mut pool = PgPoolOptions::new()
        .max_connections(max)
        .acquire_timeout(timeout)
        .idle_timeout(lifetime.idle_timeout)
        .max_lifetime(lifetime.max_lifetime)
        .test_before_acquire(false)
        .before_acquire(move |connection, _| {
            let active = active_owner.as_ref().is_none_or(|owner| owner.active());
            Box::pin(async move {
                if !active {
                    return Ok(false);
                }
                ping_sqlx_connection::<sqlx::Postgres>(connection).await
            })
        });
    if owner.is_some() || !init_sql.is_empty() {
        let verify = owner.cloned();
        pool = pool.after_connect(move |connection, _| {
            let owner = verify.clone();
            let statements = init_sql.clone();
            Box::pin(async move {
                if let Some(owner) = owner {
                    owner.verify_pool(connection).await?;
                }
                for sql in &*statements {
                    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.as_str()))
                        .execute(&mut *connection)
                        .await?;
                }
                Ok(())
            })
        });
    }
    let pool = pool.connect_lazy_with(options);
    if let Some(owner) = owner {
        owner.attach(PostgresTestPool::Sqlx(pool.clone()));
    }
    Ok((database, Pool::Postgres(pool, preparation.emulate)))
}

fn native_postgres_options(
    config: &Options,
    root: &Path,
) -> DatabaseResult<super::super::NativePostgresConnectOptions> {
    let identity = postgres_identity(config, root)?;
    let (sslmode, tls) = super::super::postgres_native::Tls::new(
        postgres_ssl_mode(config)?,
        postgres_ssl_ca(config, root)?.as_deref(),
        identity
            .as_ref()
            .map(|(cert, key)| (cert.as_path(), key.as_path())),
    )?;
    let mut native = tokio_postgres::Config::new();
    match unix_socket(config, root)? {
        #[cfg(unix)]
        Some(socket) => native.host_path(socket),
        #[cfg(not(unix))]
        Some(_) => return Err(invalid("unix_socket")),
        None => native.host(config.string("host", "127.0.0.1")?),
    };
    let path = postgres_quoted_search_path(config)?
        .replace('\\', "\\\\")
        .replace(' ', "\\ ");
    let mut startup = format!("-c search_path={path}");
    let extra = config.string("startup_options", "")?;
    if !extra.is_empty() {
        startup.push(' ');
        startup.push_str(extra);
    }
    native
        .port(u16::try_from(config.integer("port", 5432)?).map_err(|_| invalid("port"))?)
        .user(config.string("username", "root")?)
        .password(config.string("password", "")?)
        .dbname(config.string("database", "openrust")?)
        .options(startup)
        .ssl_mode(sslmode);
    if let Some(name) = config
        .0
        .get("application_name")
        .filter(|value| !value.is_null())
    {
        native.application_name(name.as_str().ok_or_else(|| invalid("application_name"))?);
    }
    Ok(super::super::NativePostgresConnectOptions::new(native, tls))
}

fn postgres_quoted_search_path(config: &Options) -> DatabaseResult<String> {
    Ok(postgres_search_path(config)?
        .into_iter()
        .map(|schema| Grammar::postgres("").quote(&schema))
        .collect::<DatabaseResult<Vec<_>>>()?
        .join(","))
}

fn postgres_connect_options(
    config: &Options,
    root: &Path,
    preparation: &PostgresPreparation,
) -> DatabaseResult<PgConnectOptions> {
    let database = config.string("database", "openrust")?;
    let host = config.string("host", "127.0.0.1")?;
    let port = u16::try_from(config.integer("port", 5432)?).map_err(|_| invalid("port"))?;
    let sslmode = postgres_ssl_mode(config)?
        .as_str()
        .parse()
        .map_err(|_| invalid("sslmode"))?;
    let path = postgres_quoted_search_path(config)?;
    let mut options = PgConnectOptions::new()
        .host(host)
        .port(port)
        .username(config.string("username", "root")?)
        .password(config.string("password", "")?)
        .database(database)
        .ssl_mode(sslmode)
        .options([("search_path", path)])
        .options_raw(config.string("startup_options", "")?);
    if let Some(socket) = unix_socket(config, root)? {
        options = options.socket(socket);
    }
    if let Some(name) = config
        .0
        .get("application_name")
        .filter(|value| !value.is_null())
    {
        options =
            options.application_name(name.as_str().ok_or_else(|| invalid("application_name"))?);
    }
    if let Some(certificate) = postgres_ssl_ca(config, root)? {
        options = options.ssl_root_cert(certificate);
    }
    if let Some((cert, key)) = postgres_identity(config, root)? {
        options = options.ssl_client_cert(cert).ssl_client_key(key);
    }
    if preparation.emulate {
        // Framework query events retain the original statement and separate bindings.
        options = options
            .disable_statement_logging()
            .statement_cache_capacity(0);
    } else {
        options = options.statement_cache_capacity(preparation.cache_capacity);
    }
    Ok(options)
}

fn postgres_search_path(options: &Options) -> DatabaseResult<Vec<String>> {
    for key in ["search_path", "schema"] {
        let schemas = match options.0.get(key) {
            None | Some(Value::Null) => continue,
            Some(Value::Array(items)) => items
                .iter()
                .map(|item| {
                    item.as_str()
                        .filter(|name| !name.is_empty() && !name.contains('\0'))
                        .map(str::to_owned)
                        .ok_or_else(|| invalid(key))
                })
                .collect::<DatabaseResult<Vec<_>>>()?,
            Some(Value::String(path)) => {
                parse_postgres_search_path(path).ok_or_else(|| invalid(key))?
            }
            _ => return Err(invalid(key)),
        };
        if !schemas.is_empty() {
            return Ok(schemas);
        }
    }
    Ok(vec!["public".into()])
}

fn parse_postgres_search_path(mut path: &str) -> Option<Vec<String>> {
    let mut schemas = Vec::new();
    path = path.trim();
    while !path.is_empty() {
        let (schema, rest) = if let Some(quote @ ('"' | '\'')) = path.chars().next() {
            let mut schema = String::new();
            let mut rest = &path[1..];
            loop {
                let end = rest.find(quote)?;
                schema.push_str(&rest[..end]);
                rest = &rest[end + 1..];
                if let Some(next) = rest.strip_prefix(quote) {
                    schema.push(quote);
                    rest = next;
                } else {
                    break;
                }
            }
            (schema, rest.trim_start())
        } else {
            let end = path.find(',').unwrap_or(path.len());
            let schema = path[..end].trim_end();
            if schema.contains(['"', '\'']) || schema.chars().any(char::is_whitespace) {
                return None;
            }
            (schema.to_owned(), &path[end..])
        };
        if schema.is_empty() || schema.contains('\0') {
            return None;
        }
        schemas.push(schema);
        if rest.is_empty() {
            return Some(schemas);
        }
        path = rest.strip_prefix(',')?.trim_start();
        if path.is_empty() {
            return None;
        }
    }
    Some(schemas)
}

fn postgres_ssl_ca(options: &Options, root: &Path) -> DatabaseResult<Option<PathBuf>> {
    let certificate = options.string("sslrootcert", "")?;
    Ok((!certificate.is_empty()).then(|| root.join(certificate)))
}

fn unix_socket(options: &Options, root: &Path) -> DatabaseResult<Option<PathBuf>> {
    let socket = options.string("unix_socket", "")?;
    if !cfg!(unix) && !socket.is_empty() {
        return Err(invalid("unix_socket"));
    }
    Ok((!socket.is_empty()).then(|| root.join(socket)))
}

fn postgres_identity(options: &Options, root: &Path) -> DatabaseResult<Option<(PathBuf, PathBuf)>> {
    let cert = options.string("sslcert", "")?;
    let key = options.string("sslkey", "")?;
    match (cert.is_empty(), key.is_empty()) {
        (true, true) => Ok(None),
        (false, false) => Ok(Some((root.join(cert), root.join(key)))),
        _ => Err(invalid("sslcert/sslkey")),
    }
}

fn postgres_ssl_mode(options: &Options) -> DatabaseResult<crate::config::database::SslMode> {
    options
        .string("sslmode", "prefer")?
        .parse()
        .map_err(|_| invalid("sslmode"))
}

fn sqlite(
    config: &Options,
    root: &Path,
    max: u32,
    timeout: Duration,
) -> DatabaseResult<(String, Pool)> {
    let url = config.string("sqlite_url", "")?;
    let declared = config.string("database", "database/database.sqlite")?;
    use rusqlite::OpenFlags;
    let read_only = sqlite_read_only(config, url)?;
    let memory = sqlite_in_memory(url, declared);
    let target = sqlite_target(config, url, declared)?;
    let database = if memory {
        ":memory:".to_owned()
    } else {
        root.join(&target.path)
            .into_os_string()
            .into_string()
            .map_err(|_| invalid("database path encoding"))?
    };
    let busy_timeout = config.integer("busy_timeout", 5_000)?;
    if busy_timeout > i32::MAX as u64 {
        return Err(invalid("busy_timeout"));
    }
    let cache_capacity = usize::try_from(config.integer("statement_cache_capacity", 100)?)
        .map_err(|_| invalid("statement_cache_capacity"))?;
    let mut settings = indexmap::IndexMap::new();
    let journal = config.string("journal_mode", "")?.to_ascii_uppercase();
    match journal.as_str() {
        "" if memory || read_only => {}
        "" => {
            settings.insert("journal_mode", "WAL".to_owned());
        }
        "DELETE" | "TRUNCATE" | "PERSIST" | "MEMORY" | "WAL" | "OFF" => {
            settings.insert("journal_mode", journal);
        }
        _ => return Err(invalid("journal_mode")),
    }
    let foreign_keys = config.boolean("foreign_key_constraints", true)?;
    settings.insert(
        "foreign_keys",
        if foreign_keys { "ON" } else { "OFF" }.to_owned(),
    );
    let synchronous = match config
        .string("synchronous", "")?
        .to_ascii_lowercase()
        .as_str()
    {
        "0" | "off" => "OFF",
        "" | "1" | "normal" => "NORMAL",
        "2" | "full" => "FULL",
        "3" | "extra" => "EXTRA",
        _ => return Err(invalid("synchronous")),
    };
    settings.insert("synchronous", synchronous.to_owned());
    match config.0.get("pragmas") {
        Some(Value::Object(pragmas)) => {
            for (key, value) in pragmas {
                if !identifier(key) {
                    return Err(invalid("pragmas"));
                }
                let value = match value {
                    Value::Bool(value) => i32::from(*value).to_string(),
                    Value::Number(value) => value.to_string(),
                    Value::String(value) => format!("'{}'", value.replace('\'', "''")),
                    _ => return Err(invalid("pragmas")),
                };
                settings.insert(key.as_str(), value);
            }
        }
        None | Some(Value::Null) => {}
        _ => return Err(invalid("pragmas")),
    }
    let lifetime = config.pool_lifetime()?;
    let init_sql = config.init_sql()?;
    if config.boolean("native_driver", true)? {
        let mut flags = OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_URI;
        flags |= if read_only {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        } else if target.create {
            OpenFlags::SQLITE_OPEN_CREATE | OpenFlags::SQLITE_OPEN_READ_WRITE
        } else {
            OpenFlags::SQLITE_OPEN_READ_WRITE
        };
        flags |= if target.shared {
            OpenFlags::SQLITE_OPEN_SHARED_CACHE
        } else {
            OpenFlags::SQLITE_OPEN_PRIVATE_CACHE
        };
        let mut filename = database.clone();
        if memory {
            flags |= OpenFlags::SQLITE_OPEN_MEMORY;
            if target.path != ":memory:" {
                filename = target.path;
            }
        }
        if !target.uri.is_empty() {
            filename = format!(
                "file:{}?{}",
                percent_encoding::utf8_percent_encode(
                    &filename,
                    percent_encoding::NON_ALPHANUMERIC
                ),
                target.uri
            );
        }
        // 页大小和自动回收等必须在进入 WAL 前设置。
        let mut pragmas = Vec::new();
        for key in [
            "key",
            "cipher_plaintext_header_size",
            "cipher_salt",
            "kdf_iter",
            "cipher_kdf_algorithm",
            "cipher_use_hmac",
            "cipher_compatibility",
            "cipher_page_size",
            "cipher_hmac_algorithm",
            "page_size",
            "locking_mode",
            "auto_vacuum",
        ] {
            if let Some(value) = settings.shift_remove(key) {
                pragmas.push(format!("PRAGMA {key} = {value}"));
            }
        }
        pragmas.extend(
            settings
                .into_iter()
                .map(|(key, value)| format!("PRAGMA {key} = {value}")),
        );
        let options = super::super::sqlite_native::Options {
            filename,
            flags,
            busy_timeout: Duration::from_millis(busy_timeout),
            cache_capacity,
            pragmas,
            init_sql,
        };
        let (max, lifetime) = if memory {
            (
                1,
                PoolLifetime {
                    idle_timeout: None,
                    max_lifetime: None,
                },
            )
        } else {
            (max, lifetime)
        };
        return Ok((
            database,
            Pool::NativeSqlite(super::super::sqlite_native::Pool::new(
                options, max, timeout, lifetime,
            )),
        ));
    }
    let mut options = if !url.is_empty() {
        SqliteConnectOptions::from_str(url).map_err(|_| invalid("url"))?
    } else if memory {
        SqliteConnectOptions::from_str("sqlite::memory:").map_err(|_| invalid("database"))?
    } else {
        SqliteConnectOptions::new()
    };
    if !memory {
        options = options.filename(&database);
    }
    options = options
        .read_only(read_only)
        .create_if_missing(target.create)
        .shared_cache(target.shared)
        .busy_timeout(Duration::from_millis(busy_timeout))
        .statement_cache_capacity(cache_capacity);
    for (key, value) in settings {
        options = options.pragma(key.to_owned(), value);
    }
    let mut pool = SqlitePoolOptions::new()
        .max_connections(max)
        .acquire_timeout(timeout)
        .idle_timeout(lifetime.idle_timeout)
        .max_lifetime(lifetime.max_lifetime)
        .before_acquire(|connection, _| {
            Box::pin(async move { Ok(!connection.is_in_transaction()) })
        });
    if !init_sql.is_empty() {
        pool = pool.after_connect(move |connection, _| {
            let statements = init_sql.clone();
            Box::pin(async move {
                for sql in &*statements {
                    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.as_str()))
                        .execute(&mut *connection)
                        .await?;
                }
                Ok(())
            })
        });
    }
    if memory {
        pool = pool
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None);
    }
    Ok((database, Pool::Sqlite(pool.connect_lazy_with(options))))
}

struct SqliteTarget {
    path: String,
    create: bool,
    shared: bool,
    uri: String,
}

fn sqlite_target(config: &Options, url: &str, declared: &str) -> DatabaseResult<SqliteTarget> {
    let mut target = SqliteTarget {
        path: declared.to_owned(),
        create: false,
        shared: false,
        uri: String::new(),
    };
    if url.is_empty() {
        target.create = config.boolean("create_if_missing", false)?;
        target.shared = config.boolean("shared_cache", false)?;
    } else {
        let tail = url
            .strip_prefix("sqlite://")
            .or_else(|| url.strip_prefix("sqlite:"))
            .ok_or_else(|| invalid("url"))?;
        let (path, query) = tail.split_once('?').unwrap_or((tail, ""));
        target.path = percent_encoding::percent_decode_str(path)
            .decode_utf8()
            .map_err(|_| invalid("url"))?
            .into_owned();
        let mut uri = url::form_urlencoded::Serializer::new(String::new());
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            match (key.as_ref(), value.as_ref()) {
                ("mode", "rw" | "ro" | "memory") => {}
                ("mode", "rwc") => target.create = true,
                ("cache", "shared") => target.shared = true,
                ("cache", "private") => target.shared = false,
                ("immutable", "true" | "1") | ("vfs", _) => {
                    uri.append_pair(&key, &value);
                }
                ("immutable", "false" | "0") => {}
                _ => return Err(invalid("url")),
            }
        }
        target.uri = uri.finish();
    }
    if target.path.contains('\0') {
        return Err(invalid("database path encoding"));
    }
    Ok(target)
}

fn sqlite_in_memory(url: &str, declared: &str) -> bool {
    if url.is_empty() {
        declared == ":memory:"
    } else {
        url.split('?')
            .next()
            .is_some_and(|url| url.ends_with(":memory:"))
            || url.split_once('?').is_some_and(|(_, query)| {
                url::form_urlencoded::parse(query.as_bytes())
                    .any(|(key, value)| key == "mode" && value == "memory")
            })
    }
}

fn sqlite_read_only(config: &Options, url: &str) -> DatabaseResult<bool> {
    if url.is_empty() {
        return config.boolean("read_only", false);
    }
    Ok(url.split_once('?').is_some_and(|(_, query)| {
        url::form_urlencoded::parse(query.as_bytes()).any(|(key, value)| {
            matches!(
                (key.as_ref(), value.as_ref()),
                ("mode", "ro") | ("immutable", "true" | "1")
            )
        })
    }))
}

fn mysql(
    config: &Options,
    root: &Path,
    max: u32,
    timeout: Duration,
    mysql_test_owner: Option<&Arc<MySqlTestOwner>>,
) -> DatabaseResult<(String, Pool)> {
    let options = mysql_connect_options(config, root)?;
    let lifetime = config.pool_lifetime()?;
    let init_sql = config.init_sql()?;
    let database = config.string("database", "")?;
    let strict = config.boolean("strict", true)?;
    let mode = if strict {
        "ONLY_FULL_GROUP_BY,STRICT_TRANS_TABLES,NO_ZERO_IN_DATE,NO_ZERO_DATE,ERROR_FOR_DIVISION_BY_ZERO,NO_ENGINE_SUBSTITUTION"
    } else {
        "NO_ENGINE_SUBSTITUTION"
    };
    let mut hosts = mysql_hosts(config)?;
    fastrand::shuffle(&mut hosts);
    if config.boolean("native_driver", true)?
        && super::super::mysql_native::supports_native(&options)
    {
        let credentials = mysql_credentials(config, root)?;
        let cache_capacity =
            mysql_statement_cache_capacity(config, mysql_async::DEFAULT_STMT_CACHE_SIZE as u64)?;
        let found_rows = config.boolean("found_rows", false)?;
        let mut pools = Vec::with_capacity(hosts.len());
        for host in hosts {
            let selected = options.clone().host(host);
            let native = super::super::mysql_native::connect_options(&selected, &credentials)
                .db_name(selected.database.as_deref())
                .stmt_cache_size(cache_capacity)
                .client_found_rows(found_rows)
                .setup(
                    std::iter::once("SET time_zone = '+00:00'".to_owned())
                        .chain(std::iter::once(format!("SET SESSION sql_mode = '{mode}'")))
                        .chain(init_sql.iter().cloned())
                        // mysql_async 0.37 从列表末尾取出并执行 setup 语句。
                        .rev()
                        .collect::<Vec<_>>(),
                );
            let mut pool = super::super::mysql_native::Pool::new(
                native.into(),
                selected,
                max,
                timeout,
                lifetime,
            );
            if let Some(owner) = mysql_test_owner {
                pool = pool.with_test_owner(owner);
                owner.attach(MySqlTestPool::Native(pool.clone()));
            }
            pools.push(pool);
        }
        return Ok((database.to_owned(), Pool::NativeMysql(pools.into())));
    }
    let options = mysql_sqlx_options(config, root, &options)?;
    let pools = hosts
        .into_iter()
        .map(|host| {
            let verify_owner = mysql_test_owner.cloned();
            let active_owner = mysql_test_owner.cloned();
            let init_sql = init_sql.clone();
            let pool = MySqlPoolOptions::new()
                .max_connections(max)
                .acquire_timeout(timeout)
                .idle_timeout(lifetime.idle_timeout)
                .max_lifetime(lifetime.max_lifetime)
                .test_before_acquire(false)
                .after_connect(move |connection, _| {
                    let owner = verify_owner.clone();
                    let statements = init_sql.clone();
                    Box::pin(async move {
                        if let Some(owner) = owner {
                            owner.verify_pool(connection).await?;
                        }
                        sqlx::query("SET SESSION sql_mode = ?")
                            .bind(mode)
                            .execute(&mut *connection)
                            .await?;
                        for sql in &*statements {
                            sqlx::raw_sql(sqlx::AssertSqlSafe(sql.as_str()))
                                .execute(&mut *connection)
                                .await?;
                        }
                        Ok(())
                    })
                })
                .before_acquire(move |connection, _| {
                    let active = active_owner.as_ref().is_none_or(|owner| owner.active());
                    Box::pin(async move {
                        if !active {
                            return Ok(false);
                        }
                        ping_sqlx_connection::<sqlx::MySql>(connection).await
                    })
                })
                .connect_lazy_with(options.clone().host(host));
            if let Some(owner) = mysql_test_owner {
                owner.attach(MySqlTestPool::Sqlx(pool.clone()));
            }
            pool
        })
        .collect();
    Ok((database.to_owned(), Pool::Mysql(pools)))
}

fn mysql_hosts(config: &Options) -> DatabaseResult<Vec<&str>> {
    Ok(match config.0.get("host") {
        Some(Value::Array(hosts)) if !hosts.is_empty() => hosts
            .iter()
            .map(|host| {
                host.as_str()
                    .filter(|host| !host.is_empty())
                    .ok_or_else(|| invalid("host"))
            })
            .collect::<DatabaseResult<Vec<_>>>()?,
        _ => vec![config.string("host", "127.0.0.1")?],
    })
}

fn mysql_connect_options(
    config: &Options,
    root: &Path,
) -> DatabaseResult<super::super::mysql_native::Endpoint> {
    let port = u16::try_from(config.integer("port", 3306)?)
        .ok()
        .filter(|port| *port > 0)
        .ok_or_else(|| invalid("port"))?;
    let database = config.string("database", "")?;
    let charset = config.string("charset", "utf8mb4")?;
    let collation = config.string("collation", "")?;
    if !identifier(charset) || (!collation.is_empty() && !identifier(collation)) {
        return Err(invalid("charset or collation"));
    }
    let ca = mysql_ssl_ca(config, root)?;
    let ssl = config.string(
        "ssl_mode",
        if ca.is_none() {
            "required"
        } else {
            "verify_identity"
        },
    )?;
    let ssl_mode = ssl.parse().map_err(|_| invalid("ssl_mode"))?;
    if ssl_mode == crate::config::database::SslMode::Allow {
        return Err(invalid("ssl_mode"));
    }
    Ok(super::super::mysql_native::Endpoint {
        host: String::new(),
        port,
        username: config.string("username", "root")?.to_owned(),
        database: (!database.is_empty()).then(|| database.to_owned()),
        charset: charset.to_owned(),
        collation: (!collation.is_empty()).then(|| collation.to_owned()),
        socket: unix_socket(config, root)?,
        ssl_mode,
    })
}

fn mysql_sqlx_options(
    config: &Options,
    root: &Path,
    endpoint: &super::super::mysql_native::Endpoint,
) -> DatabaseResult<MySqlConnectOptions> {
    let ssl_mode = super::super::mysql_native::sqlx_ssl(endpoint.ssl_mode);
    let mut options = MySqlConnectOptions::new()
        .host(&endpoint.host)
        .port(endpoint.port)
        .username(&endpoint.username)
        .password(config.string("password", "")?)
        .charset(&endpoint.charset)
        .found_rows(config.boolean("found_rows", false)?)
        .statement_cache_capacity(mysql_statement_cache_capacity(config, 100)?)
        .pipes_as_concat(false)
        .ssl_mode(ssl_mode);
    if let Some(database) = &endpoint.database {
        options = options.database(database);
    }
    if let Some(collation) = &endpoint.collation {
        options = options.collation(collation);
    }
    if let Some(ca) = mysql_ssl_ca(config, root)? {
        options = options.ssl_ca(ca);
    }
    if let Some((cert, key)) = mysql_ssl_identity(config, root)? {
        options = options.ssl_client_cert(cert).ssl_client_key(key);
    }
    if let Some(socket) = &endpoint.socket {
        options = options.socket(socket);
    }
    if matches!(ssl_mode, MySqlSslMode::VerifyCa) {
        crate::tls::install_crypto_provider();
    }
    Ok(options)
}

pub(crate) enum TestDatabaseConfiguration {
    Sqlite(Map<String, Value>),
    Mysql(Map<String, Value>, Box<MySqlTestConnectOptions>),
    Postgres(
        Map<String, Value>,
        Box<super::super::NativePostgresConnectOptions>,
    ),
}

pub(crate) fn test_database_configuration(
    value: Value,
    root: &Path,
) -> DatabaseResult<Option<TestDatabaseConfiguration>> {
    let mut source = configuration_url_parser::parse(value)?;
    let driver = source.get("driver").and_then(Value::as_str);
    if !matches!(driver, Some("mysql" | "pgsql" | "sqlite")) {
        return Ok(None);
    }
    let sqlite = driver == Some("sqlite");
    let postgres = driver == Some("pgsql");
    // 测试从主配置选择单一服务器，读写端点覆盖不进入测试库。
    for key in ["read", "write", "direct"] {
        source.remove(key);
    }
    let config = Options(source);
    if sqlite {
        let url = config.string("sqlite_url", "")?;
        let database = config.string("database", "database/database.sqlite")?;
        if !url.is_empty() {
            sqlite_target(&config, url, database)?;
        }
        if sqlite_in_memory(url, database) {
            return Ok(None);
        }
        let Options(mut source) = config;
        source.remove("sqlite_url");
        return Ok(Some(TestDatabaseConfiguration::Sqlite(source)));
    }
    if postgres {
        if config.string("database", "")?.is_empty() {
            return Err(invalid("database"));
        }
        PostgresPreparation::from_config(&config)?;
        let options = native_postgres_options(&config, root)?;
        return Ok(Some(TestDatabaseConfiguration::Postgres(
            config.0,
            Box::new(options),
        )));
    }
    let host = mysql_hosts(&config)?[0];
    let options = mysql_connect_options(&config, root)?.host(host);
    if options.database.is_none() {
        return Err(invalid("database"));
    }
    let options = mysql_test_options(&config, root, options)?;
    let host = host.to_owned();
    let Options(mut source) = config;
    source.insert("host".into(), host.into());
    Ok(Some(TestDatabaseConfiguration::Mysql(
        source,
        Box::new(options),
    )))
}

pub(in crate::database) fn mysql_test_url_options(
    url: &str,
    root: &Path,
) -> DatabaseResult<MySqlTestConnectOptions> {
    let mut config = configuration_url_parser::parse(Value::String(url.into()))?;
    for (alias, option) in [("sslmode", "ssl_mode"), ("sslca", "ssl_ca")] {
        if let Some(value) = config.remove(alias) {
            config.entry(option.to_owned()).or_insert(value);
        }
    }
    let config = Options(config);
    let host = mysql_hosts(&config)?[0];
    let options = mysql_connect_options(&config, root)?.host(host);
    mysql_test_options(&config, root, options)
}

fn mysql_test_options(
    config: &Options,
    root: &Path,
    options: super::super::mysql_native::Endpoint,
) -> DatabaseResult<MySqlTestConnectOptions> {
    if config.boolean("native_driver", true)?
        && super::super::mysql_native::supports_native(&options)
    {
        let credentials = mysql_credentials(config, root)?;
        let mysql = super::super::mysql_native::connect_options(&options, &credentials)
            .db_name(options.database.as_deref())
            .stmt_cache_size(mysql_statement_cache_capacity(
                config,
                mysql_async::DEFAULT_STMT_CACHE_SIZE as u64,
            )?);
        Ok(MySqlTestConnectOptions::Native(
            mysql.into(),
            options.ssl_mode,
        ))
    } else {
        Ok(MySqlTestConnectOptions::Sqlx(Box::new(mysql_sqlx_options(
            config, root, &options,
        )?)))
    }
}

fn mysql_statement_cache_capacity(config: &Options, default: u64) -> DatabaseResult<usize> {
    usize::try_from(config.integer("statement_cache_capacity", default)?)
        .map_err(|_| invalid("statement_cache_capacity"))
}

fn mysql_credentials(
    config: &Options,
    root: &Path,
) -> DatabaseResult<super::super::migrations::SchemaCredentials> {
    Ok(super::super::migrations::SchemaCredentials {
        password: config.string("password", "")?.to_owned(),
        ssl_ca: mysql_ssl_ca(config, root)?,
        ssl_identity: mysql_ssl_identity(config, root)?,
    })
}

fn mysql_ssl_identity(
    config: &Options,
    root: &Path,
) -> DatabaseResult<Option<(std::path::PathBuf, std::path::PathBuf)>> {
    let cert = config.string("ssl_cert", "")?;
    let key = config.string("ssl_key", "")?;
    match (cert, key) {
        ("", "") => Ok(None),
        ("", _) | (_, "") => Err(invalid("ssl_cert/ssl_key")),
        (cert, key) => Ok(Some((root.join(cert), root.join(key)))),
    }
}

fn mysql_ssl_ca(config: &Options, root: &Path) -> DatabaseResult<Option<std::path::PathBuf>> {
    let value = config.string(
        "ssl_ca",
        config
            .0
            .get("options")
            .and_then(|options| options["ssl_ca"].as_str())
            .unwrap_or(""),
    )?;
    Ok((!value.is_empty()).then(|| root.join(value)))
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}
