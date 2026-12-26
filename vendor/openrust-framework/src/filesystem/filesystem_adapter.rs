use std::sync::{Arc, RwLock};
use std::{future::Future, io, path::PathBuf, time::SystemTime};

#[cfg(feature = "s3")]
use super::{AwsS3V3Adapter, TemporaryDownloadUrl};
#[cfg(feature = "s3")]
use aws_sdk_s3::operation::{
    get_object::builders::GetObjectFluentBuilder, put_object::builders::PutObjectFluentBuilder,
};
use tokio::io::{AsyncRead, AsyncReadExt as _};

use crate::http::{HeaderMap, Response, UploadedFile};

use super::{
    FilesystemError, FilesystemFuture, FilesystemReader, FilesystemResult, LocalFilesystemAdapter,
    TemporaryUploadUrl, TemporaryUploadUrlOptions, TemporaryUrlOptions, Visibility, WriteOptions,
    download::OpenedFile, is_staging_name,
};

type TemporaryUrlBuilder<Options, Output> = dyn for<'a> Fn(&'a str, SystemTime, Options) -> FilesystemFuture<'a, FilesystemResult<Output>>
    + Send
    + Sync;

/// Applies disk configuration and exposes filesystem operations.
pub struct FilesystemAdapter {
    driver: Driver,
    url: Option<String>,
    signed_route: Option<String>,
    nested_mounts: Option<Vec<String>>,
    temporary_url_builder: RwLock<Option<Arc<TemporaryUrlBuilder<TemporaryUrlOptions, String>>>>,
    temporary_upload_url_builder:
        RwLock<Option<Arc<TemporaryUrlBuilder<TemporaryUploadUrlOptions, TemporaryUploadUrl>>>>,
    throw: bool,
    report: bool,
}

enum Driver {
    Local(LocalFilesystemAdapter),
    #[cfg(feature = "s3")]
    S3(Box<AwsS3V3Adapter>),
    Custom(Arc<dyn crate::contracts::filesystem::Cloud>),
}

impl FilesystemAdapter {
    pub(super) fn local(
        local: LocalFilesystemAdapter,
        throw: bool,
        report: bool,
        url: Option<String>,
    ) -> Self {
        Self {
            driver: Driver::Local(local),
            url,
            signed_route: None,
            nested_mounts: None,
            temporary_url_builder: RwLock::default(),
            temporary_upload_url_builder: RwLock::default(),
            throw,
            report,
        }
    }

    #[cfg(feature = "s3")]
    pub(super) fn s3(
        driver: AwsS3V3Adapter,
        throw: bool,
        report: bool,
        url: Option<String>,
    ) -> Self {
        Self {
            driver: Driver::S3(Box::new(driver)),
            url,
            signed_route: None,
            nested_mounts: None,
            temporary_url_builder: RwLock::default(),
            temporary_upload_url_builder: RwLock::default(),
            throw,
            report,
        }
    }

    /// 用公开存储契约包装外部后端；路径校验与 throw／report 仍由此适配器执行。
    /// 不提供公开 URL 的后端可令 Cloud::url 返回 UnsupportedOperation。
    pub fn custom(
        driver: Arc<dyn crate::contracts::filesystem::Cloud>,
        throw: bool,
        report: bool,
        url: Option<String>,
    ) -> Self {
        Self {
            driver: Driver::Custom(driver),
            url,
            signed_route: None,
            nested_mounts: None,
            temporary_url_builder: RwLock::default(),
            temporary_upload_url_builder: RwLock::default(),
            throw,
            report,
        }
    }

    pub(super) fn mount_as(&mut self, name: &str, nested: Vec<String>) {
        self.serve_as(name);
        self.nested_mounts = Some(nested);
    }

    pub(super) fn check_served_path(&self, path: &str) -> FilesystemResult<()> {
        use crate::support::facades::Facade;
        let name = self
            .signed_route
            .as_deref()
            .and_then(|route| route.strip_prefix("storage."))
            .ok_or(FilesystemError::UnsupportedOperation)?;
        if let Some(mounts) = &self.nested_mounts {
            let path = normalize_path(path)?;
            if mounts.iter().any(|prefix| {
                path.strip_prefix(prefix)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            }) {
                return Err(FilesystemError::UnsupportedOperation);
            }
        }
        if !super::Storage::get_facade_root()?.owns_served_disk(name, self) {
            return Err(FilesystemError::UnsupportedOperation);
        }
        Ok(())
    }

    pub(super) fn serve_as(&mut self, name: &str) {
        if matches!(self.driver, Driver::Local(_)) {
            self.signed_route = Some(format!("storage.{name}"));
        }
    }

    fn is_s3(&self) -> bool {
        #[cfg(feature = "s3")]
        {
            matches!(self.driver, Driver::S3(_))
        }
        #[cfg(not(feature = "s3"))]
        {
            false
        }
    }

    pub fn provides_temporary_urls(&self) -> bool {
        self.signed_route.is_some()
            || matches!(&self.driver, Driver::Local(local) if local.temporary.is_some())
            || self.is_s3()
            || self
                .temporary_url_builder
                .read()
                .expect("temporary URL builder lock")
                .is_some()
    }

    pub fn provides_temporary_upload_urls(&self) -> bool {
        self.signed_route.is_some()
            || matches!(&self.driver, Driver::Local(local) if local.temporary.is_some())
            || self.is_s3()
            || self
                .temporary_upload_url_builder
                .read()
                .expect("temporary upload URL builder lock")
                .is_some()
    }

    /// Sets the download URL builder for a local disk. S3 uses its native signer.
    pub fn build_temporary_urls_using(
        &self,
        builder: impl for<'a> Fn(
            &'a str,
            SystemTime,
            TemporaryUrlOptions,
        ) -> FilesystemFuture<'a, FilesystemResult<String>>
        + Send
        + Sync
        + 'static,
    ) {
        *self
            .temporary_url_builder
            .write()
            .expect("temporary URL builder lock") = Some(Arc::new(builder));
    }

    /// Sets the upload URL builder for a local disk. S3 uses its native signer.
    pub fn build_temporary_upload_urls_using(
        &self,
        builder: impl for<'a> Fn(
            &'a str,
            SystemTime,
            TemporaryUploadUrlOptions,
        ) -> FilesystemFuture<'a, FilesystemResult<TemporaryUploadUrl>>
        + Send
        + Sync
        + 'static,
    ) {
        *self
            .temporary_upload_url_builder
            .write()
            .expect("temporary upload URL builder lock") = Some(Arc::new(builder));
    }

    pub async fn temporary_url(
        &self,
        path: &str,
        expiration: impl Into<crate::time::Moment>,
    ) -> FilesystemResult<String> {
        self.temporary_url_with(path, expiration, TemporaryUrlOptions::default())
            .await
    }

    pub async fn temporary_url_with(
        &self,
        path: &str,
        expiration: impl Into<crate::time::Moment>,
        options: TemporaryUrlOptions,
    ) -> FilesystemResult<String> {
        validate_path(path)?;
        let expiration = expiration.into().time();
        match &self.driver {
            Driver::Local(_) | Driver::Custom(_) => {
                let builder = self
                    .temporary_url_builder
                    .read()
                    .expect("temporary URL builder lock")
                    .clone();
                if let Some(builder) = builder {
                    return builder(path, expiration, options).await;
                }
                self.temporary_local_url(path, expiration, false)
            }
            #[cfg(feature = "s3")]
            Driver::S3(disk) => disk.temporary_url(path, expiration, options).await,
        }
    }

    pub async fn temporary_upload_url(
        &self,
        path: &str,
        expiration: impl Into<crate::time::Moment>,
    ) -> FilesystemResult<TemporaryUploadUrl> {
        self.temporary_upload_url_with(path, expiration, TemporaryUploadUrlOptions::default())
            .await
    }

    pub async fn temporary_upload_url_with(
        &self,
        path: &str,
        expiration: impl Into<crate::time::Moment>,
        options: TemporaryUploadUrlOptions,
    ) -> FilesystemResult<TemporaryUploadUrl> {
        validate_path(path)?;
        let expiration = expiration.into().time();
        match &self.driver {
            Driver::Local(_) | Driver::Custom(_) => {
                let builder = self
                    .temporary_upload_url_builder
                    .read()
                    .expect("temporary upload URL builder lock")
                    .clone();
                if let Some(builder) = builder {
                    return builder(path, expiration, options).await;
                }
                Ok(TemporaryUploadUrl {
                    url: self.temporary_local_url(path, expiration, true)?,
                    headers: HeaderMap::new(),
                })
            }
            #[cfg(feature = "s3")]
            Driver::S3(disk) => disk.temporary_upload_url(path, expiration, options).await,
        }
    }

    /// Presigns an S3 GET with SDK options. The disk supplies the bucket and key.
    #[cfg(feature = "s3")]
    pub async fn temporary_download_request(
        &self,
        path: &str,
        expiration: impl Into<crate::time::Moment>,
        configure: impl FnOnce(GetObjectFluentBuilder) -> GetObjectFluentBuilder + Send,
    ) -> FilesystemResult<TemporaryDownloadUrl> {
        validate_path(path)?;
        let expiration = expiration.into().time();
        match &self.driver {
            #[cfg(feature = "s3")]
            Driver::S3(disk) => {
                disk.temporary_download_request(path, expiration, configure)
                    .await
            }
            Driver::Local(_) | Driver::Custom(_) => Err(FilesystemError::UnsupportedOperation),
        }
    }

    /// Presigns an S3 PUT with SDK options. The disk supplies the bucket and key.
    #[cfg(feature = "s3")]
    pub async fn temporary_upload_request(
        &self,
        path: &str,
        expiration: impl Into<crate::time::Moment>,
        configure: impl FnOnce(PutObjectFluentBuilder) -> PutObjectFluentBuilder + Send,
    ) -> FilesystemResult<TemporaryUploadUrl> {
        validate_path(path)?;
        let expiration = expiration.into().time();
        match &self.driver {
            #[cfg(feature = "s3")]
            Driver::S3(disk) => {
                disk.temporary_upload_request(path, expiration, configure)
                    .await
            }
            Driver::Local(_) | Driver::Custom(_) => Err(FilesystemError::UnsupportedOperation),
        }
    }

    fn temporary_local_url(
        &self,
        path: &str,
        expiration: SystemTime,
        upload: bool,
    ) -> FilesystemResult<String> {
        use crate::{
            contracts::routing::UrlGenerator as _,
            routing::{RouteParameter, SignatureMode},
            support::facades::Url,
        };
        if self.signed_route.is_none()
            && matches!(&self.driver, Driver::Local(local) if local.temporary.is_some())
        {
            let expires = expiration
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_err(|_| FilesystemError::InvalidConfiguration)?
                .as_secs();
            let operation = if upload { "upload" } else { "download" };
            return Ok(format!(
                "{}?expires={expires}&operation={operation}",
                self.public_url(path)?
            ));
        }
        let name = self
            .signed_route
            .as_deref()
            .ok_or(FilesystemError::UnsupportedOperation)?;
        let name = if upload {
            format!("{name}.upload")
        } else {
            name.to_owned()
        };
        // 命名路由负责路径转义。预编码会让签名指向包含转义序列的另一个文件。
        let mut parameters = vec![RouteParameter::named("path", path)];
        self.check_served_path(path)?;
        if self.nested_mounts.is_some() {
            parameters.push(RouteParameter::named(
                "operation",
                if upload { "upload" } else { "download" },
            ));
        } else if upload {
            parameters.push(RouteParameter::named("upload", "1"));
        }
        let url = (|| {
            let urls = Url::generator()?;
            if self.nested_mounts.is_some() {
                return urls.temporary_signed_route(
                    &name,
                    expiration,
                    &parameters,
                    SignatureMode::Absolute,
                );
            }
            let relative = urls.temporary_signed_route(
                &name,
                expiration,
                &parameters,
                SignatureMode::Relative,
            )?;
            urls.to(&relative, &[], None)
        })()
        .map_err(
            |source: crate::routing::UrlError| FilesystemError::Backend {
                source: Box::new(source),
            },
        )?;
        Ok(url)
    }

    pub fn path(&self, path: &str) -> FilesystemResult<PathBuf> {
        validate_path(path)?;
        Ok(match &self.driver {
            Driver::Local(disk) => disk.root().join(path),
            #[cfg(feature = "s3")]
            Driver::S3(disk) => PathBuf::from(disk.key(path)),
            Driver::Custom(disk) => PathBuf::from(disk.path(path)?),
        })
    }

    #[cfg(feature = "image")]
    pub fn image(
        self: &Arc<Self>,
        path: impl Into<String>,
    ) -> crate::image::Result<crate::image::Image> {
        crate::image::ImageFacade::from_disk(self.clone(), path)
    }

    pub async fn get(&self, path: &str) -> FilesystemResult<Option<Vec<u8>>> {
        let Some(mut reader) = self.read_stream(path).await? else {
            return Ok(None);
        };
        let mut bytes = Vec::new();
        let result = reader.read_to_end(&mut bytes).await.map(|_| Some(bytes));
        self.or_default(result.map_err(FilesystemError::from))
    }

    pub(crate) async fn same_object(
        &self,
        path: &str,
        other: &Self,
        destination: &str,
    ) -> FilesystemResult<bool> {
        validate_path(path)?;
        validate_path(destination)?;
        match (&self.driver, &other.driver) {
            (Driver::Local(a), Driver::Local(b)) => {
                if a.root().join(path) == b.root().join(destination) {
                    return Ok(true);
                }
                let source = a.metadata(path.into()).await?;
                let target = match b.metadata(destination.into()).await {
                    Err(FilesystemError::NotFound) => return Ok(false),
                    result => result?,
                };
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    Ok(source.dev() == target.dev() && source.ino() == target.ino())
                }
                #[cfg(not(unix))]
                {
                    let _ = (source, target);
                    let from = tokio::fs::canonicalize(a.root().join(path)).await?;
                    let to = tokio::fs::canonicalize(b.root().join(destination)).await?;
                    Ok(from == to)
                }
            }
            #[cfg(feature = "s3")]
            (Driver::S3(a), Driver::S3(b)) => Ok(a.same_object(path, b, destination)),
            (Driver::Custom(a), Driver::Custom(b)) => Ok(Arc::ptr_eq(a, b) && path == destination),
            _ => Ok(false),
        }
    }

    pub(crate) async fn rename_local(
        &self,
        path: &str,
        other: &Self,
        destination: &str,
    ) -> FilesystemResult<bool> {
        let (Driver::Local(source), Driver::Local(target)) = (&self.driver, &other.driver) else {
            return Ok(false);
        };
        if source.root() != target.root() {
            return Ok(false);
        }
        source.rename(path.into(), destination.into()).await
    }

    #[cfg(feature = "s3")]
    pub(crate) async fn copy_from_disk(
        &self,
        source: &Self,
        path: &str,
        destination: &str,
    ) -> FilesystemResult<bool> {
        match (&self.driver, &source.driver) {
            #[cfg(feature = "s3")]
            (Driver::S3(target), Driver::S3(origin)) => {
                target.copy_from(origin, path, destination).await
            }
            _ => Ok(false),
        }
    }

    pub async fn copy(&self, from: &str, to: &str) -> FilesystemResult<bool> {
        let normalized_from = normalize_path(from)?;
        let from = normalized_from.as_ref();
        let normalized_to = normalize_path(to)?;
        let to = normalized_to.as_ref();
        if let Driver::Custom(disk) = &self.driver {
            return self.or_default(disk.copy(from, to).await);
        }
        #[cfg(feature = "s3")]
        if let Driver::S3(disk) = &self.driver {
            return self.or_default(disk.copy(from, to).await.map(|()| true));
        }
        let Some(mut reader) = self.read_stream(from).await? else {
            return Ok(false);
        };
        let visibility = match self.get_visibility(from).await {
            Ok(visibility) => visibility,
            #[cfg(windows)]
            // 无法把其他 Windows ACL 映射为可见性时，复制件仍须限制访问。
            Err(FilesystemError::UnsupportedOperation) => Visibility::Private,
            Err(error) => return Err(error),
        };
        self.write_stream_with_options(
            to,
            &mut reader,
            WriteOptions {
                visibility: Some(visibility),
            },
        )
        .await
    }

    pub async fn r#move(&self, from: &str, to: &str) -> FilesystemResult<bool> {
        let normalized_from = normalize_path(from)?;
        let from = normalized_from.as_ref();
        let normalized_to = normalize_path(to)?;
        let to = normalized_to.as_ref();
        if from == to {
            return self.exists(from).await;
        }
        if let Driver::Custom(disk) = &self.driver {
            return self.or_default(disk.r#move(from, to).await);
        }
        if self.copy(from, to).await? {
            self.delete(from).await
        } else {
            Ok(false)
        }
    }

    pub async fn append(&self, path: &str, data: &str, separator: &str) -> FilesystemResult<bool> {
        let exists = self.exists(path).await?;
        let mut bytes = self.get(path).await?.unwrap_or_default();
        if exists {
            bytes.extend_from_slice(separator.as_bytes());
        }
        bytes.extend_from_slice(data.as_bytes());
        self.put(path, bytes).await
    }

    pub async fn prepend(&self, path: &str, data: &str, separator: &str) -> FilesystemResult<bool> {
        let exists = self.exists(path).await?;
        let existing = self.get(path).await?.unwrap_or_default();
        let mut bytes = data.as_bytes().to_vec();
        if exists {
            bytes.extend_from_slice(separator.as_bytes());
        }
        bytes.extend_from_slice(&existing);
        self.put(path, bytes).await
    }

    pub async fn json(&self, path: &str) -> FilesystemResult<Option<serde_json::Value>> {
        Ok(self
            .get(path)
            .await?
            .and_then(|bytes| serde_json::from_slice(&bytes).ok()))
    }

    pub async fn size(&self, path: &str) -> FilesystemResult<u64> {
        let normalized_path = normalize_path(path)?;
        let path = normalized_path.as_ref();
        if let Driver::Custom(disk) = &self.driver {
            return disk.size(path).await;
        }
        let Driver::Local(disk) = &self.driver else {
            return Err(FilesystemError::UnsupportedOperation);
        };
        Ok(disk.metadata(path.into()).await?.len())
    }

    pub async fn last_modified(&self, path: &str) -> FilesystemResult<SystemTime> {
        let normalized_path = normalize_path(path)?;
        let path = normalized_path.as_ref();
        if let Driver::Custom(disk) = &self.driver {
            return disk.last_modified(path).await;
        }
        let Driver::Local(disk) = &self.driver else {
            return Err(FilesystemError::UnsupportedOperation);
        };
        Ok(disk.metadata(path.into()).await?.modified()?)
    }

    pub async fn mime_type(&self, path: &str) -> FilesystemResult<Option<String>> {
        let normalized_path = normalize_path(path)?;
        let path = normalized_path.as_ref();
        if let Driver::Custom(disk) = &self.driver {
            return self.or_default(disk.mime_type(path).await);
        }
        let Driver::Local(disk) = &self.driver else {
            return Err(FilesystemError::UnsupportedOperation);
        };
        self.or_default(disk.mime_type(path.into()).await.map(Some))
    }

    pub async fn checksum(&self, path: &str) -> FilesystemResult<Option<String>> {
        self.checksum_with::<md5::Md5>(path).await
    }

    pub async fn checksum_with<D: md5::Digest>(
        &self,
        path: &str,
    ) -> FilesystemResult<Option<String>> {
        let normalized_path = normalize_path(path)?;
        let path = normalized_path.as_ref();
        if matches!(self.driver, Driver::Custom(_)) {
            let Some(mut reader) = self.read_stream(path).await? else {
                return Ok(None);
            };
            let mut digest = D::new();
            let mut buffer = [0; 64 * 1024];
            loop {
                let count = match reader.read(&mut buffer).await {
                    Ok(count) => count,
                    Err(error) => return self.or_default(Err(error.into())),
                };
                if count == 0 {
                    break;
                }
                digest.update(&buffer[..count]);
            }
            use std::fmt::Write as _;
            let digest = digest.finalize();
            let mut hex = String::with_capacity(digest.len() * 2);
            for byte in digest {
                write!(hex, "{byte:02x}").expect("写入字符串");
            }
            return Ok(Some(hex));
        }
        let Driver::Local(disk) = &self.driver else {
            return Err(FilesystemError::UnsupportedOperation);
        };
        self.or_default(disk.checksum::<D>(path.into()).await.map(Some))
    }

    /// Builds an object URL using the disk configuration.
    pub(crate) fn public_url(&self, path: &str) -> FilesystemResult<String> {
        validate_path(path)?;
        if self.nested_mounts.is_some() {
            self.check_served_path(path)?;
        }
        #[cfg(feature = "s3")]
        if let Driver::S3(disk) = &self.driver {
            return disk.url(path, self.url.as_deref());
        }
        let Some(base) = self.url.as_deref().filter(|base| !base.is_empty()) else {
            return match &self.driver {
                Driver::Custom(disk) => disk.url(path),
                _ => Err(FilesystemError::UnsupportedOperation),
            };
        };
        let encoded = path
            .split('/')
            .map(crate::url::encode_segment)
            .collect::<Vec<_>>()
            .join("/");
        let url = format!("{}/{encoded}", base.trim_end_matches('/'));
        Ok(if base.starts_with('/') && self.nested_mounts.is_some() {
            // 挂载点是从站点根开始的完整路径，应用子目录已经包含在内。
            let root = crate::url::to("/");
            let origin = url::Url::parse(&root)
                .map_err(|_| FilesystemError::InvalidConfiguration)?
                .origin();
            format!("{}{url}", origin.ascii_serialization())
        } else if base.starts_with('/') {
            crate::url::to(&url)
        } else {
            url
        })
    }

    pub fn url(&self, path: &str) -> FilesystemResult<String> {
        if self.nested_mounts.is_some() {
            return self.public_url(path);
        }
        validate_path(path)?;
        match &self.driver {
            Driver::Local(_) => Ok(match self.url.as_deref() {
                Some(base) => format!("{}/{path}", base.trim_end_matches('/')),
                None => format!("/storage/{}", path.strip_prefix("public/").unwrap_or(path)),
            }),
            #[cfg(feature = "s3")]
            Driver::S3(disk) => disk.url(path, self.url.as_deref()),
            Driver::Custom(disk) => match self.url.as_deref() {
                Some(base) => Ok(format!("{}/{path}", base.trim_end_matches('/'))),
                None => disk.url(path),
            },
        }
    }

    /// Streams an attachment. The caller authorizes access before invoking this method.
    pub async fn download(
        &self,
        path: &str,
        name: Option<&str>,
        headers: HeaderMap,
    ) -> FilesystemResult<Response> {
        self.file_response(path, name, headers, "attachment").await
    }

    /// Streams a file with an inline disposition.
    pub async fn response(
        &self,
        path: &str,
        name: Option<&str>,
        headers: HeaderMap,
    ) -> FilesystemResult<Response> {
        self.file_response(path, name, headers, "inline").await
    }

    async fn file_response(
        &self,
        path: &str,
        name: Option<&str>,
        headers: HeaderMap,
        disposition: &str,
    ) -> FilesystemResult<Response> {
        let normalized_path = normalize_path(path)?;
        let path = normalized_path.as_ref();
        self.open_range(path, None)
            .await?
            .response(path, name, headers, disposition)
    }

    pub(crate) async fn file_metadata(
        &self,
        path: &str,
    ) -> FilesystemResult<crate::storage::Metadata> {
        validate_path(path)?;
        match &self.driver {
            Driver::Local(disk) => {
                let metadata = disk.metadata(path.into()).await?;
                Ok(crate::storage::Metadata {
                    size: metadata.len(),
                    content_type: mime_guess::from_path(path).first_raw().map(str::to_owned),
                    last_modified: metadata.modified().ok(),
                })
            }
            #[cfg(feature = "s3")]
            Driver::S3(disk) => disk.metadata(path).await,
            Driver::Custom(disk) => Ok(crate::storage::Metadata {
                size: disk.size(path).await?,
                content_type: match disk.mime_type(path).await {
                    Err(FilesystemError::UnsupportedOperation) => None,
                    result => result?,
                },
                last_modified: match disk.last_modified(path).await {
                    Err(FilesystemError::UnsupportedOperation) => None,
                    result => Some(result?),
                },
            }),
        }
    }

    pub(crate) async fn open_with_metadata(
        &self,
        path: &str,
        range: Option<&str>,
    ) -> FilesystemResult<OpenedFile> {
        let mut file = self.open_range(path, range).await?;
        if file.length.is_some() {
            return Ok(file);
        }
        let metadata = self.file_metadata(path).await?;
        file.length = Some(metadata.size);
        file.content_type = metadata.content_type;
        file.last_modified = metadata.last_modified;
        // 自定义流不要求实现 Seek，按需丢弃前缀并限制剩余长度。
        if let Some(Some(bytes)) =
            range.and_then(|value| crate::storage::single_range(value, metadata.size))
        {
            let mut prefix = (&mut file.reader).take(bytes.start);
            if tokio::io::copy(&mut prefix, &mut tokio::io::sink()).await? != bytes.start {
                return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof).into());
            }
            file.reader = Box::new(file.reader.take(bytes.end - bytes.start));
        }
        Ok(file)
    }

    pub(crate) async fn open_range(
        &self,
        path: &str,
        range: Option<&str>,
    ) -> FilesystemResult<OpenedFile> {
        validate_path(path)?;
        Ok(match &self.driver {
            Driver::Local(disk) => {
                use tokio::io::AsyncSeekExt as _;
                let mut reader = disk.read(path.into()).await?;
                let metadata = reader.metadata().await?;
                let length = metadata.len();
                let count =
                    match range.and_then(|value| crate::storage::single_range(value, length)) {
                        Some(Some(bytes)) => {
                            reader.seek(std::io::SeekFrom::Start(bytes.start)).await?;
                            bytes.end - bytes.start
                        }
                        Some(None) => 0,
                        None => length,
                    };
                OpenedFile {
                    last_modified: metadata.modified().ok(),
                    length: Some(length),
                    content_type: mime_guess::from_path(path).first_raw().map(str::to_owned),
                    reader: Box::new(reader.take(count)),
                }
            }
            #[cfg(feature = "s3")]
            Driver::S3(disk) => disk.open_range(path, range).await?,
            Driver::Custom(disk) => OpenedFile {
                last_modified: None,
                reader: super::custom_filesystem::reader(
                    disk.read_stream(path)
                        .await?
                        .ok_or(FilesystemError::NotFound)?,
                ),
                length: None,
                content_type: None,
            },
        })
    }

    pub async fn read_stream(&self, path: &str) -> FilesystemResult<Option<FilesystemReader>> {
        Ok(self
            .read_with_content_type(path)
            .await?
            .map(|(reader, _)| reader))
    }

    pub(crate) async fn read_with_content_type(
        &self,
        path: &str,
    ) -> FilesystemResult<Option<(FilesystemReader, Option<String>)>> {
        let result = self.open_strict(path).await;
        if matches!(result, Err(FilesystemError::InvalidPath)) {
            return result;
        }
        self.or_default(result)
    }

    pub(crate) async fn open_strict(
        &self,
        path: &str,
    ) -> FilesystemResult<Option<(FilesystemReader, Option<String>)>> {
        let normalized_path = normalize_path(path)?;
        let path = normalized_path.as_ref();
        let result = match &self.driver {
            Driver::Local(disk) => disk
                .read(path.into())
                .await
                .map(|reader| (Box::new(reader) as FilesystemReader, None)),
            #[cfg(feature = "s3")]
            Driver::S3(disk) => disk
                .open(path)
                .await
                .map(|file| (file.reader, file.content_type)),
            Driver::Custom(disk) => match disk.read_stream(path).await {
                Ok(Some(stream)) => Ok((super::custom_filesystem::reader(stream), None)),
                Ok(None) => return Ok(None),
                Err(error) => Err(error),
            },
        };
        result.map(Some)
    }

    pub async fn put(&self, path: &str, contents: impl AsRef<[u8]>) -> FilesystemResult<bool> {
        self.put_with_options(path, contents, WriteOptions::default())
            .await
    }

    pub async fn put_with_options(
        &self,
        path: &str,
        contents: impl AsRef<[u8]>,
        options: WriteOptions,
    ) -> FilesystemResult<bool> {
        self.write_stream_with_options(path, &mut contents.as_ref(), options)
            .await
    }

    /// 以随机名称保存上传文件，并返回磁盘相对路径。
    #[track_caller]
    pub fn put_file(
        &self,
        directory: &str,
        file: &UploadedFile,
    ) -> impl Future<Output = crate::Result<String>> + Send {
        let caller = std::panic::Location::caller();
        async move {
            let name = file
                .generated_store_name()
                .map_err(|error| crate::Error::from(error).at(caller))?;
            self.put_file_as(directory, file, &name)
                .await
                .map_err(|error| error.at(caller))
        }
    }

    /// 以指定名称保存上传文件，并返回规范化后的磁盘相对路径。
    #[track_caller]
    pub fn put_file_as(
        &self,
        directory: &str,
        file: &UploadedFile,
        name: &str,
    ) -> impl Future<Output = crate::Result<String>> + Send {
        let caller = std::panic::Location::caller();
        async move {
            let result = async {
                let directory = normalize_upload_path(directory, true)?;
                let name = normalize_upload_path(name, false)?;
                let path = if directory.is_empty() {
                    name
                } else {
                    format!("{directory}/{name}")
                };
                let mut reader = open_upload(file).await?;
                if !self
                    .write_stream_to_disk(&path, &mut reader, WriteOptions::default())
                    .await?
                {
                    return Err(io::Error::other("磁盘拒绝写入上传文件").into());
                }
                Ok(path)
            }
            .await;
            result.map_err(|error: FilesystemError| crate::Error::from(error).at(caller))
        }
    }

    /// 使用指定写入选项和磁盘错误策略保存上传文件。
    pub async fn put_file_with_options(
        &self,
        directory: &str,
        file: &UploadedFile,
        options: WriteOptions,
    ) -> FilesystemResult<Option<String>> {
        self.put_file_as_with_options(directory, file, file.hash_name()?, options)
            .await
    }

    /// 使用指定写入选项、文件名和磁盘错误策略保存上传文件。
    pub async fn put_file_as_with_options(
        &self,
        directory: &str,
        file: &UploadedFile,
        name: &str,
        options: WriteOptions,
    ) -> FilesystemResult<Option<String>> {
        let directory = directory.trim_matches('/');
        let path = if directory.is_empty() {
            name.to_owned()
        } else {
            format!("{directory}/{name}")
        };
        let mut reader = open_upload(file).await?;
        let stored = self
            .write_stream_with_options(&path, &mut reader, options)
            .await?;
        Ok(stored.then_some(path))
    }

    pub async fn write_stream(
        &self,
        path: &str,
        reader: &mut (impl AsyncRead + Unpin),
    ) -> FilesystemResult<bool> {
        self.write_stream_with_options(path, reader, WriteOptions::default())
            .await
    }

    pub async fn write_stream_with_options(
        &self,
        path: &str,
        reader: &mut (impl AsyncRead + Unpin),
        options: WriteOptions,
    ) -> FilesystemResult<bool> {
        let normalized_path = normalize_path(path)?;
        let result = self
            .write_stream_to_disk(normalized_path.as_ref(), reader, options)
            .await;
        self.or_default(result)
    }

    pub(crate) async fn write_stream_to_disk(
        &self,
        path: &str,
        reader: &mut (impl AsyncRead + Unpin),
        options: WriteOptions,
    ) -> FilesystemResult<bool> {
        let result = match &self.driver {
            Driver::Custom(disk) => {
                return super::custom_filesystem::write(disk.as_ref(), path, reader, options).await;
            }
            Driver::Local(disk) => disk.write(path.into(), reader, options.visibility).await,
            #[cfg(feature = "s3")]
            Driver::S3(disk) => disk.write(path, reader, options.visibility).await,
        };
        result.map(|()| true)
    }

    pub async fn exists(&self, path: &str) -> FilesystemResult<bool> {
        let normalized_path = normalize_path(path)?;
        let path = normalized_path.as_ref();
        match &self.driver {
            Driver::Local(disk) => disk.exists(path.into(), None).await,
            #[cfg(feature = "s3")]
            Driver::S3(disk) if disk.file_exists(path).await? => Ok(true),
            #[cfg(feature = "s3")]
            Driver::S3(disk) => disk.directory_exists(path).await,
            Driver::Custom(disk) => disk.exists(path).await,
        }
    }

    pub async fn missing(&self, path: &str) -> FilesystemResult<bool> {
        Ok(!self.exists(path).await?)
    }

    pub async fn file_exists(&self, path: &str) -> FilesystemResult<bool> {
        let normalized_path = normalize_path(path)?;
        let path = normalized_path.as_ref();
        match &self.driver {
            Driver::Local(disk) => disk.exists(path.into(), Some(false)).await,
            #[cfg(feature = "s3")]
            Driver::S3(disk) => disk.file_exists(path).await,
            Driver::Custom(disk) => disk.file_exists(path).await,
        }
    }

    pub async fn directory_exists(&self, path: &str) -> FilesystemResult<bool> {
        let normalized_path = normalize_path(path)?;
        let path = normalized_path.as_ref();
        match &self.driver {
            Driver::Local(disk) => disk.exists(path.into(), Some(true)).await,
            #[cfg(feature = "s3")]
            Driver::S3(disk) => disk.directory_exists(path).await,
            Driver::Custom(disk) => disk.directory_exists(path).await,
        }
    }

    pub async fn files(&self, directory: Option<&str>) -> FilesystemResult<Vec<String>> {
        self.list(directory, false, false).await
    }

    pub async fn all_files(&self, directory: Option<&str>) -> FilesystemResult<Vec<String>> {
        self.list(directory, true, false).await
    }

    pub async fn directories(&self, directory: Option<&str>) -> FilesystemResult<Vec<String>> {
        self.list(directory, false, true).await
    }

    pub async fn all_directories(&self, directory: Option<&str>) -> FilesystemResult<Vec<String>> {
        self.list(directory, true, true).await
    }

    pub(crate) fn entries<'a>(
        &'a self,
        path: &'a str,
        recursive: bool,
        directories: bool,
    ) -> crate::stream::BoxStream<'a, FilesystemResult<String>> {
        match &self.driver {
            #[cfg(feature = "s3")]
            Driver::S3(disk) => disk.entries(path, recursive, directories),
            Driver::Local(disk) => disk.entries(path.to_owned(), recursive, directories),
            Driver::Custom(disk) => disk.list_entries(path, recursive, directories),
        }
    }

    async fn list(
        &self,
        directory: Option<&str>,
        recursive: bool,
        directories: bool,
    ) -> FilesystemResult<Vec<String>> {
        let path = directory.unwrap_or_default();
        let normalized_path = if path.is_empty() {
            std::borrow::Cow::Borrowed(path)
        } else {
            normalize_path(path)?
        };
        let path = normalized_path.as_ref();
        match &self.driver {
            Driver::Local(disk) => disk.list(path.to_owned(), recursive, directories).await,
            #[cfg(feature = "s3")]
            Driver::S3(disk) => {
                use crate::stream::TryStreamExt as _;
                let mut entries: Vec<_> = disk
                    .entries(path, recursive, directories)
                    .try_collect()
                    .await?;
                entries.sort_unstable();
                Ok(entries)
            }
            Driver::Custom(disk) if directories => disk.directories(Some(path), recursive).await,
            Driver::Custom(disk) => disk.files(Some(path), recursive).await,
        }
    }

    pub async fn make_directory(&self, path: &str) -> FilesystemResult<bool> {
        let normalized_path = normalize_path(path)?;
        let path = normalized_path.as_ref();
        if let Driver::Custom(disk) = &self.driver {
            return self.or_default(disk.make_directory(path).await);
        }
        #[cfg(feature = "s3")]
        if let Driver::S3(disk) = &self.driver {
            return self.or_default(disk.make_directory(path).await.map(|()| true));
        }
        let Driver::Local(disk) = &self.driver else {
            return Err(FilesystemError::UnsupportedOperation);
        };
        self.or_default(disk.make_directory(path.into()).await.map(|()| true))
    }

    pub async fn delete_directory(&self, path: &str) -> FilesystemResult<bool> {
        let normalized_path = normalize_path(path)?;
        let path = normalized_path.as_ref();
        if let Driver::Custom(disk) = &self.driver {
            return self.or_default(disk.delete_directory(path).await);
        }
        #[cfg(feature = "s3")]
        if let Driver::S3(disk) = &self.driver {
            return self.or_default(disk.delete_directory(path).await.map(|()| true));
        }
        let Driver::Local(disk) = &self.driver else {
            return Err(FilesystemError::UnsupportedOperation);
        };
        self.or_default(disk.delete_directory(path.into()).await.map(|()| true))
    }

    pub async fn delete(&self, path: &str) -> FilesystemResult<bool> {
        let normalized_path = normalize_path(path)?;
        let path = normalized_path.as_ref();
        if let Driver::Custom(disk) = &self.driver {
            return self.or_default(disk.delete(&[path]).await);
        }
        let result = match &self.driver {
            Driver::Custom(_) => unreachable!("自定义驱动已处理"),
            Driver::Local(disk) => disk.delete(path.into()).await,
            #[cfg(feature = "s3")]
            Driver::S3(disk) => disk.delete(path).await,
        };
        self.or_default(result.map(|()| true))
    }

    pub async fn get_visibility(&self, path: &str) -> FilesystemResult<Visibility> {
        let normalized_path = normalize_path(path)?;
        let path = normalized_path.as_ref();
        match &self.driver {
            Driver::Local(disk) => disk.get_visibility(path.into()).await,
            #[cfg(feature = "s3")]
            Driver::S3(disk) => disk.get_visibility(path).await,
            Driver::Custom(disk) => disk.get_visibility(path).await,
        }
    }

    pub async fn set_visibility(
        &self,
        path: &str,
        visibility: Visibility,
    ) -> FilesystemResult<bool> {
        let normalized_path = normalize_path(path)?;
        let path = normalized_path.as_ref();
        if let Driver::Custom(disk) = &self.driver {
            return self.or_default(disk.set_visibility(path, visibility).await);
        }
        let result = match &self.driver {
            Driver::Custom(_) => unreachable!("自定义驱动已处理"),
            Driver::Local(disk) => disk.set_visibility(path.into(), visibility).await,
            #[cfg(feature = "s3")]
            Driver::S3(disk) => disk.set_visibility(path, visibility).await,
        };
        self.or_default(result.map(|()| true))
    }

    fn or_default<T: Default>(&self, result: FilesystemResult<T>) -> FilesystemResult<T> {
        match result {
            Err(error) if !self.throw => {
                if self.report {
                    let _ = crate::log::Log::error(&error.to_string(), &Default::default());
                }
                Ok(T::default())
            }
            result => result,
        }
    }
}

async fn open_upload(file: &UploadedFile) -> FilesystemResult<FilesystemReader> {
    match file.staged_path() {
        Some(path) => Ok(Box::new(tokio::fs::File::open(path).await?)),
        None => Ok(Box::new(io::Cursor::new(file.get()))),
    }
}

fn normalize_upload_path(path: &str, allow_empty: bool) -> FilesystemResult<String> {
    if path.starts_with('/') {
        return Err(FilesystemError::InvalidPath);
    }
    let normalized = path
        .split('/')
        .filter(|part| !matches!(*part, "" | "."))
        .collect::<Vec<_>>()
        .join("/");
    if !allow_empty || !normalized.is_empty() {
        validate_path(&normalized)?;
    }
    Ok(normalized)
}

// 重复的中间分隔符按磁盘相对路径归一化；其余路径保护仍由统一校验执行。
pub(super) fn normalize_path(path: &str) -> FilesystemResult<std::borrow::Cow<'_, str>> {
    let normalized = if path.contains("//") && !path.starts_with('/') && !path.ends_with('/') {
        std::borrow::Cow::Owned(
            path.split('/')
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join("/"),
        )
    } else {
        std::borrow::Cow::Borrowed(path)
    };
    validate_path(&normalized)?;
    Ok(normalized)
}

pub(super) fn validate_path(path: &str) -> FilesystemResult<()> {
    if path.is_empty()
        || path.starts_with('/')
        || path.ends_with('/')
        || path.contains(['\\', ':'])
        || path.chars().any(char::is_control)
        || path
            .split('/')
            .any(|part| matches!(part, "." | "..") || is_staging_name(part))
    {
        return Err(FilesystemError::InvalidPath);
    }
    Ok(())
}
