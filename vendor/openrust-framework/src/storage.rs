mod response;
mod testing;
pub(crate) use response::single_range;
pub use response::{FileResponse, download, response};
pub use testing::{FakeDisk, fake};

use std::{fmt, sync::Arc, time::SystemTime};

use crate::stream::{BoxStream, Stream, StreamExt};
pub use bytes::Bytes;
use serde::de::DeserializeOwned;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio_util::io::{ReaderStream, StreamReader};

pub type EntryStream = BoxStream<'static, Result<String>>;
pub type ByteStream = BoxStream<'static, Result<Bytes>>;

// 完整读取也用于跨盘移动和回填，不能把提前结束的流视为成功。
fn checked_stream(mut source: ByteStream, mut remaining: u64) -> ByteStream {
    Box::pin(async_stream::try_stream! {
        while let Some(chunk) = source.next().await {
            let chunk = chunk?;
            remaining = remaining.checked_sub(chunk.len() as u64).ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, "存储文件超过声明长度")
            })?;
            if !chunk.is_empty() {
                yield chunk;
            }
        }
        if remaining != 0 {
            Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "存储文件提前结束",
            ))?;
        }
    })
}

#[derive(Clone, Debug)]
pub struct Metadata {
    pub size: u64,
    pub content_type: Option<String>,
    pub last_modified: Option<SystemTime>,
}

#[non_exhaustive]
pub struct ReadFile {
    pub metadata: Metadata,
    pub stream: ByteStream,
}

impl fmt::Debug for ReadFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReadFile")
            .field("metadata", &self.metadata)
            .finish_non_exhaustive()
    }
}

use crate::{
    Error, Result,
    config::filesystems::{DiskConfig, Filesystems, Promotion, ReadThroughDisk},
    container::Inject,
    contracts::container::Container as _,
    filesystem::{FilesystemAdapter, FilesystemError, FilesystemManager},
    http::{HeaderMap, Method, UploadedFile},
    time::Moment,
};

#[derive(Clone, Debug)]
pub struct SignedRequest {
    pub url: String,
    pub method: Method,
    pub headers: HeaderMap,
}

#[derive(Clone)]
pub struct Disk(Arc<FilesystemAdapter>, Option<Arc<ReadThrough>>);

struct ReadThrough {
    temporary_directory: std::path::PathBuf,
    primary: Disk,
    fallback: Disk,
    promotion: Promotion,
}

#[derive(Debug)]
pub struct InvalidPath {
    path: String,
    reason: &'static str,
}

impl InvalidPath {
    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn reason(&self) -> &str {
        self.reason
    }
}

impl fmt::Display for InvalidPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.reason)
    }
}

impl std::error::Error for InvalidPath {}

fn normalize(path: &str, allow_root: bool) -> Result<String> {
    let invalid = |reason| {
        Error::new(
            500,
            InvalidPath {
                path: path.into(),
                reason,
            },
        )
    };
    if path.starts_with('/') || path.contains(['\\', ':']) || path.chars().any(char::is_control) {
        return Err(invalid(
            "存储路径必须为相对路径，且不能包含反斜杠、冒号或控制字符",
        ));
    }
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => continue,
            ".." => return Err(invalid("存储路径不能引用父目录")),
            name if crate::filesystem::is_staging_name(name) => {
                return Err(invalid("存储路径不能使用暂存文件前缀"));
            }
            name => parts.push(name),
        }
    }
    if parts.is_empty() && !allow_root {
        return Err(invalid("必须指定非空存储路径"));
    }
    Ok(parts.join("/"))
}

pub struct StorageManager(Arc<FilesystemManager>);

impl StorageManager {
    /// 从配置快照创建独立管理器；本地盘的相对根目录以 base_path 为准。
    pub fn new(config: &Filesystems, base_path: &std::path::Path) -> Self {
        // 逐盘转换，让无法编码的路径仅在解析对应磁盘时报告配置错误。
        let disks: serde_json::Map<String, serde_json::Value> = config
            .disks
            .iter()
            .map(|(name, disk)| (name.clone(), serde_json::to_value(disk).unwrap_or_default()))
            .collect();
        let section = serde_json::json!({ "default": config.default, "disks": disks });
        let repository = crate::config::Repository::new([("filesystems".into(), section)].into());
        Self(Arc::new(FilesystemManager::new(
            Arc::new(repository),
            base_path.to_owned(),
        )))
    }

    pub(crate) fn from_manager(manager: Arc<FilesystemManager>) -> Self {
        Self(manager)
    }

    pub fn disk(&self, name: &str) -> Result<Disk> {
        self.resolve(name, &mut Vec::new())
    }

    fn resolve(&self, name: &str, stack: &mut Vec<String>) -> Result<Disk> {
        if name.is_empty() {
            return Err(FilesystemError::UnknownDisk { name: name.into() }.into());
        }
        if let Some(fake) = self.0.resolve_fake(name) {
            return Ok(Disk(fake, None));
        }
        if stack.iter().any(|ancestor| ancestor == name) {
            return Err(crate::fail("读穿盘配置存在循环引用"));
        }
        let Some(config) = self.0.read_through_config(name)? else {
            return Ok(Disk(self.0.disk(Some(name))?, None));
        };
        stack.push(name.to_owned());
        let result = self.read_through(&config, stack);
        stack.pop();
        result
    }

    fn read_through(&self, config: &ReadThroughDisk, stack: &mut Vec<String>) -> Result<Disk> {
        let primary = self.resolve(&config.primary, stack)?;
        let fallback = self.resolve(&config.fallback, stack)?;
        Ok(Disk(
            primary.0.clone(),
            Some(Arc::new(ReadThrough {
                temporary_directory: self.0.temporary_directory(),
                primary,
                fallback,
                promotion: config.promotion,
            })),
        ))
    }

    pub fn default_disk(&self) -> Result<Disk> {
        self.disk(&self.0.get_default_driver()?)
    }

    pub fn build(&self, config: impl Into<DiskConfig>) -> Result<Disk> {
        let config = config.into();
        match &config {
            DiskConfig::ManagedCloud(_) => {}
            DiskConfig::ReadThrough(config) => return self.read_through(config, &mut Vec::new()),
            DiskConfig::Local(local) => {
                // 临时盘不会注册挂载路由，不能将它映射到其他盘的公开地址。
                if local.mount.is_some() {
                    return Err(FilesystemError::UnsupportedOperation.into());
                }
            }
            DiskConfig::S3(s3) => {
                if let Some(base) = &s3.public_url {
                    let url =
                        url::Url::parse(base).map_err(|_| FilesystemError::InvalidConfiguration)?;
                    if !matches!(url.scheme(), "http" | "https")
                        || url.host_str().is_none()
                        || !url.username().is_empty()
                        || url.password().is_some()
                        || url.query().is_some()
                        || url.fragment().is_some()
                    {
                        return Err(FilesystemError::InvalidConfiguration.into());
                    }
                }
            }
        }
        let mut options = serde_json::to_value(config)?;
        options["throw"] = true.into();
        Ok(Disk(self.0.build_from_config(options)?, None))
    }
}

#[track_caller]
pub fn manager() -> Inject<StorageManager> {
    crate::support::facades::current_container()
        .expect("storage::manager 需要活动的应用作用域")
        .make::<StorageManager>()
        .expect("存储管理器未注册")
        .into()
}

pub fn build(config: impl Into<DiskConfig>) -> Result<Disk> {
    manager().build(config)
}

pub fn disk(name: &str) -> Result<Disk> {
    manager().disk(name)
}

pub fn default_disk() -> Result<Disk> {
    manager().default_disk()
}

#[derive(Debug)]
pub struct NotFound {
    path: String,
}

impl NotFound {
    pub fn path(&self) -> &str {
        &self.path
    }
}

impl fmt::Display for NotFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("存储文件不存在")
    }
}

impl std::error::Error for NotFound {}

#[derive(Debug)]
pub struct TooLarge {
    limit: u64,
}

impl TooLarge {
    pub const fn limit(&self) -> u64 {
        self.limit
    }
}

impl fmt::Display for TooLarge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "文件超过 {} 字节的读取上限", self.limit)
    }
}

impl std::error::Error for TooLarge {}

pub trait Contents {
    fn into_bytes(self) -> Bytes;
}

macro_rules! owned_contents {
    ($($ty:ty),*) => {$(
        impl Contents for $ty {
            fn into_bytes(self) -> Bytes {
                Bytes::from(self)
            }
        }
    )*};
}

owned_contents!(Bytes, String, Vec<u8>, Box<[u8]>);

impl<T: AsRef<[u8]> + ?Sized> Contents for &T {
    fn into_bytes(self) -> Bytes {
        Bytes::copy_from_slice(self.as_ref())
    }
}

impl Disk {
    pub async fn put_file(&self, directory: &str, file: &UploadedFile) -> Result<String> {
        let name = file.generated_store_name()?;
        self.put_file_as(directory, file, &name).await
    }

    pub async fn put_file_as(
        &self,
        directory: &str,
        file: &UploadedFile,
        name: &str,
    ) -> Result<String> {
        let directory = normalize(directory, true)?;
        let name = normalize(name, false)?;
        self.0.put_file_as(&directory, file, &name).await
    }

    pub async fn url(&self, path: &str) -> Result<String> {
        let path = normalize(path, false)?;
        Ok(self.read_store(&path).await?.public_url(&path)?)
    }

    pub fn temporary_url(
        &self,
        path: &str,
        expiration: impl Into<Moment>,
    ) -> impl Future<Output = Result<String>> + Send {
        let expiration = expiration.into().time();
        async move {
            let path = normalize(path, false)?;
            Ok(self
                .read_store(&path)
                .await?
                .temporary_url(&path, expiration)
                .await?)
        }
    }

    async fn read_store(&self, path: &str) -> Result<&FilesystemAdapter> {
        let mut disk = self;
        while let Some(pair) = &disk.1 {
            disk = if pair.primary.exists(path).await? {
                &pair.primary
            } else {
                &pair.fallback
            };
        }
        Ok(&disk.0)
    }

    async fn deletes_target(&self, path: &str, destination: &Disk, target: &str) -> Result<bool> {
        let mut pending = vec![self];
        while let Some(disk) = pending.pop() {
            if let Some(pair) = &disk.1 {
                pending.extend([&pair.primary, &pair.fallback]);
            } else {
                match disk.0.same_object(path, &destination.0, target).await {
                    Ok(true) => return Ok(true),
                    Ok(false) | Err(FilesystemError::NotFound) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
        Ok(false)
    }

    pub fn temporary_upload_url(
        &self,
        path: &str,
        expiration: impl Into<Moment>,
    ) -> impl Future<Output = Result<SignedRequest>> + Send {
        let expiration = expiration.into().time();
        async move {
            let request = self
                .0
                .temporary_upload_url(&normalize(path, false)?, expiration)
                .await?;
            Ok(SignedRequest {
                url: request.url,
                method: Method::PUT,
                headers: request.headers,
            })
        }
    }

    pub async fn copy(&self, path: &str, destination: &str) -> Result<()> {
        if let Some(pair) = &self.1 {
            if pair.primary.exists(path).await? {
                return Box::pin(pair.primary.copy(path, destination)).await;
            }
            // 从备用盘直接复制至目标，避免按读取策略回填原路径。
            return pair
                .fallback
                .copy_to_disk_as(&pair.primary, path, destination)
                .await;
        }
        self.copy_to_disk_as(self, path, destination).await
    }

    pub async fn move_to(&self, path: &str, destination: &str) -> Result<()> {
        if let Some(pair) = &self.1 {
            let path = normalize(path, false)?;
            let target = normalize(destination, false)?;
            if self.deletes_target(&path, &pair.primary, &target).await? {
                return Err(Error::new(
                    500,
                    InvalidPath {
                        path: target,
                        reason: "源文件和目标文件不能是同一对象",
                    },
                ));
            }
            if pair.primary.exists(&path).await? {
                Box::pin(pair.primary.move_to(&path, &target)).await?;
            } else {
                pair.fallback
                    .copy_to_disk_as(&pair.primary, &path, &target)
                    .await?;
            }
            if pair.fallback.exists(&path).await? {
                pair.fallback.delete(&path).await?;
            }
            return Ok(());
        }
        self.move_to_disk_as(self, path, destination).await
    }

    pub async fn copy_to_disk(&self, destination: &Disk, path: &str) -> Result<()> {
        self.copy_to_disk_as(destination, path, path).await
    }

    pub async fn move_to_disk(&self, destination: &Disk, path: &str) -> Result<()> {
        self.move_to_disk_as(destination, path, path).await
    }

    pub async fn copy_to_disk_as(
        &self,
        destination: &Disk,
        path: &str,
        destination_path: &str,
    ) -> Result<()> {
        self.transfer(destination, path, destination_path, false)
            .await
    }

    pub async fn move_to_disk_as(
        &self,
        destination: &Disk,
        path: &str,
        destination_path: &str,
    ) -> Result<()> {
        self.transfer(destination, path, destination_path, true)
            .await
    }

    async fn transfer(
        &self,
        destination: &Disk,
        path: &str,
        destination_path: &str,
        remove: bool,
    ) -> Result<()> {
        let path = normalize(path, false)?;
        let target = normalize(destination_path, false)?;
        let source_error = |error| match error {
            FilesystemError::NotFound => Error::new(500, NotFound { path: path.clone() }),
            other => Error::from(other),
        };
        if self
            .read_store(&path)
            .await?
            .same_object(&path, &destination.0, &target)
            .await
            .map_err(source_error)?
            || (remove
                && self.1.is_some()
                && self.deletes_target(&path, destination, &target).await?)
        {
            return Err(Error::new(
                500,
                InvalidPath {
                    path: target,
                    reason: "源文件和目标文件不能是同一对象",
                },
            ));
        }
        if remove
            && self.1.is_none()
            && self
                .0
                .rename_local(&path, &destination.0, &target)
                .await
                .map_err(source_error)?
        {
            return Ok(());
        }
        #[cfg(feature = "s3")]
        let copied = self.1.is_none()
            && destination
                .0
                .copy_from_disk(&self.0, &path, &target)
                .await
                .map_err(source_error)?;
        #[cfg(not(feature = "s3"))]
        let copied = false;
        if !copied {
            let file = self.read_stream(&path).await?;
            destination.write_stream(&target, file.stream).await?;
        }
        if remove {
            self.delete(&path).await?;
        }
        Ok(())
    }

    pub async fn read_stream(&self, path: &str) -> Result<ReadFile> {
        self.read_range(path, None, None).await
    }

    async fn read_range(
        &self,
        path: &str,
        range: Option<&str>,
        limit: Option<u64>,
    ) -> Result<ReadFile> {
        let path = normalize(path, false)?;
        if let Some(pair) = &self.1 {
            match Box::pin(pair.primary.read_range(&path, range, limit)).await {
                Err(error) if error.is::<NotFound>() => {}
                result => return result,
            }
            if pair.promotion == Promotion::Disabled {
                return Box::pin(pair.fallback.read_range(&path, range, limit)).await;
            }
            // 分段请求也必须回填完整文件。暂存后复查主盘，优先返回并发写入的新内容。
            let mut file = Box::pin(pair.fallback.read_range(&path, None, limit)).await?;
            let directory = pair.temporary_directory.clone();
            let temp = tokio::task::spawn_blocking(move || {
                std::fs::create_dir_all(&directory)?;
                tempfile::tempfile_in(directory)
            })
            .await??;
            let mut spool = tokio::fs::File::from_std(temp);
            while let Some(chunk) = file.stream.next().await {
                spool.write_all(&chunk?).await?;
            }
            spool.flush().await?;
            match Box::pin(pair.primary.read_range(&path, range, limit)).await {
                Err(error) if error.is::<NotFound>() => {}
                result => return result,
            }
            spool.rewind().await?;
            let upload = ReaderStream::new(spool.try_clone().await?);
            if let Err(error) = pair.primary.write_stream(&path, upload).await {
                if pair.promotion == Promotion::Required {
                    return Err(error);
                }
                crate::report(error);
            }
            let start = range
                .and_then(|value| single_range(value, file.metadata.size))
                .flatten()
                .map_or(0, |range| range.start);
            spool.seek(std::io::SeekFrom::Start(start)).await?;
            file.stream = ReaderStream::new(spool)
                .map(|chunk| chunk.map_err(Error::from))
                .boxed();
            return Ok(file);
        }
        let file = match self.0.open_with_metadata(&path, range).await {
            Err(FilesystemError::NotFound) => return Err(Error::new(500, NotFound { path })),
            other => other?,
        };
        let size = file.length.ok_or(FilesystemError::UnsupportedOperation)?;
        if let Some(limit) = limit
            && size > limit
        {
            return Err(Error::new(500, TooLarge { limit }));
        }
        let metadata = Metadata {
            size,
            content_type: file.content_type,
            last_modified: file.last_modified,
        };
        let stream = ReaderStream::new(file.reader)
            .map(|chunk| chunk.map_err(Error::from))
            .boxed();
        let stream = if range.is_none() {
            checked_stream(stream, size)
        } else {
            stream
        };
        Ok(ReadFile { metadata, stream })
    }

    pub async fn metadata(&self, path: &str) -> Result<Metadata> {
        let path = normalize(path, false)?;
        if let Some(pair) = &self.1 {
            return match Box::pin(pair.primary.metadata(&path)).await {
                Err(error) if error.is::<NotFound>() => {
                    Box::pin(pair.fallback.metadata(&path)).await
                }
                result => result,
            };
        }
        match self.0.file_metadata(&path).await {
            Err(FilesystemError::NotFound) => Err(Error::new(500, NotFound { path })),
            other => Ok(other?),
        }
    }

    pub async fn size(&self, path: &str) -> Result<u64> {
        Ok(self.metadata(path).await?.size)
    }

    pub async fn last_modified(&self, path: &str) -> Result<Option<SystemTime>> {
        Ok(self.metadata(path).await?.last_modified)
    }

    pub async fn mime_type(&self, path: &str) -> Result<Option<String>> {
        Ok(self.metadata(path).await?.content_type)
    }

    pub async fn write_stream<S, E>(&self, path: &str, stream: S) -> Result<()>
    where
        S: Stream<Item = Result<Bytes, E>> + Send + 'static,
        E: Into<Error> + 'static,
    {
        let path = normalize(path, false)?;
        let mut source_error: Option<Error> = None;
        let mut reader = StreamReader::new(Box::pin(stream.map(|chunk| {
            chunk.map_err(|error| {
                source_error = Some(error.into());
                std::io::Error::other("存储输入流读取失败")
            })
        })));
        let result = self
            .0
            .write_stream_to_disk(&path, &mut reader, Default::default())
            .await;
        drop(reader);
        if let Some(error) = source_error {
            return Err(error);
        }
        if !result? {
            return Err(crate::fail("存储文件写入失败"));
        }
        Ok(())
    }

    pub fn put(
        &self,
        path: &str,
        contents: impl Contents,
    ) -> impl Future<Output = Result<()>> + Send {
        let bytes = contents.into_bytes();
        async move {
            if !self.0.put(&normalize(path, false)?, bytes).await? {
                return Err(crate::fail("存储文件写入失败"));
            }
            Ok(())
        }
    }

    pub async fn get(&self, path: &str) -> Result<Bytes> {
        self.get_with_limit(path, 8 * 1024 * 1024).await
    }

    pub async fn get_with_limit(&self, path: &str, limit: u64) -> Result<Bytes> {
        if self.1.is_some() {
            let mut file = self.read_range(path, None, Some(limit)).await?;
            let mut bytes = Vec::new();
            while let Some(chunk) = file.stream.next().await {
                let chunk = chunk?;
                if chunk.len() as u64 > limit - bytes.len() as u64 {
                    return Err(Error::new(500, TooLarge { limit }));
                }
                bytes.extend_from_slice(&chunk);
            }
            return Ok(bytes.into());
        }
        let path = normalize(path, false)?;
        let reader = match self.0.open_strict(&path).await {
            Ok(Some((reader, _))) => reader,
            Ok(None) | Err(FilesystemError::NotFound) => {
                return Err(Error::new(500, NotFound { path }));
            }
            Err(error) => return Err(error.into()),
        };
        // 多读一个字节以区分恰好达到上限和实际超限，不依赖预先查询的大小。
        let mut bytes = Vec::new();
        reader
            .take(limit.saturating_add(1))
            .read_to_end(&mut bytes)
            .await?;
        if bytes.len() as u64 > limit {
            return Err(Error::new(500, TooLarge { limit }));
        }
        Ok(bytes.into())
    }

    pub async fn json<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        Ok(serde_json::from_slice(&self.get(path).await?)?)
    }

    pub async fn exists(&self, path: &str) -> Result<bool> {
        if let Some(pair) = &self.1 {
            return Ok(Box::pin(pair.primary.exists(path)).await?
                || Box::pin(pair.fallback.exists(path)).await?);
        }
        Ok(self.0.file_exists(&normalize(path, false)?).await?)
    }

    pub async fn missing(&self, path: &str) -> Result<bool> {
        Ok(!self.exists(path).await?)
    }

    pub async fn directory_exists(&self, path: &str) -> Result<bool> {
        if let Some(pair) = &self.1 {
            return Ok(Box::pin(pair.primary.directory_exists(path)).await?
                || Box::pin(pair.fallback.directory_exists(path)).await?);
        }
        Ok(self.0.directory_exists(&normalize(path, false)?).await?)
    }

    pub async fn make_directory(&self, path: &str) -> Result<()> {
        if !self.0.make_directory(&normalize(path, false)?).await? {
            return Err(crate::fail("创建存储目录失败"));
        }
        Ok(())
    }

    pub async fn delete_directory(&self, path: &str) -> Result<()> {
        if let Some(pair) = &self.1 {
            if pair.fallback.directory_exists(path).await? {
                Box::pin(pair.fallback.delete_directory(path)).await?;
            }
            return Box::pin(pair.primary.delete_directory(path)).await;
        }
        if !self.0.delete_directory(&normalize(path, false)?).await? {
            return Err(crate::fail("删除存储目录失败"));
        }
        Ok(())
    }

    pub async fn delete(&self, path: &str) -> Result<()> {
        if let Some(pair) = &self.1 {
            if pair.fallback.exists(path).await? {
                Box::pin(pair.fallback.delete(path)).await?;
            }
            return Box::pin(pair.primary.delete(path)).await;
        }
        if !self.0.delete(&normalize(path, false)?).await? {
            return Err(crate::fail("删除存储文件失败"));
        }
        Ok(())
    }
}

macro_rules! listing {
    ($($name:ident($recursive:literal, $directories:literal)),*) => {$(
        impl Disk {
            pub fn $name(&self, path: &str) -> EntryStream {
                let disk = self.0.clone();
                let path = normalize(path, true);
                Box::pin(async_stream::try_stream! {
                    let path = path?;
                    let mut entries = disk.entries(&path, $recursive, $directories);
                    while let Some(entry) = entries.next().await {
                        yield entry?;
                    }
                })
            }
        }

        pub fn $name(path: &str) -> Result<EntryStream> {
            Ok(default_disk()?.$name(path))
        }
    )*};
}

listing!(
    files(false, false),
    all_files(true, false),
    directories(false, true),
    all_directories(true, true)
);

pub async fn directory_exists(path: &str) -> Result<bool> {
    default_disk()?.directory_exists(path).await
}

pub async fn make_directory(path: &str) -> Result<()> {
    default_disk()?.make_directory(path).await
}

pub async fn delete_directory(path: &str) -> Result<()> {
    default_disk()?.delete_directory(path).await
}

pub async fn put_file(directory: &str, file: &UploadedFile) -> Result<String> {
    default_disk()?.put_file(directory, file).await
}

pub async fn put_file_as(directory: &str, file: &UploadedFile, name: &str) -> Result<String> {
    default_disk()?.put_file_as(directory, file, name).await
}

pub async fn url(path: &str) -> Result<String> {
    default_disk()?.url(path).await
}

pub async fn temporary_url(path: &str, expiration: impl Into<Moment>) -> Result<String> {
    default_disk()?.temporary_url(path, expiration).await
}

pub async fn temporary_upload_url(
    path: &str,
    expiration: impl Into<Moment>,
) -> Result<SignedRequest> {
    default_disk()?.temporary_upload_url(path, expiration).await
}

pub async fn copy(path: &str, destination: &str) -> Result<()> {
    default_disk()?.copy(path, destination).await
}

pub async fn move_to(path: &str, destination: &str) -> Result<()> {
    default_disk()?.move_to(path, destination).await
}

pub async fn delete(path: &str) -> Result<()> {
    default_disk()?.delete(path).await
}

pub async fn put(path: &str, contents: impl Contents) -> Result<()> {
    default_disk()?.put(path, contents).await
}

pub async fn get(path: &str) -> Result<Bytes> {
    default_disk()?.get(path).await
}

pub async fn read_stream(path: &str) -> Result<ReadFile> {
    default_disk()?.read_stream(path).await
}

pub async fn write_stream<S, E>(path: &str, stream: S) -> Result<()>
where
    S: Stream<Item = Result<Bytes, E>> + Send + 'static,
    E: Into<Error> + 'static,
{
    default_disk()?.write_stream(path, stream).await
}

pub async fn metadata(path: &str) -> Result<Metadata> {
    default_disk()?.metadata(path).await
}

pub async fn size(path: &str) -> Result<u64> {
    default_disk()?.size(path).await
}

pub async fn last_modified(path: &str) -> Result<Option<SystemTime>> {
    default_disk()?.last_modified(path).await
}

pub async fn mime_type(path: &str) -> Result<Option<String>> {
    default_disk()?.mime_type(path).await
}

pub async fn get_with_limit(path: &str, limit: u64) -> Result<Bytes> {
    default_disk()?.get_with_limit(path, limit).await
}

pub async fn json<T: DeserializeOwned>(path: &str) -> Result<T> {
    default_disk()?.json(path).await
}

pub async fn exists(path: &str) -> Result<bool> {
    default_disk()?.exists(path).await
}

pub async fn missing(path: &str) -> Result<bool> {
    default_disk()?.missing(path).await
}
