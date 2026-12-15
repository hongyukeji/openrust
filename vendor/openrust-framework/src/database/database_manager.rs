use std::{
    borrow::Cow,
    collections::{BTreeSet, HashMap},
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

#[derive(Default)]
struct Registry {
    cached: HashMap<String, Connection>,
    overrides: HashMap<String, Option<Arc<crate::config::database::ConnectionConfig>>>,
    identities: HashMap<String, Arc<()>>,
    routing: HashMap<String, Arc<super::ReadRouting>>,
    revision: u64,
}

/// Resolves configured connections and manages application-local pools.
pub struct DatabaseManager {
    identity: Arc<()>,
    config: Arc<dyn Repository>,
    root: PathBuf,
    connections: Mutex<Registry>,
    lifecycle: Arc<super::connection_pools::Lifecycle>,
    test_slot_selected: AtomicBool,
    container: Weak<Container>,
    schema_defaults: Arc<RwLock<SchemaDefaults>>,
    destructive_commands_prohibited: AtomicBool,
    server_test_owners: Option<Arc<ServerTestOwners>>,
    test_query_counts: Option<Weak<TestQueryCounts>>,
    before_executing: Arc<Mutex<Vec<BeforeQueryCallback>>>,
    query_listeners: Arc<super::events::QueryListeners>,
    before_transaction: Arc<Mutex<Vec<super::events::BeforeTransaction>>>,
}

impl DatabaseManager {
    pub fn new(config: Arc<dyn Repository>, root: impl Into<PathBuf>) -> Self {
        Self {
            identity: Arc::new(()),
            config,
            root: root.into(),
            connections: Mutex::default(),
            lifecycle: Arc::default(),
            test_slot_selected: AtomicBool::new(false),
            container: Weak::new(),
            schema_defaults: Arc::default(),
            destructive_commands_prohibited: AtomicBool::new(false),
            server_test_owners: None,
            test_query_counts: None,
            before_executing: Arc::default(),
            query_listeners: Arc::default(),
            before_transaction: Arc::default(),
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

    pub(super) fn repository(&self) -> &Arc<dyn Repository> {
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

    /// 当前作用域的默认连接名。需要处理配置错误时使用 get_default_connection。
    #[track_caller]
    pub fn default_connection_name(&self) -> String {
        self.get_default_connection()
            .expect("数据库默认连接名称配置无效")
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

    fn connections(&self) -> std::sync::MutexGuard<'_, Registry> {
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

    /// 包含尚未创建连接池的配置，不包含按需连接和派生角色。
    pub fn connection_names(&self) -> Vec<String> {
        let mut names: BTreeSet<String> = match self.config.get("database.connections") {
            Some(Value::Object(sources)) => sources.keys().cloned().collect(),
            None => BTreeSet::from(["sqlite".to_owned()]),
            _ => BTreeSet::new(),
        };
        for (name, source) in &self.connections().overrides {
            if source.is_some() {
                names.insert(name.clone());
            } else {
                names.remove(name);
            }
        }
        names.into_iter().collect()
    }

    /// 读取独立配置副本，不创建连接池。
    pub fn configuration(
        &self,
        name: &str,
    ) -> DatabaseResult<crate::config::database::ConnectionConfig> {
        if let Some(entry) = self.connections().overrides.get(name) {
            return entry
                .as_deref()
                .cloned()
                .ok_or_else(|| DatabaseError::UnknownConnection(name.into()));
        }
        let source = match self.config.get("database.connections") {
            Some(Value::Object(mut entries)) => entries.remove(name),
            None if name == "sqlite" => Some(serde_json::json!({"driver":"sqlite"})),
            None => None,
            _ => return Err(DatabaseError::InvalidConfiguration("database.connections")),
        };
        ConnectionFactory::configuration(
            source.ok_or_else(|| DatabaseError::UnknownConnection(name.into()))?,
        )
    }

    /// 替换连接时保留已有句柄与活动事务，不修改应用配置仓库。
    pub fn add_connection(
        &self,
        name: impl Into<String>,
        config: crate::config::database::ConnectionConfig,
    ) -> DatabaseResult<()> {
        self.replace_connection(name.into(), Some(Arc::new(config)));
        Ok(())
    }

    pub fn remove_connection(&self, name: &str) {
        self.replace_connection(name.to_owned(), None);
    }

    fn replace_connection(
        &self,
        name: String,
        options: Option<Arc<crate::config::database::ConnectionConfig>>,
    ) {
        let mut registry = self.connections();
        let retired = ["", "::read", "::write", "::direct"].map(|role| {
            let key = format!("{name}{role}");
            if options.is_none() {
                registry.identities.remove(&key);
            }
            registry.routing.remove(&key);
            registry.cached.remove(&key)
        });
        registry.overrides.insert(name, options);
        registry.revision = registry.revision.wrapping_add(1);
        drop(registry);
        drop(retired);
    }

    pub fn default_connection(&self) -> DatabaseResult<Connection> {
        self.connection(None)
    }

    /// 每次建立独立连接，重连时仍使用传入配置的快照。
    pub fn connect(
        &self,
        config: crate::config::database::ConnectionConfig,
    ) -> DatabaseResult<Connection> {
        let options = Value::try_from(config.clone())
            .map_err(|_| DatabaseError::InvalidConfiguration("database.connections"))?;
        let connection = ConnectionFactory.make_for_role(
            "on-demand",
            &self.root,
            None,
            None,
            Some(Arc::new(config)),
            move || Ok(options.clone()),
        )?;
        self.configure_connection(connection)
    }

    /// 立即停止借出连接，等待已借出的连接归还。取消等待不会重新开启连接池。
    pub fn shutdown(&self) -> impl Future<Output = ()> + Send + use<> {
        self.lifecycle.shutdown()
    }

    fn configure_connection(&self, mut connection: Connection) -> DatabaseResult<Connection> {
        connection.pools.manage(&self.lifecycle)?;
        connection.model_container.clone_from(&self.container);
        connection
            .test_query_counts
            .clone_from(&self.test_query_counts);
        connection.schema_defaults.clone_from(&self.schema_defaults);
        connection
            .manager_before_executing
            .clone_from(&self.before_executing);
        connection
            .manager_query_listeners
            .clone_from(&self.query_listeners);
        connection
            .manager_before_transaction
            .clone_from(&self.before_transaction);
        connection.model_timezone = match self.config.get("app.timezone") {
            None => jiff::tz::TimeZone::UTC,
            Some(Value::String(zone)) => crate::support::Date::timezone(&zone)
                .map_err(|_| DatabaseError::InvalidConfiguration("app.timezone"))?,
            _ => return Err(DatabaseError::InvalidConfiguration("app.timezone")),
        };
        Ok(connection)
    }

    pub fn connection<'a>(&self, name: impl Into<Option<&'a str>>) -> DatabaseResult<Connection> {
        let name = self.resolve_name(name.into())?;
        self.connection_named(&name)
    }

    /// 监听管理器下所有连接的成功查询，包括登记前已获取的连接。
    pub fn listen(&self, callback: impl Fn(&QueryInfo) + Send + Sync + 'static) {
        self.query_listeners.push(callback);
    }

    /// 在全部连接开始事务或保存点之前执行，最外层的层级为零。
    pub fn before_starting_transaction(
        &self,
        callback: impl Fn(&str, usize) -> DatabaseResult<()> + Send + Sync + 'static,
    ) {
        self.before_transaction
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Arc::new(callback));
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
            .cached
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
        self.test_slot_has_connection(name, &self.connections().cached)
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
        if connections.overrides.contains_key(&name)
            || self.test_slot_has_connection(&name, &connections.cached)
        {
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
        let (base, role) = if let Some(base) = name.strip_suffix("::read") {
            (base, Some(QueryRole::Read))
        } else if let Some(base) = name.strip_suffix("::write") {
            (base, Some(QueryRole::Write))
        } else if let Some(base) = name.strip_suffix("::direct") {
            (base, Some(QueryRole::Direct))
        } else {
            (name, None)
        };
        loop {
            let (revision, slot_selected, options) = {
                let registry = self.connections();
                if let Some(connection) = registry.cached.get(name) {
                    return Ok(connection.clone());
                }
                let options = match registry.overrides.get(base) {
                    Some(None) => return Err(DatabaseError::UnknownConnection(name.into())),
                    Some(Some(options)) => Some(options.clone()),
                    None => None,
                };
                (
                    registry.revision,
                    self.test_slot_selected.load(Ordering::Relaxed),
                    options,
                )
            };
            let built = self.build_named(name, base, role, options);
            let mut registry = self.connections();
            if revision != registry.revision
                || slot_selected != self.test_slot_selected.load(Ordering::Relaxed)
            {
                continue;
            }
            let mut connection = built?;
            connection.transaction_identity = registry
                .identities
                .entry(name.to_owned())
                .or_default()
                .clone();
            connection.routing = registry
                .routing
                .entry(name.to_owned())
                .or_insert_with(|| connection.routing.clone())
                .clone();
            return Ok(registry
                .cached
                .entry(name.to_owned())
                .or_insert(connection)
                .clone());
        }
    }

    fn build_named(
        &self,
        name: &str,
        base: &str,
        role: Option<QueryRole>,
        options: Option<Arc<crate::config::database::ConnectionConfig>>,
    ) -> DatabaseResult<Connection> {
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
        ConnectionFactory
            .make_for_role(
                connection_name,
                &self.root,
                role,
                server_test_owner,
                options.clone(),
                move || {
                    if let Some(options) = &options {
                        return Value::try_from(options.as_ref().clone()).map_err(|_| {
                            DatabaseError::InvalidConfiguration("database.connections")
                        });
                    }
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
            .and_then(|connection| self.configure_connection(connection))
    }

    /// Retires the cached connection's current physical pools.
    pub fn disconnect<'a>(&self, name: impl Into<Option<&'a str>>) -> DatabaseResult<()> {
        let name = self.resolve_name(name.into())?;
        let connection = self.connections().cached.get(name.as_ref()).cloned();
        if let Some(connection) = connection {
            connection.disconnect();
        }
        Ok(())
    }

    /// 后续解析使用新池。已持有的句柄继续使用旧池，事务和读写路由保持不变。
    pub fn purge<'a>(&self, name: impl Into<Option<&'a str>>) -> DatabaseResult<()> {
        let name = self.resolve_name(name.into())?;
        let connection = {
            let mut registry = self.connections();
            registry.revision = registry.revision.wrapping_add(1);
            registry.cached.remove(name.as_ref())
        };
        drop(connection);
        Ok(())
    }

    /// Rebuilds the named connection's physical pools with the current configuration.
    pub async fn reconnect(&self, name: Option<&str>) -> DatabaseResult<Connection> {
        let name = self.resolve_name(name)?;
        self.disconnect(name.as_ref())?;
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
