//! Migration discovery, execution, and history.

mod database_creation;

pub(crate) fn is_missing_database(error: &super::DatabaseError) -> bool {
    database_creation::MissingDatabase::from_error(error).is_some()
}
mod database_migration_repository;
mod migration;
mod migration_creator;
mod migration_repository_interface;
mod migration_result;
mod migrator;
mod schema_dump;
mod schema_state;

pub(crate) use migrator::{TestMigrationBuild, WipeOptions};
pub(super) use schema_state::{PostgresSchemaTarget, SchemaCredentials, client_command};

pub use database_migration_repository::DatabaseMigrationRepository;
/// 可合并的编译期迁移组，保留每个条目的构建标识和来源路径。
#[derive(Clone, Default)]
pub struct Migrations(pub(crate) Vec<&'static [MigrationEntry]>);

impl From<&'static [MigrationEntry]> for Migrations {
    fn from(entries: &'static [MigrationEntry]) -> Self {
        Self(vec![entries])
    }
}

impl<const N: usize> From<&'static [MigrationEntry; N]> for Migrations {
    fn from(entries: &'static [MigrationEntry; N]) -> Self {
        Self::from(entries.as_slice())
    }
}

impl Migrations {
    pub fn add(&mut self, migrations: impl Into<Self>) -> &mut Self {
        self.0.extend(migrations.into().0);
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut names = std::collections::BTreeSet::new();
        let mut duplicates = std::collections::BTreeSet::new();
        for entry in self.0.iter().flat_map(|group| group.iter()) {
            let name = std::path::Path::new(entry.path)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .filter(|name| !name.is_empty())
                .ok_or_else(|| format!("无效迁移路径：{}", entry.path))?;
            if !names.insert(name) {
                duplicates.insert(format!("`{name}`"));
            }
        }
        if !duplicates.is_empty() {
            return Err(format!(
                "迁移重复注册：{}",
                duplicates.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
        Ok(())
    }
}

impl std::fmt::Debug for Migrations {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(
                self.0
                    .iter()
                    .flat_map(|group| group.iter().map(|entry| entry.path)),
            )
            .finish()
    }
}

#[derive(Default)]
pub(crate) struct AdditionalMigrations(pub std::sync::RwLock<Migrations>);

pub use migration::{
    Migration, MigrationContext, MigrationDefinition, MigrationEntry, MigrationRegistry,
};
#[doc(hidden)]
pub use openrust_routing_macros::{__migration_build, __package_migration_assets};

/// 注册一个 `async fn migrate`，可显式提供撤销函数。
/// 使用 `connection` 注册直接接收 `&Connection` 的非事务迁移。
/// 使用 `transaction` 注册直接接收 `&mut Transaction` 的事务迁移。
#[macro_export]
macro_rules! migration {
    (transaction $migrate:path) => {
        pub static MIGRATION: $crate::database::migrations::MigrationDefinition =
            $crate::database::migrations::MigrationDefinition::in_transaction(
                |transaction| Box::pin($migrate(transaction)),
                None,
            );
        pub use self::MIGRATION as Definition;
    };
    (transaction $migrate:path, $rollback:path) => {
        pub static MIGRATION: $crate::database::migrations::MigrationDefinition =
            $crate::database::migrations::MigrationDefinition::in_transaction(
                |transaction| Box::pin($migrate(transaction)),
                Some(|transaction| Box::pin($rollback(transaction))),
            );
        pub use self::MIGRATION as Definition;
    };
    (connection $migrate:path) => {
        pub static MIGRATION: $crate::database::migrations::MigrationDefinition =
            $crate::database::migrations::MigrationDefinition::on_connection(
                |connection| Box::pin($migrate(connection)),
                None,
            );
        pub use self::MIGRATION as Definition;
    };
    (connection $migrate:path, $rollback:path) => {
        pub static MIGRATION: $crate::database::migrations::MigrationDefinition =
            $crate::database::migrations::MigrationDefinition::on_connection(
                |connection| Box::pin($migrate(connection)),
                Some(|connection| Box::pin($rollback(connection))),
            );
        pub use self::MIGRATION as Definition;
    };
    ($migrate:path) => {
        pub static MIGRATION: $crate::database::migrations::MigrationDefinition =
            $crate::database::migrations::MigrationDefinition::new(|context| {
                Box::pin($migrate(context))
            });
        pub use self::MIGRATION as Definition;
    };
    ($migrate:path, $rollback:path) => {
        pub static MIGRATION: $crate::database::migrations::MigrationDefinition =
            $crate::database::migrations::MigrationDefinition::new(|context| {
                Box::pin($migrate(context))
            })
            .with_rollback(|context| Box::pin($rollback(context)));
        pub use self::MIGRATION as Definition;
    };
}

/// 为保留文件名的包迁移生成编译条目与可发布源码。
#[doc(hidden)]
#[macro_export]
macro_rules! compiled_migration_assets {
    ($package:literal) => {
        $crate::database::migrations::__package_migration_assets!($package);
    };
    ($package:literal; $($file:literal => $module:ident),+ $(,)?) => {
        const MIGRATION_BUILD: u64 = $crate::database::migrations::__migration_build!();
        const MIGRATION_ENTRIES: &[$crate::database::migrations::MigrationEntry] = &[
            $( $crate::database::migrations::MigrationEntry::new(
                concat!("vendor/openrust-", $package, "/database/migrations/", $file),
                &$module::MIGRATION,
            ).__with_build(MIGRATION_BUILD), )+
        ];
        const MIGRATION_SOURCES: &[(&str, &[u8])] = &[
            $( (
                concat!("database/migrations/", $file),
                concat!(
                    include_str!(concat!("../database/migrations/", $file)),
                    "\npub(crate) use self::MIGRATION as Definition;\n",
                ).as_bytes(),
            ), )+
        ];
    };
}
pub use migration_creator::MigrationCreator;
pub use migration_repository_interface::{MigrationRecord, MigrationRepositoryInterface};
pub use migration_result::MigrationResult;
pub use migrator::{MigrationOutcome, MigrationStatus, Migrator, RollbackOptions, RunOptions};
pub use schema_dump::{SchemaDumps, SchemaFile};
