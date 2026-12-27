use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, OnceLock, RwLock},
    time::Duration,
};

use serde::Deserialize;

use crate::{
    cache::CacheManager,
    container::Container,
    contracts::{
        container::Container as _,
        encryption::Encrypter,
        session::{Session, SessionHandler},
    },
    cookie::{Cookie, CookieOptions},
    database::{DatabaseManager, identifier::is_identifier_path},
    http::Request,
    support::facades,
};

use super::{
    ArraySessionHandler, CacheBasedSessionHandler, CookieSessionHandler, DatabaseSessionHandler,
    DatabaseSessionMetadata, EncryptedStore, FileSessionHandler, NullSessionHandler, SessionError,
    SessionResult, Store, Value,
};

#[derive(Deserialize)]
#[serde(default)]
struct Settings {
    driver: Option<String>,
    cookie: String,
    lifetime: u64,
    expire_on_close: bool,
    connection: Option<String>,
    store: Option<String>,
    prefix: Option<String>,
    files: Option<PathBuf>,
    table: String,
    http_only: bool,
    partitioned: bool,
    encrypt: bool,
    lottery: [u32; 2],
    block: bool,
    block_store: Option<String>,
    block_lock_seconds: u64,
    block_wait_seconds: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            driver: None,
            cookie: "session".into(),
            lifetime: 120,
            expire_on_close: false,
            connection: None,
            store: None,
            prefix: None,
            files: None,
            table: "sessions".into(),
            http_only: true,
            partitioned: false,
            encrypt: false,
            lottery: [2, 100],
            block: false,
            block_store: None,
            block_lock_seconds: 10,
            block_wait_seconds: 10,
        }
    }
}

/// Selects a session driver and creates a fresh store for each request.
pub struct SessionManager {
    settings: Settings,
    config: Value,
    database: Arc<DatabaseManager>,
    array: ArraySessionHandler,
    cache: Arc<CacheManager>,
    cache_handler: OnceLock<CacheBasedSessionHandler>,
    factories: RwLock<HashMap<String, Arc<DriverFactory>>>,
    base: PathBuf,
    paths: Option<Arc<crate::foundation::Paths>>,
    lifetime: Duration,
}

type RequestUser = Arc<OnceLock<crate::database::Value>>;
type DriverFactory = dyn Fn(
        &Container,
        &Request,
        &mut Option<RequestUser>,
        Duration,
    ) -> SessionResult<Box<dyn SessionHandler>>
    + Send
    + Sync;

pub(super) struct RequestSession {
    pub(super) store: Store,
    pub(super) resume: bool,
    pub(super) cookie_payload: Option<Arc<std::sync::Mutex<String>>>,
    pub(super) database_user: Option<Arc<OnceLock<crate::database::Value>>>,
}

impl SessionManager {
    pub(crate) fn new(
        config: Option<Value>,
        database: Arc<DatabaseManager>,
        cache: Arc<CacheManager>,
        base: PathBuf,
    ) -> SessionResult<Self> {
        let raw_config = config.clone().unwrap_or(Value::Null);
        let mut settings: Settings = match config {
            None | Some(Value::Null) => Settings::default(),
            Some(config @ Value::Object(_)) => {
                serde_json::from_value(config).map_err(|_| SessionError::Configuration)?
            }
            Some(_) => return Err(SessionError::Configuration),
        };
        if let Some(driver) = &mut settings.driver {
            driver.make_ascii_lowercase();
        }
        let lifetime = settings
            .lifetime
            .checked_mul(60)
            .filter(|seconds| i64::try_from(*seconds).is_ok())
            .ok_or(SessionError::Configuration)?;
        if settings.lottery[1] == 0 || settings.lottery[0] > settings.lottery[1] {
            return Err(SessionError::Configuration);
        }
        let lifetime = Duration::from_secs(lifetime);
        Ok(Self {
            settings,
            config: raw_config,
            database,
            array: ArraySessionHandler::new(lifetime),
            cache,
            cache_handler: OnceLock::new(),
            factories: RwLock::default(),
            base,
            paths: None,
            lifetime,
        })
    }

    /// 原生数据库驱动可枚举已有索引元数据；自定义同名驱动不冒充受支持能力。
    pub fn database_handler(&self) -> SessionResult<DatabaseSessionHandler> {
        if self.settings.driver.as_deref() != Some("database")
            || self
                .factories
                .read()
                .map_err(|_| SessionError::Storage)?
                .contains_key("database")
        {
            return Err(SessionError::Configuration);
        }
        DatabaseSessionHandler::new(
            self.database
                .connection(self.settings.connection.as_deref())
                .map_err(|_| SessionError::Storage)?,
            &self.settings.table,
            self.settings.lifetime,
        )
    }

    /// 使用原生解密及Store反序列化只读加载，不更改当前请求、保存会话或触发垃圾回收。
    pub async fn read_database_session(
        &self,
        id: &str,
    ) -> SessionResult<std::collections::BTreeMap<String, Value>> {
        if !super::store::valid_id(id) {
            return Err(SessionError::InvalidValue);
        }
        self.read_stored_session(id, Box::new(self.database_handler()?))
            .await
    }

    /// 只删除通过调用方归属校验、仍未过期且正文及用户索引未变化的原生数据库会话。
    /// 调用方必须验证守卫及登录指纹，并自行排除当前会话。
    pub async fn destroy_database_session_if(
        &self,
        id: &str,
        user_id: crate::database::Value,
        matches: impl FnOnce(&std::collections::BTreeMap<String, Value>) -> bool + Send,
    ) -> SessionResult<bool> {
        if !super::store::valid_id(id) {
            return Err(SessionError::InvalidValue);
        }
        let mut handler = self.database_handler()?;
        let Some(payload) = handler.read(id).await? else {
            return Ok(false);
        };
        let decoded;
        let bytes = if self.settings.encrypt {
            let Ok(text) = std::str::from_utf8(&payload) else {
                return Ok(false);
            };
            let Ok(plain) = Self::encrypter()?.decrypt(text, true) else {
                return Ok(false);
            };
            decoded = plain;
            decoded.as_slice()
        } else {
            payload.as_slice()
        };
        let Ok(attributes) = serde_json::from_slice(bytes) else {
            return Ok(false);
        };
        if !matches(&attributes) {
            return Ok(false);
        }
        handler.destroy_snapshot(id, user_id, &payload).await
    }

    fn encrypter() -> SessionResult<Arc<dyn Encrypter>> {
        facades::current_container()
            .ok_or(SessionError::Configuration)?
            .get::<dyn Encrypter>(crate::container::ServiceKey::typed::<dyn Encrypter>())
            .map_err(|_| SessionError::Configuration)
    }

    /// 校验设备索引所需的原生会话能力，不读取会话或连接数据库。
    pub fn validate_device_session_driver(&self) -> SessionResult<()> {
        self.device_session_handler().map(drop)
    }

    /// 从原生数据库或 Redis 读取设备会话，复用各驱动的过期和解密语义。
    pub async fn read_device_session(
        &self,
        id: &str,
    ) -> SessionResult<std::collections::BTreeMap<String, Value>> {
        if !super::store::valid_id(id) {
            return Err(SessionError::InvalidValue);
        }
        self.read_stored_session(id, self.device_session_handler()?)
            .await
    }

    fn device_session_handler(&self) -> SessionResult<Box<dyn SessionHandler>> {
        match self.settings.driver.as_deref() {
            Some("database") => Ok(Box::new(self.database_handler()?)),
            Some("redis")
                if !self
                    .factories
                    .read()
                    .map_err(|_| SessionError::Storage)?
                    .contains_key("redis") =>
            {
                Ok(Box::new(self.cache_handler("redis")?))
            }
            _ => Err(SessionError::Configuration),
        }
    }

    async fn read_stored_session(
        &self,
        id: &str,
        handler: Box<dyn SessionHandler>,
    ) -> SessionResult<std::collections::BTreeMap<String, Value>> {
        let handler = if self.settings.encrypt {
            Box::new(EncryptedStore::new(handler, Self::encrypter()?)) as Box<dyn SessionHandler>
        } else {
            handler
        };
        let mut store = Store::new(&self.settings.cookie, handler)?;
        store.set_id(Some(id))?;
        store.start().await?;
        Ok(store.all().clone())
    }

    pub fn should_block(&self) -> bool {
        self.settings.block
    }
    pub fn block_driver(&self) -> Option<&str> {
        self.settings.block_store.as_deref()
    }
    pub fn default_route_block_lock_seconds(&self) -> u64 {
        self.settings.block_lock_seconds
    }
    pub fn default_route_block_wait_seconds(&self) -> u64 {
        self.settings.block_wait_seconds
    }
    /// 返回装配时的配置快照，保留自定义配置字段。
    pub fn get_session_config(&self) -> &Value {
        &self.config
    }

    pub(super) fn with_paths(mut self, paths: Arc<crate::foundation::Paths>) -> Self {
        self.paths = Some(paths);
        self
    }

    pub(crate) fn validate_driver(&self) -> Result<(), String> {
        let Some(driver) = self.settings.driver.as_deref() else {
            return Ok(());
        };
        let custom_driver_registered = || {
            self.factories
                .read()
                .map(|factories| factories.contains_key(driver))
                .map_err(|_| "会话驱动注册表不可用")
        };
        match driver {
            "database"
                if !is_identifier_path(&self.settings.table) && !custom_driver_registered()? =>
            {
                Err("配置 `session.table` 必须是有效的表名或 schema.table".into())
            }
            "redis"
                if !self.cache.supports_redis_session_store() && !custom_driver_registered()? =>
            {
                Err("Redis 会话驱动需要启用 `redis` feature 或注册自定义驱动".into())
            }
            "database" | "array" | "memory" | "file" | "native" | "null" | "cookie" | "redis"
            | "apc" | "memcached" | "dynamodb" => Ok(()),
            _ if custom_driver_registered()? => Ok(()),
            _ => Err(format!("未注册会话驱动 `{driver}`")),
        }
    }

    /// Registers a creator for a fresh handler on each request using the named driver.
    pub fn extend<H: SessionHandler + 'static>(
        &self,
        driver: impl Into<String>,
        factory: impl Fn(&Container, &Request) -> SessionResult<H> + Send + Sync + 'static,
    ) -> SessionResult<&Self> {
        self.register_factory(driver.into(), move |container, request, _, _| {
            Ok(Box::new(factory(container, request)?))
        })?;
        Ok(self)
    }

    pub(super) fn register_factory(
        &self,
        driver: String,
        factory: impl Fn(
            &Container,
            &Request,
            &mut Option<RequestUser>,
            Duration,
        ) -> SessionResult<Box<dyn SessionHandler>>
        + Send
        + Sync
        + 'static,
    ) -> SessionResult<()> {
        if driver.trim().is_empty() {
            return Err(SessionError::Configuration);
        }
        let previous = self
            .factories
            .write()
            .map_err(|_| SessionError::Storage)?
            .insert(driver.to_ascii_lowercase(), Arc::new(factory));
        drop(previous);
        Ok(())
    }

    fn cache_handler(&self, driver: &str) -> SessionResult<CacheBasedSessionHandler> {
        if let Some(handler) = self.cache_handler.get() {
            return Ok(handler.clone());
        }
        let store = self
            .settings
            .store
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or(driver);
        let repository = if driver == "redis" {
            self.cache
                .redis_session_store(
                    store,
                    self.settings.connection.as_deref(),
                    self.settings.prefix.as_deref(),
                )
                .map(Arc::new)
        } else {
            self.cache.store(Some(store))
        }
        .map_err(|_| SessionError::Configuration)?;
        Ok(self
            .cache_handler
            .get_or_init(|| CacheBasedSessionHandler::new(repository, self.lifetime))
            .clone())
    }

    pub(crate) fn cookie_name(&self) -> &str {
        &self.settings.cookie
    }

    pub(crate) fn is_configured(&self) -> bool {
        self.settings.driver.is_some()
    }

    pub(super) fn locks_request(&self, options: Option<super::RouteBlock>) -> bool {
        self.should_block() || options.is_some_and(|route| route.lock_seconds != 0)
    }

    pub(crate) async fn lock(
        &self,
        options: Option<super::RouteBlock>,
        id: &str,
    ) -> Result<Option<super::SessionLock>, crate::http::HttpError> {
        if !self.locks_request(options) {
            return Ok(None);
        }
        if self.settings.driver.as_deref() == Some("cookie") {
            return Err(SessionError::Configuration.into());
        }
        let lease = options
            .map(|route| route.lock_seconds)
            .filter(|seconds| *seconds != 0)
            .unwrap_or(self.default_route_block_lock_seconds());
        let wait = options.map_or(self.default_route_block_wait_seconds(), |route| {
            route.wait_seconds
        });
        super::SessionLock::acquire(self.block_driver(), id, lease, wait)
            .await
            .map(Some)
            .map_err(Into::into)
    }

    pub(super) fn build(
        &self,
        request: &Request,
        incoming: Option<&str>,
    ) -> SessionResult<Option<RequestSession>> {
        let mut id = incoming
            .filter(|id| super::store::valid_id(id))
            .map(str::to_owned);
        let mut cookie_payload = None;
        let mut database_user = None;
        let Some(driver) = self.settings.driver.as_deref() else {
            return Ok(None);
        };
        let custom = self
            .factories
            .read()
            .map_err(|_| SessionError::Storage)?
            .get(driver)
            .cloned();
        let handler: Box<dyn SessionHandler> = if let Some(factory) = custom {
            let container = facades::current_container().ok_or(SessionError::Configuration)?;
            factory(&container, request, &mut database_user, self.lifetime)?
        } else {
            match driver {
                "database" => {
                    let db = self
                        .database
                        .connection(self.settings.connection.as_deref())
                        .map_err(|_| SessionError::Storage)?;
                    let mut handler = DatabaseSessionHandler::new(
                        db,
                        &self.settings.table,
                        self.settings.lifetime,
                    )?;
                    handler.set_metadata(DatabaseSessionMetadata {
                        user_id: None,
                        ip_address: Some(
                            request.get_client_ip().map(|address| address.to_string()),
                        ),
                        user_agent: Some(
                            request
                                .headers()
                                .get(::http::header::USER_AGENT)
                                .map(|agent| String::from_utf8_lossy(agent.as_bytes()).into_owned())
                                .unwrap_or_default(),
                        ),
                    });
                    database_user = Some(handler.track_request_user());
                    Box::new(handler)
                }
                "array" => Box::new(self.array.clone()),
                "memory" => {
                    let mut handler = self.array.clone();
                    database_user = Some(handler.track_request_user());
                    Box::new(handler)
                }
                "file" | "native" => Box::new(self.file_handler()?),
                "null" => Box::new(NullSessionHandler),
                "cookie" => {
                    let handler = CookieSessionHandler::new(incoming, self.lifetime)?;
                    id = handler.incoming_id().map(str::to_owned);
                    cookie_payload = Some(handler.output.clone());
                    Box::new(handler)
                }
                "redis" | "apc" | "memcached" | "dynamodb" => Box::new(self.cache_handler(driver)?),
                _ => return Err(SessionError::Configuration),
            }
        };
        let handler = if self.settings.encrypt && cookie_payload.is_none() {
            Box::new(EncryptedStore::new(handler, Self::encrypter()?))
        } else {
            handler
        };
        let mut store = Store::new(&self.settings.cookie, handler)?;
        if let Some(id) = id.as_deref() {
            store.set_id(Some(id))?;
        }
        Ok(Some(RequestSession {
            store,
            resume: id.is_some(),
            cookie_payload,
            database_user,
        }))
    }

    fn file_handler(&self) -> SessionResult<FileSessionHandler> {
        let directory = match &self.settings.files {
            Some(path) if path.as_os_str().is_empty() => return Err(SessionError::Configuration),
            Some(path) => self.base.join(path),
            None => self.paths.as_ref().map_or_else(
                || self.base.join("storage/framework/sessions"),
                |paths| paths.storage_path("framework/sessions"),
            ),
        };
        FileSessionHandler::new(directory, self.lifetime)
    }

    pub(crate) async fn collect_garbage(&self, store: &mut Store) {
        let [hits, total] = self.settings.lottery;
        if crate::lottery::Lottery::odds(hits, total).draw() {
            store.collect_garbage(self.lifetime).await;
        }
    }

    pub(crate) async fn collect_expired_sessions(&self) -> SessionResult<Option<u64>> {
        let Some(driver) = self.settings.driver.as_deref() else {
            return Ok(None);
        };
        if self
            .factories
            .read()
            .map_err(|_| SessionError::Storage)?
            .contains_key(driver)
        {
            return Err(SessionError::Configuration);
        }
        match driver {
            "database" => self.database_handler()?.gc(self.lifetime).await,
            "file" | "native" => self.file_handler()?.gc(self.lifetime).await,
            "redis" | "apc" | "memcached" | "dynamodb" | "array" | "memory" | "cookie" | "null" => {
                Ok(None)
            }
            _ => Err(SessionError::Configuration),
        }
    }

    pub(crate) fn xsrf_cookie(
        &self,
        token: &str,
        stateful_frontend: bool,
    ) -> Result<Cookie, crate::http::HttpError> {
        let minutes =
            i64::try_from(self.settings.lifetime).map_err(|_| SessionError::Configuration)?;
        Ok(facades::Cookie::make(
            "XSRF-TOKEN",
            token,
            minutes,
            &CookieOptions {
                http_only: false,
                same_site: stateful_frontend.then_some(crate::cookie::SameSite::Lax),
                partitioned: self.settings.partitioned,
                ..CookieOptions::default()
            },
        )?)
    }

    pub(crate) fn cookie(
        &self,
        store: &Store,
        payload: Option<&str>,
        stateful_frontend: bool,
    ) -> Result<Cookie, crate::http::HttpError> {
        let minutes = if self.settings.expire_on_close {
            0
        } else {
            i64::try_from(self.settings.lifetime).map_err(|_| SessionError::Configuration)?
        };
        let cookie = facades::Cookie::make(
            store.get_name(),
            payload.unwrap_or_else(|| store.get_id()),
            minutes,
            &CookieOptions {
                http_only: stateful_frontend || self.settings.http_only,
                same_site: stateful_frontend.then_some(crate::cookie::SameSite::Lax),
                partitioned: self.settings.partitioned,
                ..CookieOptions::default()
            },
        )?;
        Ok(if payload.is_some() {
            cookie.with_encrypted_header_limit(super::cookie_session_handler::COOKIE_LIMIT)
        } else {
            cookie
        })
    }
}
