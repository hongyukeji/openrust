use std::{error::Error, io::ErrorKind};

use crate::contracts::database::LostConnectionDetector as Detector;

/// Recognizes database and Redis transport failures using driver error types.
pub struct LostConnectionDetector;

impl Detector for LostConnectionDetector {
    fn caused_by_lost_connection(&self, error: &(dyn Error + 'static)) -> bool {
        let mut source = Some(error);
        while let Some(error) = source {
            if error
                .downcast_ref::<super::DatabaseError>()
                .is_some_and(|db| {
                    matches!(db, super::DatabaseError::ConnectionRefused { .. })
                        || db
                            .as_server_error()
                            .is_some_and(super::ServerError::is_lost_connection)
                })
                || error
                    .downcast_ref::<sqlx::Error>()
                    .is_some_and(sql_connection_lost)
                || error
                    .downcast_ref::<::redis::RedisError>()
                    .is_some_and(::redis::RedisError::is_connection_dropped)
                || error
                    .downcast_ref::<tokio_postgres::Error>()
                    .is_some_and(|error| {
                        error.is_closed()
                            || error
                                .code()
                                .is_some_and(|code| postgres_connection_lost(code.code()))
                    })
                || error
                    .downcast_ref::<mysql_async::Error>()
                    .is_some_and(mysql_connection_lost)
            {
                return true;
            }
            source = error.source();
        }
        false
    }
}

fn sql_connection_lost(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Io(error) => matches!(
            error.kind(),
            ErrorKind::BrokenPipe
                | ErrorKind::ConnectionAborted
                | ErrorKind::ConnectionRefused
                | ErrorKind::ConnectionReset
                | ErrorKind::NetworkUnreachable
                | ErrorKind::NotConnected
                | ErrorKind::TimedOut
                | ErrorKind::UnexpectedEof
        ),
        sqlx::Error::Database(error) => {
            error
                .code()
                .is_some_and(|code| postgres_connection_lost(&code))
                || error
                    .try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>()
                    .is_some_and(|error| matches!(error.number(), 1053 | 1927 | 2006 | 2013))
        }
        _ => false,
    }
}

fn postgres_connection_lost(code: &str) -> bool {
    code.starts_with("08") || matches!(code, "57P01" | "57P02" | "57P03")
}

fn mysql_connection_lost(error: &mysql_async::Error) -> bool {
    match error {
        mysql_async::Error::Server(error) => matches!(error.code, 1053 | 1927 | 2006 | 2013),
        mysql_async::Error::Io(mysql_async::IoError::Io(error)) => matches!(
            error.kind(),
            ErrorKind::BrokenPipe
                | ErrorKind::ConnectionAborted
                | ErrorKind::ConnectionRefused
                | ErrorKind::ConnectionReset
                | ErrorKind::NetworkUnreachable
                | ErrorKind::NotConnected
                | ErrorKind::TimedOut
                | ErrorKind::UnexpectedEof
        ),
        mysql_async::Error::Driver(mysql_async::DriverError::ConnectionClosed) => true,
        _ => false,
    }
}
