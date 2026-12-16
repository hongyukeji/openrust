use super::{
    Bindings, Connection, DatabaseError, Transaction, Value, events::TypedQueryBinding, transaction,
};
use std::{fmt, panic::Location};

pub(super) mod template;

pub(super) enum Source<'a> {
    Connection(Connection),
    Transaction(TransactionHandle<'a>),
}

pub(super) enum TransactionHandle<'a> {
    Borrowed(&'a mut Transaction),
    View(Box<Transaction>),
}

impl std::ops::Deref for TransactionHandle<'_> {
    type Target = Transaction;

    fn deref(&self) -> &Transaction {
        match self {
            Self::Borrowed(tx) => tx,
            Self::View(tx) => tx,
        }
    }
}

impl std::ops::DerefMut for TransactionHandle<'_> {
    fn deref_mut(&mut self) -> &mut Transaction {
        match self {
            Self::Borrowed(tx) => tx,
            Self::View(tx) => tx,
        }
    }
}

impl Source<'_> {
    fn connection(&self) -> &Connection {
        match self {
            Self::Connection(connection) => connection,
            Self::Transaction(transaction) => transaction.get_connection(),
        }
    }
}

// 原生位置参数由框架保存，不需要构造 SQLx 的驱动参数和类型信息。

struct TypedQuery<'a> {
    source: Source<'a>,
    sql: super::SqlStr,
    arguments: Result<(), DatabaseError>,
    bindings: Vec<TypedQueryBinding>,
    positional: Option<Vec<Value>>,
    report_positional: bool,
    native_postgres_types: Vec<Option<tokio_postgres::types::Type>>,
    caller: &'static Location<'static>,
    force_writer: bool,
    replay: bool,
}

impl fmt::Debug for TypedQuery<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TypedQuery")
            .field("driver", &self.source.connection().get_driver_name())
            .field("sql", &self.sql.as_str())
            .field("bindings", &self.bindings)
            .finish()
    }
}

impl<'a> TypedQuery<'a> {
    #[track_caller]
    fn new(source: Source<'a>, sql: impl super::SqlSafeStr) -> Self {
        Self {
            source,
            sql: sql.into_sql_str(),
            arguments: Ok(()),
            bindings: Vec::new(),
            positional: Some(Vec::new()),
            report_positional: false,
            native_postgres_types: Vec::new(),
            caller: Location::caller(),
            force_writer: false,
            replay: false,
        }
    }
}

impl TypedQuery<'_> {
    /// 从写连接执行当前读取。
    pub fn use_write_connection(mut self) -> Self {
        self.force_writer = true;
        self
    }

    /// 连接中断后使用新连接重放一次。只对可安全重复执行的查询使用。
    pub fn retry_on_lost_connection(mut self) -> Self {
        self.replay = true;
        self
    }
}

fn diagnostic_bindings<'a>(
    report_positional: bool,
    positional: Option<&'a [Value]>,
    typed: &'a [TypedQueryBinding],
) -> Bindings<'a> {
    if report_positional && let Some(values) = positional {
        Bindings::Positional(values)
    } else {
        Bindings::Typed(typed)
    }
}
