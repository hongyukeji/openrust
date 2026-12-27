use std::{
    fmt, io,
    path::{Path, PathBuf},
};

use axum::body::Bytes;

use super::super::UploadedFile;
use super::{Error, InvalidRequest, Part};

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
    Upload(UploadedFile),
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

    pub(super) async fn outgoing_part(
        &self,
        base: &Path,
        record_as: Option<String>,
    ) -> Result<(Part, Option<super::SentFile>), Error> {
        if self.file_name.chars().any(char::is_control) {
            return Err(Error::InvalidRequest);
        }
        let mime = self.content_type();
        let path = match &self.source {
            Source::Path(path) => Some(base.join(path)),
            Source::Upload(file) => file.staged_path().map(Path::to_path_buf),
            Source::Data(_) => None,
        };
        let (body, length, recorded) = match (path, record_as) {
            (Some(path), None) => {
                let (body, length) = file_body(&path).await?;
                (body, length, None)
            }
            (_, record_as) => {
                let contents = self.source.read(base).await?;
                let length = contents.len() as u64;
                let recorded = record_as.map(|name| super::SentFile {
                    name,
                    file_name: self.file_name.clone(),
                    content_type: mime.clone(),
                    contents: contents.clone(),
                });
                (reqwest::Body::from(contents), length, recorded)
            }
        };
        let part = Part::stream_with_length(body, length)
            .file_name(self.file_name.clone())
            .mime_str(&mime)
            .map_err(|error| {
                Error::Invalid(InvalidRequest::new("HTTP 附件的媒体类型无效").with_source(error))
            })?;
        Ok((part, recorded))
    }

    pub(crate) async fn buffered_part(self, base_path: &Path) -> Result<Part, Error> {
        if self.file_name.chars().any(char::is_control) {
            return Err(Error::InvalidRequest);
        }
        let contents = self.source.read(base_path).await?;
        let mime = self.content_type();
        let length = contents.len() as u64;
        Part::stream_with_length(contents, length)
            .file_name(self.file_name)
            .mime_str(&mime)
            .map_err(|_| Error::InvalidRequest)
    }

    fn content_type(&self) -> String {
        self.mime.clone().unwrap_or_else(|| {
            mime_guess::from_path(&self.file_name)
                .first_or_octet_stream()
                .essence_str()
                .to_owned()
        })
    }
}

impl From<&UploadedFile> for Attachment {
    fn from(file: &UploadedFile) -> Self {
        Self {
            file_name: file.client_name().to_owned(),
            mime: file.content_type().map(str::to_owned),
            source: Source::Upload(file.clone()),
        }
    }
}

impl Source {
    async fn read(&self, base: &Path) -> Result<Bytes, Error> {
        match self {
            Self::Data(bytes) => Ok(bytes.clone()),
            Self::Path(path) => read_file(&base.join(path)).await,
            Self::Upload(file) => match file.staged_path() {
                Some(path) => read_file(path).await,
                None => Ok(file.get()),
            },
        }
    }
}

pub(super) async fn read_file(path: &Path) -> Result<Bytes, Error> {
    check_file(path).await?;
    Ok(tokio::fs::read(path)
        .await
        .map_err(Error::Attachment)?
        .into())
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
