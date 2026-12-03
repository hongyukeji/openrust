use std::{collections::BTreeMap, sync::Arc};

use super::{Connection, test_mysql::MySqlTestOwner, test_postgres::PostgresTestOwner};

#[derive(Clone)]
pub(crate) enum ServerTestOwner {
    Mysql(Arc<MySqlTestOwner>),
    Postgres(Arc<PostgresTestOwner>),
}

impl ServerTestOwner {
    pub(super) fn active(&self) -> bool {
        match self {
            Self::Mysql(owner) => owner.active(),
            Self::Postgres(owner) => owner.active(),
        }
    }

    pub(super) fn driver(&self) -> &'static str {
        match self {
            Self::Mysql(_) => "mysql",
            Self::Postgres(_) => "pgsql",
        }
    }

    pub(super) fn closed_message(&self) -> &'static str {
        match self {
            Self::Mysql(_) => "closed MySQL test schema",
            Self::Postgres(_) => "PostgreSQL 测试库已关闭",
        }
    }

    fn owns(&self, connection: &Connection) -> bool {
        let name = connection.get_database_name();
        connection.get_driver_name() == self.driver()
            && match self {
                Self::Mysql(owner) => owner.is_schema(name),
                Self::Postgres(owner) => owner.owns_database(name),
            }
    }
}

pub(crate) struct ServerTestOwners(pub BTreeMap<String, ServerTestOwner>);

impl ServerTestOwners {
    pub(crate) fn owns(&self, connection: &Connection) -> bool {
        self.0
            .get(connection.get_name())
            .is_some_and(|owner| owner.owns(connection))
    }
}
