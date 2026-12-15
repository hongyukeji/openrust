use std::{collections::BTreeMap, path::PathBuf};

use super::{__serialize_section, ConfigError, Environment, Value};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize)]
pub struct Filesystems {
    pub default: String,
    pub disks: BTreeMap<String, DiskConfig>,
}

impl Default for Filesystems {
    fn default() -> Self {
        let mut config = Self {
            default: "local".into(),
            disks: BTreeMap::new(),
        };
        config
            .add_disk(
                "local",
                LocalDisk::new("storage/app/private").mount("/storage/private/local"),
            )
            .add_disk(
                "public",
                LocalDisk::new("storage/app/public")
                    .mount("/storage")
                    .public(),
            );
        config
    }
}

impl Filesystems {
    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        let mut config = Self {
            default: env.get_utf8("FILESYSTEM_DISK")?.unwrap_or("local").into(),
            ..Self::default()
        };
        config.add_disk("s3", S3Disk::from_env(env)?);
        config.add_managed_disks(env)?;
        Ok(config)
    }

    pub fn add_disk(&mut self, name: impl Into<String>, disk: impl Into<DiskConfig>) -> &mut Self {
        self.disks.insert(name.into(), disk.into());
        self
    }

    pub fn into_value(self) -> Result<Value, ConfigError> {
        __serialize_section("filesystems", self)
    }

    pub fn add_managed_disks(&mut self, env: &Environment) -> Result<(), ConfigError> {
        const KEY: &str = "MANAGED_CLOUD_DISK_CONFIG";
        let Some(raw) = env.get_utf8(KEY)?.filter(|s| !s.trim().is_empty()) else {
            return Ok(());
        };
        let disks: Vec<ManagedDisk> =
            serde_json::from_str(raw).map_err(|_| ConfigError::InvalidType {
                key: KEY.into(),
                expected: "托管存储配置数组",
            })?;
        for disk in disks {
            if disk.is_default {
                self.default.clone_from(&disk.disk);
            }
            let mut config = ManagedCloudDisk::new(
                disk.bucket,
                disk.endpoint,
                disk.access_key_id,
                disk.access_key_secret,
            );
            if let Some(region) = disk.region {
                config.region = region;
            }
            config.public_url = disk.url.filter(|url| !url.is_empty());
            self.add_disk(disk.disk, config);
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct ManagedDisk {
    disk: String,
    bucket: String,
    endpoint: String,
    access_key_id: String,
    access_key_secret: String,
    url: Option<String>,
    region: Option<String>,
    #[serde(default)]
    is_default: bool,
}

#[derive(Clone, Serialize)]
#[serde(tag = "driver", rename_all = "lowercase")]
pub enum DiskConfig {
    Local(LocalDisk),
    S3(S3Disk),
    #[serde(rename = "managed_cloud")]
    ManagedCloud(ManagedCloudDisk),
    #[serde(rename = "read_through")]
    ReadThrough(ReadThroughDisk),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Promotion {
    Disabled,
    #[default]
    BestEffort,
    Required,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReadThroughDisk {
    pub primary: String,
    pub fallback: String,
    #[serde(default)]
    pub promotion: Promotion,
}

impl ReadThroughDisk {
    pub fn new(primary: impl Into<String>, fallback: impl Into<String>) -> Self {
        Self {
            primary: primary.into(),
            fallback: fallback.into(),
            promotion: Promotion::BestEffort,
        }
    }

    pub fn without_promotion(mut self) -> Self {
        self.promotion = Promotion::Disabled;
        self
    }

    pub fn throw_on_promotion_failure(mut self) -> Self {
        self.promotion = Promotion::Required;
        self
    }
}

impl From<ReadThroughDisk> for DiskConfig {
    fn from(value: ReadThroughDisk) -> Self {
        Self::ReadThrough(value)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct LocalDisk {
    pub root: PathBuf,
    pub mount: Option<String>,
    pub public: bool,
}

impl LocalDisk {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            mount: None,
            public: false,
        }
    }

    pub fn mount(mut self, mount: impl Into<String>) -> Self {
        self.mount = Some(mount.into());
        self
    }

    pub fn public(mut self) -> Self {
        self.public = true;
        self
    }
}

impl From<LocalDisk> for DiskConfig {
    fn from(value: LocalDisk) -> Self {
        Self::Local(value)
    }
}

#[derive(Clone, Serialize)]
pub struct S3Credentials {
    #[serde(rename = "key")]
    pub access_key: String,
    #[serde(rename = "secret")]
    pub secret_key: String,
    #[serde(rename = "token")]
    pub session_token: Option<String>,
}

#[derive(Clone, Serialize)]
#[must_use]
pub struct ManagedCloudDisk {
    pub bucket: String,
    pub endpoint: String,
    pub region: String,
    #[serde(flatten)]
    pub credentials: S3Credentials,
    #[serde(rename = "url")]
    pub public_url: Option<String>,
}

impl ManagedCloudDisk {
    pub fn new(
        bucket: impl Into<String>,
        endpoint: impl Into<String>,
        access_key: impl Into<String>,
        secret_key: impl Into<String>,
    ) -> Self {
        Self {
            bucket: bucket.into(),
            endpoint: endpoint.into(),
            region: "auto".into(),
            credentials: S3Credentials {
                access_key: access_key.into(),
                secret_key: secret_key.into(),
                session_token: None,
            },
            public_url: None,
        }
    }

    pub fn public_url(mut self, url: impl Into<String>) -> Self {
        self.public_url = Some(url.into());
        self
    }
}

impl From<ManagedCloudDisk> for DiskConfig {
    fn from(value: ManagedCloudDisk) -> Self {
        Self::ManagedCloud(value)
    }
}

#[derive(Clone, Serialize)]
pub struct S3Disk {
    pub bucket: String,
    pub region: String,
    pub endpoint: Option<String>,
    #[serde(rename = "use_path_style_endpoint")]
    pub path_style: bool,
    #[serde(flatten)]
    pub credentials: Option<S3Credentials>,
    #[serde(rename = "url")]
    pub public_url: Option<String>,
}

impl S3Disk {
    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        let optional = |name: &str| -> Result<Option<String>, ConfigError> {
            Ok(env
                .get_utf8(name)?
                .filter(|v| !v.is_empty())
                .map(str::to_owned))
        };
        let mut disk = Self::new(
            optional("AWS_BUCKET")?.unwrap_or_default(),
            optional("AWS_DEFAULT_REGION")?.unwrap_or_else(|| "us-east-1".into()),
        );
        disk.endpoint = optional("AWS_ENDPOINT")?;
        disk.public_url = optional("AWS_URL")?;
        disk.path_style = match optional("AWS_USE_PATH_STYLE_ENDPOINT")?.as_deref() {
            None | Some("false" | "0") => false,
            Some("true" | "1") => true,
            _ => {
                return Err(ConfigError::InvalidType {
                    key: "AWS_USE_PATH_STYLE_ENDPOINT".into(),
                    expected: "布尔值",
                });
            }
        };
        if let (Some(access_key), Some(secret_key)) = (
            optional("AWS_ACCESS_KEY_ID")?,
            optional("AWS_SECRET_ACCESS_KEY")?,
        ) {
            disk.credentials = Some(S3Credentials {
                access_key,
                secret_key,
                session_token: optional("AWS_SESSION_TOKEN")?,
            });
        }
        Ok(disk)
    }

    pub fn new(bucket: impl Into<String>, region: impl Into<String>) -> Self {
        Self {
            bucket: bucket.into(),
            region: region.into(),
            endpoint: None,
            path_style: false,
            credentials: None,
            public_url: None,
        }
    }

    pub fn endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = Some(endpoint.into());
        self
    }

    pub fn path_style(mut self) -> Self {
        self.path_style = true;
        self
    }

    pub fn credentials(
        mut self,
        access_key: impl Into<String>,
        secret_key: impl Into<String>,
    ) -> Self {
        self.credentials = Some(S3Credentials {
            access_key: access_key.into(),
            secret_key: secret_key.into(),
            session_token: None,
        });
        self
    }

    pub fn public_url(mut self, url: impl Into<String>) -> Self {
        self.public_url = Some(url.into());
        self
    }
}

impl From<S3Disk> for DiskConfig {
    fn from(value: S3Disk) -> Self {
        Self::S3(value)
    }
}
