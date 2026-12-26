use std::path::{Path, PathBuf};

use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt as _;
use url::Url;

use crate::{
    http::UploadedFile,
    mail::{MailResult, MessageDraft, composition},
    support::facades::{App, Http, Storage},
};

use super::Attachment;
use crate::mail::message::AttachmentSlot;

const LIMIT: usize = 25 * 1024 * 1024;

fn too_large() -> crate::mail::MailError {
    composition(crate::queue::delivery::Refused(
        "邮件附件总大小不能超过 25 MiB".into(),
    ))
}

impl MessageDraft {
    pub(in crate::mail) fn remaining_bytes(&self) -> MailResult<usize> {
        let mut ids = std::collections::HashSet::new();
        for id in self
            .inline_attachments
            .iter()
            .map(|part| part.content_id.as_str())
            .chain(
                self.attachment_sources
                    .iter()
                    .filter_map(AttachmentSource::content_id),
            )
        {
            if !crate::mail::inline_attachment::valid_id(id) || !ids.insert(id) {
                return Err(composition("邮件内嵌附件的内容 ID 无效或重复"));
            }
        }
        for source in &self.attachment_sources {
            source.validate_url()?;
        }
        self.attachments
            .iter()
            .chain(
                self.inline_attachments
                    .iter()
                    .map(|inline| &inline.attachment),
            )
            .map(|attachment| attachment.bytes.len())
            .chain(
                self.attachment_sources
                    .iter()
                    .filter_map(|source| match &source.source {
                        Source::Data(bytes) => Some(bytes.len()),
                        _ => None,
                    }),
            )
            .try_fold(LIMIT, |left, size| {
                left.checked_sub(size).ok_or_else(too_large)
            })
    }

    pub(in crate::mail) async fn resolve_sources(
        &mut self,
        download_urls: bool,
    ) -> MailResult<Vec<AttachmentSlot>> {
        let mut order: Vec<_> = (0..self.attachments.len())
            .map(|index| AttachmentSlot::File {
                index,
                content_id: None,
            })
            .chain((0..self.inline_attachments.len()).map(AttachmentSlot::Inline))
            .collect();
        // 已在内存中的附件先扣减，外部来源按剩余额度读取。
        let mut left = self.remaining_bytes()?;
        for source in std::mem::take(&mut self.attachment_sources) {
            if !download_urls && source.url().is_some() {
                source.validate_url()?;
                order.push(AttachmentSlot::Source(self.attachment_sources.len()));
                self.attachment_sources.push(source);
                continue;
            }
            let cid = source.content_id.clone();
            let prepaid = matches!(&source.source, Source::Data(_));
            let attachment = Box::pin(source.resolve(if prepaid { LIMIT } else { left })).await?;
            if !prepaid {
                left = left
                    .checked_sub(attachment.bytes.len())
                    .ok_or_else(too_large)?;
            }
            match cid {
                Some(cid) if self.html.is_some() => {
                    order.push(AttachmentSlot::Inline(self.inline_attachments.len()));
                    self.inline_attachments
                        .push(super::InlineAttachment::new(cid, attachment));
                }
                content_id => {
                    order.push(AttachmentSlot::File {
                        index: self.attachments.len(),
                        content_id,
                    });
                    self.attachments.push(attachment);
                }
            }
        }
        Ok(order)
    }
}

/// A source resolved into attachment bytes when a mailable is sent.
#[derive(Clone, Deserialize, Serialize)]
pub struct AttachmentSource {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    content_id: Option<String>,
    source: Source,
    name: Option<String>,
    mime: Option<String>,
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
enum Source {
    Path(PathBuf),
    Disk { disk: Option<String>, path: String },
    Data(Vec<u8>),
    Url(String),
}

impl Attachment {
    pub async fn from_upload(file: &UploadedFile) -> crate::Result<Self> {
        if file.size() > LIMIT as u64 {
            return Err(too_large().into());
        }
        let bytes = file.bytes().await.map_err(composition)?;
        if bytes.len() > LIMIT {
            return Err(too_large().into());
        }
        let name = match file.client_name() {
            "" => "attachment",
            name => name,
        };
        let attachment = Self::from_bytes(bytes, name);
        Ok(match file.content_type() {
            Some(mime) => attachment.content_type(mime),
            None => attachment,
        })
    }

    pub fn from_bytes(contents: impl Into<bytes::Bytes>, name: impl Into<String>) -> Self {
        let name = name.into();
        let mime = mime_guess::from_path(&name)
            .first_or_octet_stream()
            .to_string();
        Self {
            name,
            mime,
            bytes: contents.into().to_vec(),
        }
    }

    pub fn content_type(mut self, mime: impl Into<String>) -> Self {
        self.mime = mime.into();
        self
    }

    pub fn file_name(&self) -> &str {
        &self.name
    }

    pub fn mime_type(&self) -> &str {
        &self.mime
    }

    pub fn from_path(path: impl Into<PathBuf>) -> AttachmentSource {
        AttachmentSource {
            content_id: None,
            source: Source::Path(path.into()),
            name: None,
            mime: None,
        }
    }

    pub fn from_url(url: &str) -> MailResult<AttachmentSource> {
        Ok(AttachmentSource {
            content_id: None,
            source: Source::Url(parse_url(url)?.into()),
            name: None,
            mime: None,
        })
    }

    pub fn from_data(data: impl Into<Vec<u8>>, name: impl Into<String>) -> AttachmentSource {
        AttachmentSource {
            content_id: None,
            source: Source::Data(data.into()),
            name: Some(name.into()),
            mime: None,
        }
    }

    pub fn from_storage(path: impl Into<String>) -> AttachmentSource {
        AttachmentSource::disk(None, path.into())
    }

    pub fn from_storage_disk(disk: impl Into<String>, path: impl Into<String>) -> AttachmentSource {
        AttachmentSource::disk(Some(disk.into()), path.into())
    }

    pub fn from_cloud_storage(path: impl Into<String>) -> MailResult<AttachmentSource> {
        let disk = Storage::get_default_cloud_driver().map_err(composition)?;
        Ok(Self::from_storage_disk(disk, path))
    }

    pub fn from_uploaded_file(file: &UploadedFile) -> AttachmentSource {
        let mime = file
            .detected_type()
            .map(|(_, mime)| mime)
            .or_else(|| file.get_client_mime_type());
        Self::from_data(file.get().to_vec(), file.get_client_original_name())
            .with_metadata(None, mime)
    }
}

impl From<Attachment> for AttachmentSource {
    fn from(value: Attachment) -> Self {
        Attachment::from_data(value.bytes, value.name).with_mime(value.mime)
    }
}

impl AttachmentSource {
    pub(in crate::mail) fn held_bytes(&self) -> Option<&[u8]> {
        match &self.source {
            Source::Data(bytes) => Some(bytes),
            _ => None,
        }
    }

    pub fn from_bytes(contents: impl Into<bytes::Bytes>, name: impl Into<String>) -> Self {
        let name = name.into();
        let mime = mime_guess::from_path(&name)
            .first_or_octet_stream()
            .to_string();
        Attachment::from_data(contents.into().to_vec(), name).with_mime(mime)
    }

    pub fn from_path(path: impl Into<PathBuf>) -> Self {
        Attachment::from_path(path)
    }

    pub fn from_storage(path: impl Into<String>) -> Self {
        Attachment::from_storage(path)
    }

    pub fn from_storage_disk(disk: impl Into<String>, path: impl Into<String>) -> Self {
        Attachment::from_storage_disk(disk, path)
    }

    pub fn from_url(url: impl Into<String>) -> Self {
        Self {
            source: Source::Url(url.into()),
            name: None,
            mime: None,
            content_id: None,
        }
    }

    pub async fn from_upload(file: &UploadedFile) -> crate::Result<Self> {
        Ok(Attachment::from_upload(file).await?.into())
    }

    pub(in crate::mail) fn inline(mut self, id: String) -> Self {
        self.content_id = Some(id);
        self
    }

    pub fn content_id(&self) -> Option<&str> {
        self.content_id.as_deref()
    }

    pub(in crate::mail) fn validate_url(&self) -> MailResult<()> {
        if let Some(url) = self.url() {
            parse_url(url)?;
            if self.file_name().is_empty() || self.file_name().chars().any(char::is_control) {
                return Err(composition("邮件附件文件名无效"));
            }
            lettre::message::header::ContentType::parse(self.mime_type())
                .map_err(|_| composition("邮件附件类型无效"))?;
        }
        Ok(())
    }

    pub fn name(self, name: impl Into<String>) -> Self {
        self.r#as(name)
    }

    pub fn content_type(self, mime: impl Into<String>) -> Self {
        self.with_mime(mime)
    }

    pub fn url(&self) -> Option<&str> {
        match &self.source {
            Source::Url(url) => Some(url),
            _ => None,
        }
    }

    pub fn file_name(&self) -> &str {
        if let Some(name) = &self.name {
            return name;
        }
        match &self.source {
            Source::Path(path) => path.file_name().and_then(|name| name.to_str()),
            Source::Disk { path, .. } => path.rsplit('/').next(),
            Source::Url(url) => url
                .split(['?', '#'])
                .next()
                .and_then(|path| path.rsplit('/').next()),
            Source::Data(_) => None,
        }
        .filter(|name| !name.is_empty())
        .unwrap_or("attachment")
    }

    pub fn mime_type(&self) -> &str {
        self.mime.as_deref().unwrap_or_else(|| {
            mime_guess::from_path(self.file_name())
                .first_raw()
                .unwrap_or("application/octet-stream")
        })
    }

    pub async fn bytes(&self) -> crate::Result<bytes::Bytes> {
        Ok(self.clone().resolve(LIMIT).await?.bytes.into())
    }

    pub(crate) fn matches(&self, other: &Self) -> bool {
        if self.source != other.source || self.mime != other.mime {
            return false;
        }
        let default_name = match &self.source {
            Source::Disk { path, .. } => Path::new(path).file_name().and_then(|name| name.to_str()),
            _ => None,
        };
        self.name.as_deref().or(default_name) == other.name.as_deref().or(default_name)
    }

    pub(crate) fn with_metadata(mut self, name: Option<&str>, mime: Option<&str>) -> Self {
        if let Some(name) = name {
            self.name = Some(name.into());
        }
        if let Some(mime) = mime {
            self.mime = Some(mime.into());
        }
        self
    }

    pub(crate) fn matches_materialized(&self, attachment: &Attachment) -> bool {
        matches!(&self.source, Source::Data(bytes) if *bytes == attachment.bytes)
            && self.name.as_deref() == Some(attachment.name.as_str())
            && self.mime.as_deref().unwrap_or("application/octet-stream") == attachment.mime
    }

    fn disk(disk: Option<String>, path: String) -> Self {
        Self {
            content_id: None,
            source: Source::Disk { disk, path },
            name: None,
            mime: None,
        }
    }

    pub fn r#as(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn with_mime(mut self, mime: impl Into<String>) -> Self {
        self.mime = Some(mime.into());
        self
    }

    async fn resolve(self, limit: usize) -> MailResult<Attachment> {
        let (path, bytes, content_type) = match self.source {
            Source::Path(path) => {
                let path = if path.is_relative() {
                    App::base_path("").map_err(composition)?.join(path)
                } else {
                    path
                };
                let file = tokio::fs::File::open(&path).await.map_err(|error| {
                    composition(format!(
                        "Cannot read mail attachment [{}]: {error}",
                        path.display()
                    ))
                })?;
                let mut bytes = Vec::new();
                file.take(limit as u64 + 1)
                    .read_to_end(&mut bytes)
                    .await
                    .map_err(composition)?;
                (Some(path), bytes, None)
            }
            Source::Disk { disk, path } => {
                let storage = Storage::disk(disk.as_deref()).map_err(composition)?;
                let (reader, content_type) = storage
                    .read_with_content_type(&path)
                    .await
                    .map_err(composition)?
                    .ok_or_else(|| {
                        composition(format!(
                            "Mail attachment [{path}] was not found on its storage disk."
                        ))
                    })?;
                let mut bytes = Vec::new();
                reader
                    .take(limit as u64 + 1)
                    .read_to_end(&mut bytes)
                    .await
                    .map_err(composition)?;
                (Some(PathBuf::from(path)), bytes, content_type)
            }
            Source::Data(bytes) => (None, bytes, None),
            Source::Url(url) => {
                let url = parse_url(&url)?;
                let response = Http::pending_request()
                    .map_err(composition)?
                    .without_redirecting()
                    .max_response_bytes(limit.max(1))
                    .get(url.as_str())
                    .await
                    .map_err(|error| match error {
                        crate::http::client::Error::BodyTooLarge => too_large(),
                        other => composition(other),
                    })?;
                if !response.successful() {
                    let status = response.status().as_u16();
                    return Err(composition(crate::queue::delivery::http_error(
                        status,
                        format!("Mail attachment URL returned HTTP {status}."),
                    )));
                }
                let filename = url
                    .path_segments()
                    .and_then(|mut parts| parts.next_back())
                    .filter(|part| !part.is_empty())
                    .map(|part| {
                        PathBuf::from(percent_decode_str(part).decode_utf8_lossy().into_owned())
                    });
                let content_type = response.header("content-type").map(str::to_owned);
                (
                    filename,
                    response.body().map_err(composition)?.to_vec(),
                    content_type,
                )
            }
        };
        if bytes.len() > limit {
            return Err(too_large());
        }
        let name = self
            .name
            .or_else(|| {
                path.as_deref()
                    .and_then(Path::file_name)
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .filter(|name| !name.is_empty())
            .ok_or_else(|| composition("Mail attachment requires a filename."))?;
        let mime = self.mime.or(content_type).unwrap_or_else(|| {
            let Some(path) = path else {
                return "application/octet-stream".to_owned();
            };
            infer::get(&bytes).map_or_else(
                || {
                    mime_guess::from_path(path)
                        .first_or_octet_stream()
                        .essence_str()
                        .to_owned()
                },
                |kind| kind.mime_type().to_owned(),
            )
        });
        Ok(Attachment { name, mime, bytes })
    }
}

fn parse_url(value: &str) -> MailResult<Url> {
    let invalid_url = || composition("邮件附件必须使用不含凭据的 HTTPS 地址");
    let (scheme, authority) = value.split_once("://").ok_or_else(invalid_url)?;
    if !scheme.eq_ignore_ascii_case("https") || authority.starts_with(['/', '\\']) {
        return Err(invalid_url());
    }
    Url::parse(value)
        .ok()
        .filter(|url| url.has_host() && url.username().is_empty() && url.password().is_none())
        .ok_or_else(invalid_url)
}
