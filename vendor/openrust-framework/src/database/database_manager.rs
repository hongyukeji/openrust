use std::{
    borrow::Cow,
    collections::HashMap,
    future::Future,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, RwLock, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

use serde_json::Value;

use crate::{
    container::Container,
    contracts::{
        config::Repository,
        container::{BindingResolutionError, Container as _},
        events::{Dispatcher as _, Event},
    },
    events::{Dispatcher, EventContext},
    support::facades::application_scope,
};

use super::{
    Connection, ConnectionResolverInterface, DatabaseError, DatabaseResult, QueryInfo,
    connectors::ConnectionFactory,
    events::{BeforeQueryCallback, QueryRole},
    schema::{MorphKeyType, SchemaDefaults},
    test_owners::{ServerTestOwner, ServerTestOwners},
    test_query_counts::TestQueryCounts,
};

tokio::task_local! {
    static CONNECTION_OVERRIDES: ConnectionDefaults;
}

#[derive(Clone, Default)]
pub(crate) struct ConnectionDefaults(Arc<[(Arc<()>, String)]>);

impl ConnectionDefaults {
    pub(crate) fn capture() -> Self {
        CONNECTION_OVERRIDES
            .try_with(Clone::clone)
            .unwrap_or_default()
    }

    fn with(&self, identity: &Arc<()>, name: String) -> Self {
        Self(
            self.0
                .iter()
                .filter(|(manager, _)| !Arc::ptr_eq(manager, identity))
                .cloned()
                .chain([(identity.clone(), name)])
                .collect(),
        )
    }

    pub(crate) fn scope<F: Future>(self, future: F) -> impl Future<Output = F::Output> {
        CONNECTION_OVERRIDES.scope(self, future)
    }

    pub(crate) fn run<T>(self, operation: impl FnOnce() -> T) -> T {
        CONNECTION_OVERRIDES.sync_scope(self, operation)
    }
}

/// Resolves configured connections and manages application-local pools.
pub struct DatabaseManager {
    identity: Arc<()>,
    config: Arc<dyn Repository>,
    root: PathBuf,
    connections: Mutex<HashMap<String, Connection>>,
    test_slot_selected: AtomicBool,
    container: Weak<Container>,
    schema_defaults: Arc<RwLock<SchemaDefaults>>,
    destructive_commands_prohibited: AtomicBool,
    server_test_owners: Option<Arc<ServerTestOwners>>,
    test_query_counts: Option<Weak<TestQueryCounts>>,
    before_executing: Arc<Mutex<Vec<BeforeQueryCallback>>>,
}

impl DatabaseManager {
    pub fn new(config: Arc<dyn Repository>, root: impl Into<PathBuf>) -> Self {
        Self {
            identity: Arc::new(()),
            config,
            root: root.into(),
            connections: Mutex::default(),
            test_slot_selected: AtomicBool::new(false),
            container: Weak::new(),
            schema_defaults: Arc::default(),
            destructive_commands_prohibited: AtomicBool::new(false),
            server_test_owners: None,
            test_query_counts: None,
            before_executing: Arc::default(),
        }
    }

    pub(super) fn with_container(mut self, container: Weak<Container>) -> Self {
        self.container = container;
        self
    }

    pub(super) fn localizer(&self) -> DatabaseResult<Arc<crate::localization::Localizer>> {
        if let Some(container) = self.container.upgrade() {
            return container.get("lang").map_err(|error| match error {
                BindingResolutionError::FactoryFailed { service, source } => {
                    match source.downcast::<crate::localization::TranslationError>() {
                        Ok(error) => DatabaseError::Translation(error),
                        Err(source) => crate::localization::TranslationError::from(
                            BindingResolutionError::FactoryFailed { service, source },
                        )
                        .into(),
                    }
                }
                error => crate::localization::TranslationError::from(error).into(),
            });
        }
        let locale = |key| match self.config.get(key) {
            None => Ok("en".to_owned()),
            Some(Value::String(value)) => Ok(value),
            _ => Err(DatabaseError::InvalidConfiguration(key)),
        };
        Ok(Arc::new(crate::localization::Localizer::new(
            crate::localization::FileLoader::new(crate::localization::language_path(&self.root)),
            locale("app.locale")?,
            locale("app.fallback_locale")?,
        )?))
    }

    pub(super) fn configuration(&self) -> &Arc<dyn Repository> {
        &self.config
    }

    pub(super) fn with_test_services(
        mut self,
        owners: Option<Arc<ServerTestOwners>>,
        query_counts: Option<Weak<TestQueryCounts>>,
    ) -> Self {
        self.server_test_owners = owners;
        self.test_query_counts = query_counts;
        self
    }

    pub(super) async fn dispatch_migration_event(&self, event: impl Event) -> DatabaseResult<()> {
        self.dispatch_migration_event_in(event, None).await
    }

    pub(super) async fn dispatch_migration_event_in(
        &self,
        event: impl Event,
        transaction: Option<&mut super::Transaction>,
    ) -> DatabaseResult<()> {
        let Some(owner) = self.container.upgrade() else {
            return Ok(());
        };
        let dispatcher = owner.get::<Dispatcher>("events")?;
        let mut context = transaction.map_or_else(EventContext::new, EventContext::in_transaction);
        application_scope(owner, dispatcher.dispatch(Arc::new(event), &mut context))
            .await
            .map_err(|error| DatabaseError::MigrationEvent(Box::new(error)))?;
        Ok(())
    }

    pub(super) fn set_morph_key_type(&self, kind: MorphKeyType) {
        self.update_schema_defaults(|defaults| defaults.morph_key_type = kind);
    }

    pub(super) fn set_destructive_commands_prohibited(&self, prohibited: bool) {
        self.destructive_commands_prohibited
            .store(prohibited, Ordering::Relaxed);
    }

    pub(super) fn destructive_commands_prohibited(&self) -> bool {
        self.destructive_commands_prohibited.load(Ordering::Relaxed)
    }

    pub(super) fn update_schema_defaults(&self, update: impl FnOnce(&mut SchemaDefaults)) {
        let mut defaults = self
            .schema_defaults
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        update(&mut defaults);
    }

    /// 为此 Future 选择默认连接。连接名称在查询实际取用时解析。
    pub async fn using_connection<T>(
        &self,
        name: impl Into<String>,
        future: impl Future<Output = T>,
    ) -> T {
        ConnectionDefaults::capture()
            .with(&self.identity, name.into())
            .scope(future)
            .await
    }

    pub fn get_default_connection(&self) -> DatabaseResult<String> {
        if let Ok(Some(name)) = CONNECTION_OVERRIDES.try_with(|overrides| {
            overrides
                .0
                .iter()
                .find(|(manager, _)| Arc::ptr_eq(manager, &self.identity))
                .map(|(_, name)| name.clone())
        }) {
            return Ok(name);
        }
        self.configured_default_connection()
    }

    pub(crate) fn configured_default_connection(&self) -> DatabaseResult<String> {
        Self::configured_default(self.config.as_ref())
    }

    pub(crate) fn configured_default(config: &dyn Repository) -> DatabaseResult<String> {
        match config.get("database.default") {
            None => Ok("sqlite".to_owned()),
            Some(Value::String(name)) if !name.is_empty() => Ok(name),
            _ => Err(DatabaseError::InvalidConfiguration("database.default")),
        }
    }

    pub fn set_default_connection(&self, name: &str) -> DatabaseResult<()> {
        if name.is_empty() {
            return Err(DatabaseError::InvalidConfiguration("database.default"));
        }
        self.config
            .set("database.default", name.into())
            .map_err(|_| DatabaseError::InvalidConfiguration("database.default"))
    }

    fn connections(&self) -> std::sync::MutexGuard<'_, HashMap<String, Connection>> {
        self.connections
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn resolve_name<'a>(&self, name: Option<&'a str>) -> DatabaseResult<Cow<'a, str>> {
        match name {
            Some(name) => Ok(Cow::Borrowed(name)),
            None => self.get_default_connection().map(Cow::Owned),
        }
    }

    pub fn connection(&self, name: Option<&str>) -> DatabaseResult<Connection> {
        let name = self.resolve_name(name)?;
        self.connection_named(&name)
    }

    /// 在本管理器的所有连接上注册查询前回调。
    pub fn before_executing(
        &self,
        callback: impl Fn(&QueryInfo) -> DatabaseResult<()> + Send + Sync + 'static,
    ) {
        self.before_executing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Arc::new(callback));
    }

    pub(crate) fn can_refresh_test_database(
        &self,
        connection: &Connection,
    ) -> DatabaseResult<bool> {
        if connection.get_name() != self.get_default_connection()? {
            return Ok(false);
        }
        if super::test_transaction::is_private_sqlite(connection)
            || self
                .server_test_owners
                .as_ref()
                .is_some_and(|owners| owners.owns(connection))
        {
            return Ok(true);
        }
        let Some(container) = self.container.upgrade() else {
            return Ok(false);
        };
        if !connection.is_sqlite() || !container.bound::<crate::testing::RefreshDatabase>() {
            return Ok(false);
        }
        Ok(container
            .make::<crate::testing::RefreshDatabase>()?
            .owns_sqlite(connection))
    }

    pub(crate) async fn close_test_sqlite(&self, path: &Path) -> DatabaseResult<()> {
        let pools: Vec<_> = self
            .connections()
            .values()
            .filter(|connection| Path::new(connection.get_database_name()) == path)
            .flat_map(|connection| connection.pools.sqlite_test_pools())
            .collect();
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            futures_util::future::join_all(pools.iter().map(|pool| async {
                match pool {
                    super::connection::Pool::Sqlite(pool) => pool.close().await,
                    super::connection::Pool::NativeSqlite(pool) => pool.close().await,
                    _ => unreachable!("测试池只包含 SQLite 连接"),
                }
            })),
        )
        .await
        .map_err(|_| DatabaseError::UnsupportedOperation("SQLite 测试连接仍在使用"))?;
        Ok(())
    }

    pub(crate) fn use_test_sqlite_slot(
        &self,
        original: &Path,
        replacement: &Path,
    ) -> DatabaseResult<bool> {
        let original = original
            .to_str()
            .ok_or(DatabaseError::InvalidConfiguration(
                "database path encoding",
            ))?;
        let replacement = replacement
            .to_str()
            .ok_or(DatabaseError::InvalidConfiguration(
                "database path encoding",
            ))?;
        self.use_test_slot(original, replacement, None)
    }

    pub(crate) fn use_test_server_slot(
        &self,
        original: &str,
        replacement: &str,
        owner: ServerTestOwner,
    ) -> DatabaseResult<bool> {
        self.use_test_slot(original, replacement, Some(owner))
    }

    pub(crate) fn test_slot_resolved(&self, name: &str) -> bool {
        self.test_slot_has_connection(name, &self.connections())
    }

    fn test_slot_has_connection(
        &self,
        name: &str,
        connections: &HashMap<String, Connection>,
    ) -> bool {
        self.test_slot_selected.load(Ordering::Relaxed)
            || connections.keys().any(|key| {
                key == name
                    || key
                        .strip_prefix(name)
                        .is_some_and(|tail| tail.starts_with("::"))
            })
    }

    fn use_test_slot(
        &self,
        original: &str,
        replacement: &str,
        server: Option<ServerTestOwner>,
    ) -> DatabaseResult<bool> {
        let name = self.get_default_connection()?;
        let connections = self.connections();
        if self.test_slot_has_connection(&name, &connections) {
            return Ok(false);
        }
        let Some(Value::Object(mut sources)) = self.config.get("database.connections") else {
            return Ok(false);
        };
        let Some(Value::Object(source)) = sources.get_mut(&name) else {
            return Ok(false);
        };
        if source.get("database").and_then(Value::as_str) != Some(original) {
            return Ok(false);
        }
        let server = server
            .map(|owner| {
                self.server_test_owners
                    .as_ref()
                    .map(|owners| (owners, owner))
                    .ok_or(DatabaseError::InvalidConfiguration(
                        "服务器测试库所有权缺失",
                    ))
            })
            .transpose()?;
        source.insert("database".into(), replacement.into());
        self.config
            .set("database.connections", Value::Object(sources))
            .map_err(|_| DatabaseError::InvalidConfiguration("database.connections"))?;
        if let Some((owners, owner)) = server {
            owners.replace(&name, owner);
        }
        self.test_slot_selected.store(true, Ordering::Relaxed);
        Ok(true)
    }

    pub(super) fn migration_connection(&self, name: Option<&str>) -> DatabaseResult<Connection> {
        let connection = self.connection(name)?;
        if self
            .container
            .upgrade()
            .is_some_and(|container| container.bound::<crate::testing::RefreshDatabase>())
            && !self.can_refresh_test_database(&connection)?
        {
            return Err(DatabaseError::UnsupportedOperation(
                "测试迁移只允许默认的 SQLite 内存数据库或独立托管的测试库",
            ));
        }
        if connection.query_role.is_none() && connection.has_direct_connection() {
            self.connection_named(&format!("{}::direct", connection.get_name()))
        } else {
            Ok(connection)
        }
    }

    fn connection_named(&self, name: &str) -> DatabaseResult<Connection> {
        let slot_selected = {
            let connections = self.connections();
            if let Some(connection) = connections.get(name).cloned() {
                return Ok(connection);
            }
            self.test_slot_selected.load(Ordering::Relaxed)
        };
        let (base, role) = if let Some(base) = name.strip_suffix("::read") {
            (base, Some(QueryRole::Read))
        } else if let Some(base) = name.strip_suffix("::write") {
            (base, Some(QueryRole::Write))
        } else if let Some(base) = name.strip_suffix("::direct") {
            (base, Some(QueryRole::Direct))
        } else {
            (name, None)
        };
        let connection_name = if role == Some(QueryRole::Direct) {
            name
        } else {
            base
        };
        let config = self.config.clone();
        let base_name = base.to_owned();
        let resolved_name = name.to_owned();
        let server_test_owner = self
            .server_test_owners
            .as_ref()
            .map(|owners| {
                owners
                    .get(base)
                    .ok_or_else(|| DatabaseError::UnknownConnection(name.into()))
            })
            .transpose()?;
        let connection = ConnectionFactory
            .make_for_role(
                connection_name,
                &self.root,
                role,
                server_test_owner,
                move || {
                    match config.get("database.connections") {
                        Some(Value::Object(connections)) => connections.get(&base_name).cloned(),
                        None if base_name == "sqlite" => {
                            Some(serde_json::json!({"driver":"sqlite"}))
                        }
                        None => None,
                        _ => {
                            return Err(DatabaseError::InvalidConfiguration(
                                "database.connections",
                            ));
                        }
                    }
                    .ok_or_else(|| DatabaseError::UnknownConnection(resolved_name.clone()))
                },
            )
            .and_then(|mut connection| {
                connection.model_container.clone_from(&self.container);
                connection
                    .test_query_counts
                    .clone_from(&self.test_query_counts);
                connection.schema_defaults.clone_from(&self.schema_defaults);
                connection
                    .manager_before_executing
                    .clone_from(&self.before_executing);
                connection.model_timezone = match self.config.get("app.timezone") {
                    None => jiff::tz::TimeZone::UTC,
                    Some(Value::String(zone)) => crate::support::Date::timezone(&zone)
                        .map_err(|_| DatabaseError::InvalidConfiguration("app.timezone"))?,
                    _ => return Err(DatabaseError::InvalidConfiguration("app.timezone")),
                };
                Ok(connection)
            });
        let mut connections = self.connections();
        if slot_selected != self.test_slot_selected.load(Ordering::Relaxed) {
            // 连接构建期间测试库已换成槽位，重新读取配置。
            drop(connections);
            return self.connection_named(name);
        }
        Ok(connections
            .entry(name.to_owned())
            .or_insert(connection?)
            .clone())
    }

    /// Retires the cached connection's current physical pools.
    pub fn disconnect(&self, name: Option<&str>) -> DatabaseResult<()> {
        let name = self.resolve_name(name)?;
        let connection = self.connections().get(name.as_ref()).cloned();
        if let Some(connection) = connection {
            connection.disconnect();
        }
        Ok(())
    }

    /// Retires the current pools and removes the connection from the manager's cache.
    pub fn purge(&self, name: Option<&str>) -> DatabaseResult<()> {
        let name = self.resolve_name(name)?;
        let connection = self.connections().remove(name.as_ref());
        if let Some(connection) = connection {
            connection.disconnect();
        }
        Ok(())
    }

    /// Rebuilds the named connection's physical pools with the current configuration.
    pub async fn reconnect(&self, name: Option<&str>) -> DatabaseResult<Connection> {
        let name = self.resolve_name(name)?;
        self.disconnect(Some(&name))?;
        let connection = self.connection_named(&name)?;
        connection.establish().await?;
        Ok(connection)
    }
}

impl ConnectionResolverInterface for DatabaseManager {
    fn connection(&self, name: Option<&str>) -> DatabaseResult<Connection> {
        Self::connection(self, name)
    }

    fn get_default_connection(&self) -> DatabaseResult<String> {
        self.get_default_connection()
    }

    fn set_default_connection(&self, name: &str) -> DatabaseResult<()> {
        self.set_default_connection(name)
    }
}
