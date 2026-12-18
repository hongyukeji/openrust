use std::ops::Range;

use http::{HeaderValue, header};

use super::{ByteStream, Disk, NotFound, default_disk, normalize};
use crate::{
    Result,
    http::{Body, HeaderMap, IntoResponse, Method, Response, StatusCode, content_disposition},
    stream::StreamExt,
};

#[derive(Clone)]
#[must_use]
pub struct FileResponse {
    disk: Disk,
    path: String,
    name: String,
    attachment: bool,
    content_type: Option<String>,
}

impl std::fmt::Debug for FileResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileResponse")
            .field("path", &self.path)
            .field("attachment", &self.attachment)
            .finish_non_exhaustive()
    }
}

pub fn download(path: &str) -> Result<FileResponse> {
    default_disk()?.download(path)
}

pub fn response(path: &str) -> Result<FileResponse> {
    default_disk()?.response(path)
}

impl Disk {
    pub fn download(&self, path: &str) -> Result<FileResponse> {
        Ok(FileResponse {
            attachment: true,
            ..self.response(path)?
        })
    }

    pub fn response(&self, path: &str) -> Result<FileResponse> {
        let path = normalize(path, false)?;
        Ok(FileResponse {
            disk: self.clone(),
            name: path.rsplit('/').next().unwrap_or_default().to_owned(),
            path,
            attachment: false,
            content_type: None,
        })
    }
}

impl IntoResponse for FileResponse {
    fn into_response(self) -> Response {
        let mut response = Response::empty(StatusCode::OK);
        response.parts_mut().extensions.insert(self);
        response
    }
}

impl FileResponse {
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn content_type(mut self, value: impl Into<String>) -> Self {
        self.content_type = Some(value.into());
        self
    }

    pub(crate) async fn serve(self, method: &Method, request: &HeaderMap) -> Result<Response> {
        let missing = |error: crate::Error| {
            // 公开文件入口不暴露本地磁盘拒绝跟随的链接，其他后端错误照常上报。
            #[cfg(unix)]
            if error.chain().any(|cause| {
                cause.downcast_ref::<std::io::Error>().is_some_and(|io| {
                    io.raw_os_error() == Some(rustix::io::Errno::LOOP.raw_os_error())
                })
            }) {
                return crate::abort(404);
            }
            if error.is::<NotFound>() {
                crate::abort(404)
            } else {
                error
            }
        };
        let range = if method == Method::GET && !request.contains_key(header::IF_RANGE) {
            request.get(header::RANGE).and_then(|v| v.to_str().ok())
        } else {
            None
        };
        let (metadata, stream) = if method == Method::HEAD {
            (self.disk.metadata(&self.path).await.map_err(missing)?, None)
        } else {
            let file = self
                .disk
                .read_range(&self.path, range, None)
                .await
                .map_err(missing)?;
            (file.metadata, Some(file.stream))
        };
        let mut headers = HeaderMap::new();
        let mime = self.content_type.or(metadata.content_type);
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::try_from(mime.as_deref().unwrap_or("application/octet-stream"))?,
        );
        headers.insert(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        );
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("sandbox; default-src 'none'"),
        );
        headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
        let disposition = if self.attachment {
            "attachment"
        } else {
            "inline"
        };
        headers.insert(
            header::CONTENT_DISPOSITION,
            content_disposition(disposition, &self.name),
        );

        let size = metadata.size;
        let mut status = StatusCode::OK;
        let mut selected = 0..size;
        if let Some(range) = range.and_then(|value| single_range(value, size)) {
            let Some(range) = range else {
                headers.insert(
                    header::CONTENT_RANGE,
                    HeaderValue::try_from(format!("bytes */{size}"))?,
                );
                return Ok(Response::empty(StatusCode::RANGE_NOT_SATISFIABLE).with_headers(headers));
            };
            status = StatusCode::PARTIAL_CONTENT;
            headers.insert(
                header::CONTENT_RANGE,
                HeaderValue::try_from(format!("bytes {}-{}/{size}", range.start, range.end - 1))?,
            );
            selected = range;
        }
        headers.insert(
            header::CONTENT_LENGTH,
            (selected.end - selected.start).into(),
        );
        let response = match stream {
            None => Response::empty(status),
            Some(stream) => Response::new((
                status,
                Body::from_stream(slice(stream, selected.end - selected.start)),
            )),
        };
        Ok(response.with_headers(headers))
    }
}

// 外层 None 忽略非字节或多段请求，内层 None 表示单段无法满足。
pub(crate) fn single_range(value: &str, size: u64) -> Option<Option<Range<u64>>> {
    let spec = value.strip_prefix("bytes=")?;
    if spec.contains(',') {
        return None;
    }
    let (start, end) = spec.split_once('-')?;
    Some((|| {
        if start.is_empty() {
            let length = end.parse::<u64>().ok()?.min(size);
            return (length > 0).then_some(size - length..size);
        }
        let start = start.parse::<u64>().ok()?;
        let end = if end.is_empty() {
            size
        } else {
            end.parse::<u64>().ok()?.saturating_add(1).min(size)
        };
        (start < end).then_some(start..end)
    })())
}

fn slice(mut stream: ByteStream, mut remaining: u64) -> ByteStream {
    Box::pin(async_stream::try_stream! {
        while remaining > 0 {
            let chunk = stream.next().await.ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "存储文件提前结束")
            })??;
            if chunk.is_empty() {
                continue;
            }
            let count = remaining.min(chunk.len() as u64);
            yield chunk.slice(..count as usize);
            remaining -= count;
        }
    })
}
