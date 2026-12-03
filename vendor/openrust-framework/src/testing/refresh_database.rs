use std::future::Future;

use crate::{
    Application,
    contracts::{container::Container as _, foundation::Application as _},
    database::{
        DatabaseError, DatabaseManager, DatabaseResult,
        migrations::{Migrator, RunOptions},
        test_transaction,
    },
};

pub(crate) struct RefreshDatabase;

impl RefreshDatabase {
    pub(crate) async fn prepare(application: &Application) -> DatabaseResult<()> {
        let container = application.container();
        if !container.bound::<Self>() {
            return Ok(());
        }
        if !application
            .running_unit_tests()
            .map_err(DatabaseError::Unavailable)?
        {
            return Err(DatabaseError::UnsupportedOperation(
                "数据库刷新仅用于测试环境",
            ));
        }
        let connection = container
            .make::<DatabaseManager>()
            .map_err(DatabaseError::Unavailable)?
            .connection(None)?;
        if !test_transaction::is_private_sqlite(&connection) {
            return Err(DatabaseError::UnsupportedOperation(
                "自动刷新需要独立的 SQLite 内存数据库",
            ));
        }
        let migrator = container
            .make::<Migrator>()
            .map_err(DatabaseError::Unavailable)?;
        migrator.run(None, &[], RunOptions::default()).await?;
        Ok(())
    }

    pub(crate) async fn run<T>(
        application: &Application,
        test: impl Future<Output = T>,
    ) -> DatabaseResult<T> {
        let container = application.container();
        if !container.bound::<Self>() {
            return Ok(test.await);
        }
        let connection = container
            .make::<DatabaseManager>()
            .map_err(DatabaseError::Unavailable)?
            .connection(None)?;
        test_transaction::run_private_sqlite(connection, test).await
    }
}
