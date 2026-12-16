use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock, RwLock},
};

use serde::Deserialize;

use crate::contracts::config::Repository;

#[cfg(feature = "s3")]
use super::{AwsS3V3Adapter, S3DiskConfig};
use super::{
    FilesystemAdapter, FilesystemError, FilesystemResult, LocalFilesystemAdapter, LocalPermissions,
    Visibility,
};

#[derive(Default)]
struct ResolvedDisk {
    initializing: Mutex<()>,
    adapter: OnceLock<Arc<FilesystemAdapter>>,
}

#[derive(Default)]
struct FakeRegistry {
    resolved: bool,
    disks: HashMap<String, Arc<FilesystemAdapter>>,
}

type DriverFactory = dyn Fn(&FilesystemManager, &serde_json::Value) -> FilesystemResult<Arc<FilesystemAdapter>>
    + Send
    + Sync;

/// Resolves and caches named filesystem disks for one application.
pub struct FilesystemManager {
    config: Arc<dyn Repository>,
    base_path: PathBuf,
    disks: Mutex<HashMap<String, Arc<ResolvedDisk>>>,
    fakes: Mutex<FakeRegistry>,
    factories: RwLock<HashMap<String, Arc<DriverFactory>>>,
}

/// Configuration for an on-demand local disk.
#[derive(Clone, Deserialize)]
pub struct LocalDiskConfig {
    pub root: PathBuf,
    #[serde(default)]
    pub visibility: Visibility,
    pub directory_visibility: Option<Visibility>,
    #[serde(default)]
    pub throw: bool,
    #[serde(default)]
    pub report: bool,
}

impl FilesystemManager {
    pub fn new(config: Arc<dyn Repository>, base_path: PathBuf) -> Self {
        Self {
            config,
            base_path,
            disks: Mutex::default(),
            fakes: Mutex::default(),
            factories: RwLock::default(),
        }
    }

    pub(crate) fn temporary_directory(&self) -> PathBuf {
        self.base_path.join("target/tmp")
    }

    pub fn disk(&self, name: Option<&str>) -> FilesystemResult<Arc<FilesystemAdapter>> {
        let default;
        let name = match name.filter(|name| !name.is_empty()) {
            Some(name) => name,
            None => {
                default = self.get_default_driver()?;
                &default
            }
        };
        if let Some(fake) = self.resolve_fake(name) {
            return Ok(fake);
        }
        let configured = || {
            self.config
                .get("filesystems.disks")
                .and_then(|disks| disks.get(name).cloned())
                .ok_or_else(|| FilesystemError::UnknownDisk { name: name.into() })
        };
        let existing = self
            .disks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(name)
            .cloned();
        let (slot, config) = match existing {
            Some(slot) => (slot, None),
            None => {
                // 不为未知名称创建永久空槽，保留原有错误与缓存边界。
                let config = configured()?;
                let slot = self
                    .disks
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .entry(name.to_owned())
                    .or_default()
                    .clone();
                (slot, Some(config))
            }
        };
        if let Some(disk) = slot.adapter.get() {
            return Ok(Arc::clone(disk));
        }
        let _initializing = slot
            .initializing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(disk) = slot.adapter.get() {
            return Ok(Arc::clone(disk));
        }
        let config = match config {
            Some(config) => config,
            None => configured()?,
        };
        let disk = self.resolve(&config, name)?;
        Ok(Arc::clone(slot.adapter.get_or_init(|| disk)))
    }

    /// 注册当前应用的驱动工厂；已解析的磁盘保持不变，重建前调用 forget_disk。
    /// 工厂在注册表和全局缓存锁之外执行，可解析其他具名磁盘；不得循环解析自身。
    pub fn extend(
        &self,
        driver: impl Into<String>,
        factory: impl Fn(&Self, &serde_json::Value) -> FilesystemResult<Arc<FilesystemAdapter>>
        + Send
        + Sync
        + 'static,
    ) -> &Self {
        self.factories
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(driver.into(), Arc::new(factory));
        self
    }

    /// 按配置构建不缓存的磁盘，保留原有强类型 local／S3 构建入口。
    pub fn build_from_config(
        &self,
        config: serde_json::Value,
    ) -> FilesystemResult<Arc<FilesystemAdapter>> {
        self.resolve(&config, "ondemand")
    }

    fn resolve(
        &self,
        config: &serde_json::Value,
        name: &str,
    ) -> FilesystemResult<Arc<FilesystemAdapter>> {
        let driver = config
            .get("driver")
            .and_then(serde_json::Value::as_str)
            .filter(|driver| !driver.is_empty())
            .ok_or(FilesystemError::InvalidConfiguration)?;
        let factory = self
            .factories
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(driver)
            .cloned();
        if let Some(factory) = factory {
            return factory(self, config);
        }
        let url = match config.get("url") {
            Some(serde_json::Value::String(url)) if !url.is_empty() => Some(url.clone()),
            None | Some(serde_json::Value::Null) => None,
            _ => return Err(FilesystemError::InvalidConfiguration),
        };
        let mount = config.get("mount").and_then(serde_json::Value::as_str);
        let serve = config.get("serve").and_then(serde_json::Value::as_bool) == Some(true);
        let disk = match config.get("driver").and_then(serde_json::Value::as_str) {
            Some("local") => {
                let permissions =
                    LocalPermissions::from_config(config.get("permissions").cloned())?;
                self.build_local(
                    serde_json::from_value(config.clone())
                        .map_err(|_| FilesystemError::InvalidConfiguration)?,
                    permissions,
                    match mount {
                        Some(prefix)
                            if config.get("public").and_then(serde_json::Value::as_bool)
                                == Some(true) =>
                        {
                            Some(prefix.to_owned())
                        }
                        Some(_) => None,
                        None => url,
                    },
                )?
            }
            #[cfg(feature = "s3")]
            Some("managed_cloud") => {
                let settings: S3DiskConfig = serde_json::from_value(config.clone())
                    .map_err(|_| FilesystemError::InvalidConfiguration)?;
                if settings.endpoint.is_none()
                    || settings.key.is_none()
                    || settings.secret.is_none()
                {
                    return Err(FilesystemError::InvalidConfiguration);
                }
                if let Some(base) = &url {
                    let parsed =
                        url::Url::parse(base).map_err(|_| FilesystemError::InvalidConfiguration)?;
                    if !matches!(parsed.scheme(), "http" | "https")
                        || parsed.host_str().is_none()
                        || !parsed.username().is_empty()
                        || parsed.password().is_some()
                        || parsed.query().is_some()
                        || parsed.fragment().is_some()
                    {
                        return Err(FilesystemError::InvalidConfiguration);
                    }
                }
                let report = settings.report;
                let mut adapter = AwsS3V3Adapter::new(settings)?;
                adapter.require_public_base();
                Arc::new(FilesystemAdapter::s3(adapter, true, report, url))
            }
            #[cfg(feature = "s3")]
            Some("s3") => self.build_s3_adapter(
                serde_json::from_value(config.clone())
                    .map_err(|_| FilesystemError::InvalidConfiguration)?,
                url,
            )?,
            Some(_) => return Err(FilesystemError::UnsupportedOperation),
            None => return Err(FilesystemError::InvalidConfiguration),
        };
        let disk = if let Some(prefix) = mount {
            let mut disk = disk;
            let all = self
                .config
                .get("filesystems.disks")
                .ok_or(FilesystemError::InvalidConfiguration)?;
            let disks = all
                .as_object()
                .ok_or(FilesystemError::InvalidConfiguration)?;
            if disks.get(name) != Some(config) {
                return Err(FilesystemError::UnsupportedOperation);
            }
            let parent = format!("{prefix}/");
            let nested = disks
                .values()
                .filter_map(|settings| settings.get("mount")?.as_str()?.strip_prefix(&parent))
                .map(|suffix| format!("{suffix}/"))
                .collect();
            if let Some(disk) = Arc::get_mut(&mut disk) {
                disk.mount_as(name, nested);
            }
            disk
        } else if serve {
            let mut disk = disk;
            if let Some(disk) = Arc::get_mut(&mut disk) {
                disk.serve_as(name);
            }
            disk
        } else {
            disk
        };
        Ok(disk)
    }

    pub(super) fn owns_mount(&self, name: &str, disk: &FilesystemAdapter) -> bool {
        // 只核对现有实例，不能因外部管理器请求 URL 而解析当前应用的同名磁盘。
        let registry = self
            .fakes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(fake) = registry.disks.get(name) {
            return std::ptr::eq(fake.as_ref(), disk);
        }
        drop(registry);
        let disks = self
            .disks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(slot) = disks.get(name) else {
            return false;
        };
        slot.adapter
            .get()
            .is_some_and(|registered| std::ptr::eq(registered.as_ref(), disk))
    }

    pub(crate) fn resolve_fake(&self, name: &str) -> Option<Arc<FilesystemAdapter>> {
        let mut registry = self
            .fakes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        registry.resolved = true;
        registry.disks.get(name).cloned()
    }

    pub(crate) fn fake(&self, name: &str) -> FilesystemResult<Arc<FilesystemAdapter>> {
        let all = self
            .config
            .get("filesystems.disks")
            .ok_or(FilesystemError::InvalidConfiguration)?;
        let config = all
            .get(name)
            .ok_or_else(|| FilesystemError::UnknownDisk { name: name.into() })?;
        let mut registry = self
            .fakes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if registry.resolved {
            return Err(FilesystemError::UnsupportedOperation);
        }
        let local = config.get("driver").and_then(serde_json::Value::as_str) == Some("local");
        let mount = config
            .get("mount")
            .and_then(serde_json::Value::as_str)
            .filter(|_| local);
        let public = config.get("public").and_then(serde_json::Value::as_bool) == Some(true);
        let base = self.temporary_directory();
        std::fs::create_dir_all(&base)?;
        let directory = tempfile::Builder::new()
            .prefix("storage-")
            .tempdir_in(base)?;
        let visibility = if local {
            serde_json::from_value::<LocalDiskConfig>(config.clone())
                .map_err(|_| FilesystemError::InvalidConfiguration)?
                .visibility
        } else {
            Visibility::default()
        };
        let mut adapter = LocalFilesystemAdapter::new(
            directory.path().to_owned(),
            visibility,
            visibility,
            LocalPermissions::default(),
        );
        adapter.temporary = Some(Arc::new(directory));
        let url = match mount {
            Some(prefix) => public.then(|| prefix.to_owned()),
            None => Some(format!("/{}", crate::url::encode_segment(name))),
        };
        let mut disk = FilesystemAdapter::local(adapter, true, false, url);
        if let Some(prefix) = mount {
            let parent = format!("{prefix}/");
            let nested = all
                .as_object()
                .ok_or(FilesystemError::InvalidConfiguration)?
                .values()
                .filter_map(|settings| settings.get("mount")?.as_str()?.strip_prefix(&parent))
                .map(|suffix| format!("{suffix}/"))
                .collect();
            disk.mount_as(name, nested);
        }
        let disk = Arc::new(disk);
        registry.disks.insert(name.to_owned(), disk.clone());
        Ok(disk)
    }

    pub(crate) fn read_through_config(
        &self,
        name: &str,
    ) -> FilesystemResult<Option<crate::config::filesystems::ReadThroughDisk>> {
        let disks = self.config.get("filesystems.disks");
        let Some(config) = disks.as_ref().and_then(|disks| disks.get(name)) else {
            return Ok(None);
        };
        if config.get("driver").and_then(serde_json::Value::as_str) != Some("read_through") {
            return Ok(None);
        }
        serde_json::from_value(config.clone())
            .map(Some)
            .map_err(|_| FilesystemError::InvalidConfiguration)
    }

    pub fn get_default_driver(&self) -> FilesystemResult<String> {
        match self.config.get("filesystems.default") {
            Some(serde_json::Value::String(name)) if !name.is_empty() => Ok(name),
            _ => Err(FilesystemError::InvalidConfiguration),
        }
    }

    pub fn get_default_cloud_driver(&self) -> FilesystemResult<String> {
        match self.config.get("filesystems.cloud") {
            None | Some(serde_json::Value::Null) => Ok("s3".into()),
            Some(serde_json::Value::String(name)) if !name.is_empty() => Ok(name),
            _ => Err(FilesystemError::InvalidConfiguration),
        }
    }

    pub fn build(&self, config: LocalDiskConfig) -> FilesystemResult<Arc<FilesystemAdapter>> {
        self.build_local(config, LocalPermissions::default(), None)
    }

    pub fn build_with_permissions(
        &self,
        config: LocalDiskConfig,
        permissions: LocalPermissions,
    ) -> FilesystemResult<Arc<FilesystemAdapter>> {
        permissions.validate()?;
        self.build_local(config, permissions, None)
    }

    fn build_local(
        &self,
        config: LocalDiskConfig,
        permissions: LocalPermissions,
        url: Option<String>,
    ) -> FilesystemResult<Arc<FilesystemAdapter>> {
        if config.root.as_os_str().is_empty() {
            return Err(FilesystemError::InvalidConfiguration);
        }
        let local = LocalFilesystemAdapter::new(
            self.base_path.join(config.root),
            config.visibility,
            config.directory_visibility.unwrap_or(config.visibility),
            permissions,
        );
        Ok(Arc::new(FilesystemAdapter::local(
            local,
            config.throw,
            config.report,
            url,
        )))
    }

    #[cfg(feature = "s3")]
    pub fn build_s3(&self, config: S3DiskConfig) -> FilesystemResult<Arc<FilesystemAdapter>> {
        self.build_s3_adapter(config, None)
    }

    #[cfg(feature = "s3")]
    fn build_s3_adapter(
        &self,
        config: S3DiskConfig,
        url: Option<String>,
    ) -> FilesystemResult<Arc<FilesystemAdapter>> {
        let throw = config.throw;
        let report = config.report;
        let driver = AwsS3V3Adapter::new(config)?;
        Ok(Arc::new(FilesystemAdapter::s3(driver, throw, report, url)))
    }

    pub fn forget_disk(&self, name: &str) {
        self.disks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(name);
    }
}
