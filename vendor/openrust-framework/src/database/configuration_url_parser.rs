use serde_json::{Map, Value};

use super::{DatabaseError, DatabaseResult};

/// Resolves connection URLs before the driver builds its options.
pub(crate) fn parse(config: Value) -> DatabaseResult<Map<String, Value>> {
    let mut config = match config {
        Value::Object(config) => config,
        Value::String(url) => Map::from_iter([("url".into(), Value::String(url))]),
        _ => return Err(DatabaseError::InvalidConfiguration("connection")),
    };
    let url = match config.remove("url") {
        None | Some(Value::Null) => return Ok(config),
        Some(Value::String(url)) if url.is_empty() => return Ok(config),
        Some(Value::String(url)) => url,
        _ => return Err(DatabaseError::InvalidConfiguration("url")),
    };
    let (scheme, tail) = url
        .split_once(':')
        .ok_or(DatabaseError::InvalidConfiguration("url"))?;
    let driver = match scheme {
        "mysql2" => "mysql",
        "sqlite3" => "sqlite",
        "postgres" | "postgresql" => "pgsql",
        "mssql" => "sqlsrv",
        driver => driver,
    };
    config.insert("driver".into(), driver.into());
    if driver == "sqlite" {
        parse_sqlite_url(&mut config, tail)?;
        return Ok(config);
    }
    if !matches!(driver, "mysql" | "mariadb" | "pgsql" | "sqlsrv") {
        return Err(DatabaseError::UnsupportedDriver);
    }
    let url = url::Url::parse(&url).map_err(|_| DatabaseError::InvalidConfiguration("url"))?;
    let decode = |value: &str| {
        percent_encoding::percent_decode_str(value)
            .decode_utf8()
            .map(|value| Value::String(value.into_owned()))
            .map_err(|_| DatabaseError::InvalidConfiguration("url"))
    };
    if let Some(host) = url.host_str() {
        config.insert("host".into(), host.trim_matches(['[', ']']).into());
    }
    if let Some(port) = url.port() {
        config.insert("port".into(), port.into());
    }
    if !url.username().is_empty() {
        config.insert("username".into(), decode(url.username())?);
        // An explicit URL username without a password must not inherit another user's secret.
        config.insert(
            "password".into(),
            decode(url.password().unwrap_or_default())?,
        );
    } else if let Some(password) = url.password() {
        config.insert("password".into(), decode(password)?);
    }
    let database = url.path().strip_prefix('/').unwrap_or(url.path());
    if !database.is_empty() {
        config.insert("database".into(), decode(database)?);
    }
    let mysql = matches!(driver, "mysql" | "mariadb");
    let configurable_cache = driver == "pgsql" || mysql;
    for (key, value) in url.query_pairs() {
        let key = match key.as_ref() {
            "ssl_mode" | "ssl-mode" if driver == "pgsql" => "sslmode".into(),
            "ssl_ca" | "ssl-ca" if driver == "pgsql" => "sslrootcert".into(),
            "ssl-cert" if driver == "pgsql" => "sslcert".into(),
            "ssl-key" if driver == "pgsql" => "sslkey".into(),
            "options" if driver == "pgsql" => "startup_options".into(),
            "ssl-mode" => "ssl_mode".into(),
            "ssl-ca" => "ssl_ca".into(),
            "ssl-cert" if mysql => "ssl_cert".into(),
            "ssl-key" if mysql => "ssl_key".into(),
            "socket" => "unix_socket".into(),
            "statement-cache-capacity" if configurable_cache => "statement_cache_capacity".into(),
            _ => key,
        };
        let value = match key.as_ref() {
            "port" | "max_connections" | "acquire_timeout" | "idle_timeout" | "max_lifetime" => {
                Value::from(
                    value
                        .parse::<u64>()
                        .map_err(|_| DatabaseError::InvalidConfiguration("url query"))?,
                )
            }
            "statement_cache_capacity" if configurable_cache => Value::from(
                value
                    .parse::<u64>()
                    .map_err(|_| DatabaseError::InvalidConfiguration("statement_cache_capacity"))?,
            ),
            "strict" => Value::from(
                value
                    .parse::<bool>()
                    .map_err(|_| DatabaseError::InvalidConfiguration("url query"))?,
            ),
            "native_driver" if matches!(driver, "pgsql" | "mysql" | "mariadb") => {
                if value != "true" {
                    return Err(DatabaseError::InvalidConfiguration("native_driver"));
                }
                Value::Bool(true)
            }
            "emulate_prepares" | "pooled" if driver == "pgsql" => Value::from(
                value
                    .parse::<bool>()
                    .map_err(|_| DatabaseError::InvalidConfiguration("url query"))?,
            ),
            _ => Value::String(value.into_owned()),
        };
        config.insert(key.into_owned(), value);
    }
    Ok(config)
}

fn parse_sqlite_url(config: &mut Map<String, Value>, tail: &str) -> DatabaseResult<()> {
    let (path, query) = tail.split_once('?').unwrap_or((tail, ""));
    let path = if matches!(path, "" | "//") {
        ":memory:"
    } else {
        path
    };
    let mut driver_query = url::form_urlencoded::Serializer::new(String::new());
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        let (key, value) = match key.as_ref() {
            "native_driver" => (
                "native_driver",
                value
                    .parse::<bool>()
                    .map_err(|_| DatabaseError::InvalidConfiguration("native_driver"))?
                    .into(),
            ),
            "busy_timeout" => ("busy_timeout", sqlite_number(&value, "busy_timeout")?),
            "idle_timeout" => ("idle_timeout", sqlite_number(&value, "idle_timeout")?),
            "max_lifetime" => ("max_lifetime", sqlite_number(&value, "max_lifetime")?),
            "statement_cache_capacity" => (
                "statement_cache_capacity",
                sqlite_number(&value, "statement_cache_capacity")?,
            ),
            "foreign_keys" => (
                "foreign_key_constraints",
                match value.to_ascii_lowercase().as_str() {
                    "1" | "true" | "on" | "yes" => true.into(),
                    "0" | "false" | "off" | "no" => false.into(),
                    _ => return Err(DatabaseError::InvalidConfiguration("foreign_keys")),
                },
            ),
            "journal_mode" | "synchronous" => {
                let name = if key == "journal_mode" {
                    "journal_mode"
                } else {
                    "synchronous"
                };
                if value.is_empty() {
                    return Err(DatabaseError::InvalidConfiguration(name));
                }
                (name, value.into_owned().into())
            }
            _ => {
                driver_query.append_pair(&key, &value);
                continue;
            }
        };
        config.insert(key.into(), value);
    }
    let mut url = format!("sqlite:{path}");
    let driver_query = driver_query.finish();
    if !driver_query.is_empty() {
        url.push('?');
        url.push_str(&driver_query);
    }
    config.insert("sqlite_url".into(), url.into());
    Ok(())
}

fn sqlite_number(value: &str, key: &'static str) -> DatabaseResult<Value> {
    value
        .parse::<u64>()
        .map(Value::from)
        .map_err(|_| DatabaseError::InvalidConfiguration(key))
}
