use std::fmt;

/// 数据库服务端或 SQLite 引擎返回的诊断。
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ServerError {
    pub message: String,
    pub code: Option<String>,
    pub mysql_errno: Option<u16>,
    pub constraint: Option<String>,
    pub routine: Option<String>,
    pub kind: ErrorKind,
    pub(super) sqlite_code: Option<i32>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ErrorKind {
    UniqueViolation,
    ForeignKeyViolation,
    CheckViolation,
    NotNullViolation,
    Deadlock,
    SerializationFailure,
    Busy,
    Locked,
    LostConnection,
    Other,
}

impl fmt::Display for ServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ServerError {}

impl ServerError {
    pub const fn is_lost_connection(&self) -> bool {
        matches!(self.kind, ErrorKind::LostConnection)
    }

    fn postgres(
        code: &str,
        message: &str,
        constraint: Option<&str>,
        routine: Option<&str>,
    ) -> Box<Self> {
        Box::new(Self {
            message: message.into(),
            code: Some(code.into()),
            mysql_errno: None,
            constraint: constraint.map(str::to_owned),
            routine: routine.map(str::to_owned),
            sqlite_code: None,
            kind: classify_postgres(code, message),
        })
    }

    fn mysql(errno: u16, state: &str, message: &str) -> Box<Self> {
        Box::new(Self {
            message: message.into(),
            code: Some(state.into()),
            mysql_errno: Some(errno),
            constraint: None,
            routine: None,
            sqlite_code: None,
            kind: classify_mysql(errno, state, message),
        })
    }

    fn sqlite(code: i32, message: String) -> Box<Self> {
        Box::new(Self {
            message,
            code: Some(code.to_string()),
            mysql_errno: None,
            constraint: None,
            routine: None,
            sqlite_code: Some(code),
            kind: classify_sqlite(code),
        })
    }

    pub(super) fn from_postgres(source: &tokio_postgres::Error) -> Option<Box<Self>> {
        let e = source.as_db_error()?;
        Some(Self::postgres(
            e.code().code(),
            e.message(),
            e.constraint(),
            e.routine(),
        ))
    }

    pub(super) fn from_mysql(source: &mysql_async::Error) -> Option<Box<Self>> {
        let mysql_async::Error::Server(e) = source else {
            return None;
        };
        Some(Self::mysql(e.code, &e.state, &e.message))
    }

    pub(super) fn from_sqlite(source: &rusqlite::Error) -> Option<Box<Self>> {
        Some(Self::sqlite(
            source.sqlite_error()?.extended_code,
            source.to_string(),
        ))
    }

    pub(super) fn from_driver(source: &sqlx::Error) -> Option<Box<Self>> {
        let e = source.as_database_error()?;
        if let Some(pg) = e.try_downcast_ref::<sqlx::postgres::PgDatabaseError>() {
            return Some(Self::postgres(
                pg.code(),
                pg.message(),
                pg.constraint(),
                pg.routine(),
            ));
        }
        if let Some(my) = e.try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>() {
            return Some(Self::mysql(
                my.number(),
                my.code().unwrap_or_default(),
                my.message(),
            ));
        }
        e.try_downcast_ref::<sqlx::sqlite::SqliteError>()?;
        Some(Self::sqlite(e.code()?.parse().ok()?, e.message().into()))
    }
}

// 错误码与代理返回的固定消息对应 Laravel Rust e67594d1 db/driver/error.rs。
const LOST_CONNECTION_MESSAGES: [&str; 14] = [
    "read-only option so it cannot execute this statement",
    "server is shutting down",
    "vtgate connection error: no healthy endpoints",
    "primary is not serving, there may be a reparent operation in progress",
    "current keyspace is being resharded",
    "no healthy tablet available",
    "transaction pool connection limit exceeded",
    "no primary available for branch",
    "no replica available for branch",
    "no running members available for branch",
    "failed to connect to upstream",
    "failed to send startup message",
    "failed to read startup message",
    "canceling statement due to conflict with recovery",
];

fn is_lost_connection_message(message: &str) -> bool {
    LOST_CONNECTION_MESSAGES
        .iter()
        .any(|needle| message.contains(needle))
}

fn classify_postgres(code: &str, message: &str) -> ErrorKind {
    match code {
        "23505" => ErrorKind::UniqueViolation,
        "23503" => ErrorKind::ForeignKeyViolation,
        "23514" => ErrorKind::CheckViolation,
        "23502" => ErrorKind::NotNullViolation,
        "40P01" => ErrorKind::Deadlock,
        "40001" => ErrorKind::SerializationFailure,
        "25006" | "25P03" | "57P01" | "57P02" | "57P03" | "57P05" => ErrorKind::LostConnection,
        code if code.starts_with("08") => ErrorKind::LostConnection,
        _ if is_lost_connection_message(message) => ErrorKind::LostConnection,
        _ => ErrorKind::Other,
    }
}

fn classify_mysql(errno: u16, state: &str, message: &str) -> ErrorKind {
    match errno {
        1062 | 1586 => ErrorKind::UniqueViolation,
        1216 | 1217 | 1451 | 1452 => ErrorKind::ForeignKeyViolation,
        3819 | 4025 => ErrorKind::CheckViolation,
        1048 | 1364 => ErrorKind::NotNullViolation,
        1213 => ErrorKind::Deadlock,
        4031 => ErrorKind::LostConnection,
        _ if state.starts_with("08") => ErrorKind::LostConnection,
        _ if is_lost_connection_message(message) => ErrorKind::LostConnection,
        _ => ErrorKind::Other,
    }
}

fn classify_sqlite(extended_code: i32) -> ErrorKind {
    match extended_code {
        1555 | 2067 | 2579 => ErrorKind::UniqueViolation,
        787 => ErrorKind::ForeignKeyViolation,
        275 => ErrorKind::CheckViolation,
        1299 => ErrorKind::NotNullViolation,
        code if (code & 0xff) == 5 => ErrorKind::Busy,
        code if (code & 0xff) == 6 => ErrorKind::Locked,
        _ => ErrorKind::Other,
    }
}
