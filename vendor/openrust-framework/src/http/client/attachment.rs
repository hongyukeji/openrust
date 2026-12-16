use std::{
    fmt, io,
    path::{Path, PathBuf},
};

use axum::body::Bytes;

use super::{Error, Part};

/// 可由请求加载的文件附件。
#[derive(Clone)]
#[must_use = "附件需附加到请求使用"]
pub struct Attachment {
    file_name: String,
    mime: Option<String>,
    source: Source,
}

#[derive(Clone)]
enum Source {
    Data(Bytes),
    Path(PathBuf),
}

impl Attachment {
    /// 使用磁盘文件。相对路径在发送时按应用根目录解析。
    pub fn from_path(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref();
        Self {
            file_name: path
                .file_name()
                .map_or_else(|| "file".into(), |name| name.to_string_lossy().into_owned()),
            mime: None,
            source: Source::Path(path.to_owned()),
        }
    }

    /// 使用内存字节和指定的客户端文件名。
    pub fn from_data(contents: impl Into<Bytes>, file_name: impl Into<String>) -> Self {
        Self {
            file_name: file_name.into(),
            mime: None,
            source: Source::Data(contents.into()),
        }
    }

    /// 以 1024 字节为单位生成零填充文件，可测试上传大小。
    #[track_caller]
    pub fn fake(file_name: impl Into<String>, kilobytes: usize) -> Self {
        let size = kilobytes.checked_mul(1024).expect("测试附件大小超出范围");
        Self::from_data(vec![0; size], file_name)
    }

    /// 生成指定尺寸的 PNG，可测试媒体类型和图片尺寸规则。
    #[track_caller]
    pub fn fake_image(file_name: impl Into<String>, width: u32, height: u32) -> Self {
        let file_name = file_name.into();
        assert!(
            Path::new(&file_name)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png")),
            "生成的测试图片使用 PNG 格式，文件名需以 .png 结尾"
        );
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        let size = u64::from(width) * u64::from(height);
        let size = usize::try_from(size)
            .ok()
            .and_then(|n| n.checked_mul(4))
            .expect("测试图片大小超出范围");
        encoder
            .write_header()
            .expect("无法创建测试 PNG 图片")
            .write_image_data(&vec![0; size])
            .expect("无法编码测试 PNG 图片");
        Self::from_data(bytes, file_name)
    }

    pub fn named(mut self, file_name: impl Into<String>) -> Self {
        self.file_name = file_name.into();
        self
    }

    pub fn mime(mut self, mime: impl Into<String>) -> Self {
        self.mime = Some(mime.into());
        self
    }

    pub(super) async fn snapshot(
        &self,
        name: String,
        base: &Path,
    ) -> Result<super::SentFile, Error> {
        let contents = match &self.source {
            Source::Data(bytes) => bytes.clone(),
            Source::Path(path) => {
                let path = base.join(path);
                check_file(&path).await?;
                tokio::fs::read(path)
                    .await
                    .map_err(Error::Attachment)?
                    .into()
            }
        };
        Ok(super::SentFile {
            name,
            file_name: self.file_name.clone(),
            content_type: self.mime.clone().unwrap_or_else(|| {
                mime_guess::from_path(&self.file_name)
                    .first_or_octet_stream()
                    .to_string()
            }),
            contents,
        })
    }

    pub(super) async fn outgoing_part(self, base: &Path) -> Result<Part, Error> {
        if self.file_name.chars().any(char::is_control) {
            return Err(Error::InvalidRequest);
        }
        let mime = self.mime.unwrap_or_else(|| {
            mime_guess::from_path(&self.file_name)
                .first_or_octet_stream()
                .to_string()
        });
        let (body, length) = match self.source {
            Source::Data(bytes) => {
                let length = bytes.len() as u64;
                (reqwest::Body::from(bytes), length)
            }
            Source::Path(path) => file_body(&base.join(path)).await?,
        };
        Part::stream_with_length(body, length)
            .file_name(self.file_name)
            .mime_str(&mime)
            .map_err(|_| Error::InvalidRequest)
    }

    pub(crate) async fn buffered_part(self, base_path: &Path) -> Result<Part, Error> {
        if self.file_name.chars().any(char::is_control) {
            return Err(Error::InvalidRequest);
        }
        let contents = match self.source {
            Source::Data(bytes) => bytes,
            Source::Path(path) => {
                let path = base_path.join(path);
                let metadata = tokio::fs::metadata(&path)
                    .await
                    .map_err(Error::Attachment)?;
                if !metadata.is_file() {
                    return Err(Error::Attachment(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "HTTP 附件必须是常规文件",
                    )));
                }
                Bytes::from(tokio::fs::read(path).await.map_err(Error::Attachment)?)
            }
        };
        let mime = self.mime.as_deref().map_or_else(
            || {
                mime_guess::from_path(&self.file_name)
                    .first_or_octet_stream()
                    .essence_str()
                    .to_owned()
            },
            str::to_owned,
        );
        let length = contents.len() as u64;
        Part::stream_with_length(contents, length)
            .file_name(self.file_name)
            .mime_str(&mime)
            .map_err(|_| Error::InvalidRequest)
    }
}

async fn check_file(path: &Path) -> Result<(), Error> {
    if !tokio::fs::metadata(path)
        .await
        .map_err(Error::Attachment)?
        .is_file()
    {
        return Err(Error::Attachment(io::Error::new(
            io::ErrorKind::InvalidInput,
            "HTTP 附件必须是常规文件",
        )));
    }
    Ok(())
}

pub(super) async fn file_body(path: &Path) -> Result<(reqwest::Body, u64), Error> {
    check_file(path).await?;
    let file = tokio::fs::File::open(path)
        .await
        .map_err(Error::Attachment)?;
    let length = file.metadata().await.map_err(Error::Attachment)?.len();
    Ok((reqwest::Body::from_seekable_file(file, length), length))
}

impl fmt::Debug for Attachment {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Attachment")
            .field("file_name", &self.file_name)
            .field("mime", &self.mime)
            .finish_non_exhaustive()
    }
}
