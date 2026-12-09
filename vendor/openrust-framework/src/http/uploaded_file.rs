use std::{
    fmt,
    future::{Future, IntoFuture},
    io::{self, Write as _},
    path::Path,
    pin::Pin,
    sync::{Arc, OnceLock},
};

use axum::body::Bytes;
use indexmap::IndexMap;

use crate::filesystem::{FilesystemError, FilesystemResult, Storage, Visibility, WriteOptions};

/// A file field, a keyed group of uploads, or a missing member in a wildcard result.
#[derive(Clone, Debug)]
pub enum UploadedFileValue {
    File(UploadedFile),
    Files(IndexMap<String, Self>),
    Null,
}

/// A received upload with untrusted client metadata and bounded file content.
#[derive(Clone)]
pub struct UploadedFile {
    path: String,
    media_type: Option<String>,
    content: Bytes,
    metadata: Arc<UploadMetadata>,
}

#[derive(Default)]
struct UploadMetadata {
    detected_type: OnceLock<Option<(&'static str, &'static str)>>,
    signature: OnceLock<Option<(&'static str, &'static str)>>,
    hash_name: OnceLock<String>,
    temporary: UploadTemporary,
}

enum UploadTemporary {
    Lazy(tokio::sync::OnceCell<tempfile::TempPath>),
    Staged(tempfile::TempPath),
}

impl Default for UploadTemporary {
    fn default() -> Self {
        Self::Lazy(tokio::sync::OnceCell::new())
    }
}

impl fmt::Debug for UploadedFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("UploadedFile")
            .field("path", &self.path)
            .field("media_type", &self.media_type)
            .field("size", &self.content.len())
            .finish_non_exhaustive()
    }
}

impl UploadedFile {
    pub(crate) fn detect_type(content: &[u8]) -> Option<(&'static str, &'static str)> {
        detect_type(content)
    }

    /// 从已限制大小的字节构造上传对象，名称和媒体类型仍按客户端元数据处理。
    pub fn from_bytes(path: String, media_type: Option<String>, content: Bytes) -> Self {
        Self {
            path,
            media_type,
            content,
            metadata: Arc::default(),
        }
    }

    pub(super) fn from_temporary(
        path: String,
        media_type: Option<String>,
        content: Bytes,
        temporary: tempfile::TempPath,
    ) -> Self {
        Self {
            path,
            media_type,
            content,
            metadata: Arc::new(UploadMetadata {
                temporary: UploadTemporary::Staged(temporary),
                ..Default::default()
            }),
        }
    }

    /// 浏览器提供的文件名，只应作为显示信息。
    pub fn client_name(&self) -> &str {
        self.path.rsplit(['/', '\\']).next().unwrap_or_default()
    }

    /// 浏览器提供的文件扩展名。
    pub fn client_extension(&self) -> Option<&str> {
        std::path::Path::new(self.client_name())
            .extension()
            .and_then(std::ffi::OsStr::to_str)
    }

    pub fn get_client_original_name(&self) -> &str {
        self.client_name()
    }

    /// The original client path, which may include directories.
    pub fn get_client_original_path(&self) -> &str {
        &self.path
    }

    /// 浏览器声明的媒体类型。
    pub fn client_content_type(&self) -> Option<&str> {
        self.media_type.as_deref()
    }

    pub fn get_client_mime_type(&self) -> Option<&str> {
        self.client_content_type()
    }

    /// 上传内容的字节数。
    pub fn size(&self) -> u64 {
        self.content.len() as u64
    }

    /// 读取本次上传的完整字节。multipart 上传从暂存文件读取并返回读取错误。
    pub async fn bytes(&self) -> io::Result<Vec<u8>> {
        match self.staged_path() {
            Some(path) => tokio::fs::read(path).await,
            None => Ok(self.content.to_vec()),
        }
    }

    pub(crate) fn staged_path(&self) -> Option<&Path> {
        match &self.metadata.temporary {
            UploadTemporary::Staged(path) => Some(path.as_ref()),
            UploadTemporary::Lazy(_) => None,
        }
    }

    /// 为需要路径的文件处理库准备受管暂存文件。
    ///
    /// 克隆复用同一文件，最后一个上传对象释放后删除暂存文件。
    /// 路径仅供读取，不应移动暂存文件。
    pub async fn path(&self) -> io::Result<&Path> {
        let path = match &self.metadata.temporary {
            UploadTemporary::Staged(path) => path,
            UploadTemporary::Lazy(temporary) => {
                temporary
                    .get_or_try_init(|| async {
                        let content = self.content.clone();
                        tokio::task::spawn_blocking(move || -> io::Result<tempfile::TempPath> {
                            let mut file = tempfile::NamedTempFile::new()?;
                            file.write_all(&content)?;
                            Ok(file.into_temp_path())
                        })
                        .await
                        .map_err(io::Error::other)?
                    })
                    .await?
            }
        };
        Ok(path.as_ref())
    }

    pub fn get_size(&self) -> usize {
        self.content.len()
    }

    pub fn get(&self) -> Bytes {
        self.content.clone()
    }

    /// 根据内容签名识别媒体类型。
    pub fn content_type(&self) -> Option<&'static str> {
        self.signature_type().map(|(_, media)| media)
    }

    /// 根据内容签名识别扩展名。
    pub fn extension(&self) -> Option<&'static str> {
        self.signature_type().map(|(extension, _)| extension)
    }

    pub(crate) fn detected_type(&self) -> Option<(&'static str, &'static str)> {
        *self.metadata.detected_type.get_or_init(|| {
            self.signature_type()
                .or_else(|| detect_text_type(&self.content))
        })
    }

    pub(crate) fn signature_type(&self) -> Option<(&'static str, &'static str)> {
        *self.metadata.signature.get_or_init(|| {
            detect_signature(&self.content[..self.content.len().min(SIGNATURE_BYTES)])
        })
    }

    /// Returns the same server-generated basename for this upload and its clones.
    pub fn hash_name(&self) -> FilesystemResult<&str> {
        if let Some(name) = self.metadata.hash_name.get() {
            return Ok(name);
        }
        let mut name = random_name()?;
        if let Some((extension, _)) = self.detected_type()
            && !extension.is_empty()
        {
            name.push('.');
            name.push_str(extension);
        }
        Ok(self.metadata.hash_name.get_or_init(|| name))
    }

    /// 将上传保存到默认磁盘，返回生成的磁盘相对路径。
    #[track_caller]
    pub fn store(&self, directory: impl Into<String>) -> PendingStore<'_> {
        PendingStore {
            file: self,
            directory: directory.into(),
            name: None,
            disk: None,
            caller: std::panic::Location::caller(),
        }
    }

    /// 将上传保存到默认磁盘，使用指定的文件名。
    #[track_caller]
    pub fn store_as(
        &self,
        directory: impl Into<String>,
        name: impl Into<String>,
    ) -> PendingStore<'_> {
        PendingStore {
            name: Some(name.into()),
            ..self.store(directory)
        }
    }

    pub async fn store_publicly(
        &self,
        directory: &str,
        disk: Option<&str>,
    ) -> FilesystemResult<Option<String>> {
        self.store_publicly_as(directory, self.hash_name()?, disk)
            .await
    }

    pub async fn store_publicly_as(
        &self,
        directory: &str,
        name: &str,
        disk: Option<&str>,
    ) -> FilesystemResult<Option<String>> {
        Storage::disk(disk)?
            .put_file_as(
                directory,
                self,
                name,
                WriteOptions {
                    visibility: Some(Visibility::Public),
                },
            )
            .await
    }
}

/// 等待写入磁盘的上传文件。在等待结果时才会写入。
#[derive(Debug)]
#[must_use = "等待存储结果后才会写入上传文件"]
pub struct PendingStore<'a> {
    file: &'a UploadedFile,
    directory: String,
    name: Option<String>,
    disk: Option<String>,
    caller: &'static std::panic::Location<'static>,
}

impl PendingStore<'_> {
    /// 选择具名磁盘。
    pub fn disk(mut self, name: impl Into<String>) -> Self {
        self.disk = Some(name.into());
        self
    }
}

impl<'a> IntoFuture for PendingStore<'a> {
    type Output = crate::Result<String>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let result = async {
                let disk = Storage::disk(self.disk.as_deref())?;
                let name = match self.name {
                    Some(name) => name,
                    None => {
                        let mut name = random_name()?;
                        if let Some(extension) = self.file.extension() {
                            name.push('.');
                            name.push_str(extension);
                        }
                        name
                    }
                };
                let stored = disk
                    .put_file_as(&self.directory, self.file, &name, WriteOptions::default())
                    .await?;
                stored.ok_or_else(|| FilesystemError::from(io::Error::other("磁盘未写入上传文件")))
            }
            .await;
            result.map_err(|error| crate::Error::from(error).at(self.caller))
        })
    }
}

pub(crate) const UPLOAD_NEWTYPE: &str = "$uploaded_file";

std::thread_local! {
    static DECODING_UPLOAD: std::cell::Cell<Option<UploadedFile>> = const { std::cell::Cell::new(None) };
}

struct UploadScope(Option<UploadedFile>);

impl Drop for UploadScope {
    fn drop(&mut self) {
        DECODING_UPLOAD.set(self.0.take());
    }
}

pub(crate) fn with_decoding_file<T>(file: UploadedFile, decode: impl FnOnce() -> T) -> T {
    let _scope = UploadScope(DECODING_UPLOAD.replace(Some(file)));
    decode()
}

impl<'de> serde::Deserialize<'de> for UploadedFile {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;

        impl serde::de::Visitor<'_> for Visitor {
            type Value = UploadedFile;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("上传文件")
            }

            fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                DECODING_UPLOAD
                    .take()
                    .ok_or_else(|| E::custom("需要上传文件"))
            }
        }

        deserializer.deserialize_newtype_struct(UPLOAD_NEWTYPE, Visitor)
    }
}

fn detect_type(content: &[u8]) -> Option<(&'static str, &'static str)> {
    detect_signature(content).or_else(|| detect_text_type(content))
}

const SIGNATURE_BYTES: usize = 8192;

fn detect_signature(content: &[u8]) -> Option<(&'static str, &'static str)> {
    infer::get(content).map(|kind| (kind.extension(), kind.mime_type()))
}

fn detect_text_type(content: &[u8]) -> Option<(&'static str, &'static str)> {
    if content.is_empty() {
        return Some(("", "application/x-empty"));
    }
    let first = content
        .iter()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace());
    if matches!(first, Some(b'{' | b'['))
        && serde_json::from_slice::<serde::de::IgnoredAny>(content).is_ok()
    {
        return Some(("json", "application/json"));
    }
    let utf16 = content
        .strip_prefix(b"\xff\xfe")
        .map(|text| (text, true))
        .or_else(|| content.strip_prefix(b"\xfe\xff").map(|text| (text, false)));
    if let Some((bytes, little_endian)) = utf16 {
        let (units, remainder) = bytes.as_chunks::<2>();
        let text = units.iter().map(|unit| {
            if little_endian {
                u16::from_le_bytes(*unit)
            } else {
                u16::from_be_bytes(*unit)
            }
        });
        return (remainder.is_empty()
            && char::decode_utf16(text).all(|character| character.is_ok_and(printable)))
        .then_some(("txt", "text/plain"));
    }
    let text = std::str::from_utf8(content).ok()?;
    text.chars().all(printable).then_some(("txt", "text/plain"))
}

fn printable(character: char) -> bool {
    !character.is_control() || matches!(character, '\t' | '\n' | '\r' | '\u{c}')
}

pub(crate) fn random_name() -> FilesystemResult<String> {
    const ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let mut output = String::with_capacity(40);
    while output.len() < 40 {
        let mut bytes = [0_u8; 40];
        aws_lc_rs::rand::fill(&mut bytes).map_err(|source| FilesystemError::Backend {
            source: Box::new(source),
        })?;
        for byte in bytes
            .into_iter()
            .filter(|byte| *byte < 248)
            .take(40 - output.len())
        {
            output.push(char::from(ALPHABET[usize::from(byte % 62)]));
        }
    }
    Ok(output)
}
