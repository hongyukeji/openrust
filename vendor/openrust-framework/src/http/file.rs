use std::{path::PathBuf, sync::Arc};

use http::{
    HeaderMap, HeaderName, HeaderValue,
    header::{
        CONTENT_DISPOSITION, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE,
        TRANSFER_ENCODING,
    },
};

use crate::{
    cookie::{Cookie, Removal},
    support::facades::App,
};

use super::{
    HttpError, IntoResponse, Response, StatusCode,
    binary_file_response::{BinaryFile, FileMode},
    content_disposition,
    response::{InvalidResponseHeader, pending_header},
};

/// 从应用指定的可信路径发送本地文件，支持条件请求与字节范围。
#[must_use]
#[derive(Clone, Debug)]
pub struct File {
    path: PathBuf,
    download: bool,
    delete_after_send: bool,
    name: Option<String>,
    headers: Result<HeaderMap, InvalidResponseHeader>,
    cookies: Vec<Cookie>,
}

impl File {
    /// 在浏览器中展示文件。相对路径从应用根目录解析。
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            download: false,
            delete_after_send: false,
            name: None,
            headers: Ok(HeaderMap::new()),
            cookies: Vec::new(),
        }
    }

    /// 以附件下载文件。默认使用文件的基本名称。
    pub fn download(path: impl Into<PathBuf>) -> Self {
        Self {
            download: true,
            ..Self::new(path)
        }
    }

    /// 在发送完毕或客户端断开时移除本次响应独占的临时文件。
    pub const fn delete_after_send(mut self) -> Self {
        self.delete_after_send = true;
        self
    }

    /// 为内联文件或附件设置供浏览器显示的名称。
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// 附加 Cookie 并保留当前响应类型。
    pub fn with_cookie(mut self, cookie: impl Into<Cookie>) -> Self {
        self.cookies.push(cookie.into());
        self
    }

    /// 发送用于删除指定浏览器值的 Cookie。
    pub fn without_cookie(self, cookie: impl Into<Removal>) -> Self {
        self.with_cookie(Cookie::from(cookie.into()))
    }

    /// 覆盖从文件扩展名推断的媒体类型。
    pub fn content_type(self, content_type: impl Into<String>) -> Self {
        self.with_header(CONTENT_TYPE, content_type.into())
    }

    /// 设置文件响应的一个响应头。
    pub fn with_header<K, V>(mut self, name: K, value: V) -> Self
    where
        K: TryInto<HeaderName>,
        V: TryInto<HeaderValue>,
    {
        self.headers = self.headers.and_then(|mut headers| {
            let (name, value) = pending_header(name, value)?;
            headers.insert(name, value);
            Ok(headers)
        });
        self
    }

    /// 批量设置文件响应的响应头。
    pub fn with_headers<K, V>(mut self, headers: impl IntoIterator<Item = (K, V)>) -> Self
    where
        K: TryInto<HeaderName>,
        V: TryInto<HeaderValue>,
    {
        for (name, value) in headers {
            self = self.with_header(name, value);
        }
        self
    }
}

/// 文件响应已构造，等待 HTTP 内核打开文件。
#[derive(Clone)]
pub(super) struct PendingFile(Arc<File>);

impl IntoResponse for File {
    fn into_response(mut self) -> Response {
        let headers = match std::mem::replace(&mut self.headers, Ok(HeaderMap::new())) {
            Ok(headers) => headers,
            Err(error) => return Response::failed_build(error.into_http_error()),
        };
        let cookies = std::mem::take(&mut self.cookies);
        let mut response = Response::empty(StatusCode::OK).with_headers(headers);
        response
            .parts_mut()
            .extensions
            .insert(PendingFile(Arc::new(self)));
        response.with_response_cookies(cookies)
    }
}

impl File {
    async fn open(self) -> Result<Response, HttpError> {
        let path = if self.path.is_absolute() {
            self.path
        } else {
            App::base_path("")?.join(self.path)
        };
        let mut headers = HeaderMap::new();
        let natural_name = if self.download {
            path.file_name().map(|name| name.to_string_lossy())
        } else {
            None
        };
        if let Some(name) = self.name.as_deref().or(natural_name.as_deref()) {
            let disposition = if self.download {
                "attachment"
            } else {
                "inline"
            };
            let value = content_disposition(disposition, name);
            headers.entry(CONTENT_DISPOSITION).or_insert(value);
        }
        let mut response = BinaryFile::open(&path, headers, FileMode::Typed).await?;
        if self.delete_after_send {
            response.delete_binary_file_after_send(path);
        }
        Ok(response)
    }
}

const FILE_FRAMING_HEADERS: [HeaderName; 4] = [
    CONTENT_LENGTH,
    CONTENT_ENCODING,
    CONTENT_RANGE,
    TRANSFER_ENCODING,
];

impl Response {
    pub(crate) async fn resolve_pending_file(
        &mut self,
        method: &http::Method,
        headers: &HeaderMap,
    ) -> Result<(), HttpError> {
        let mut served = if let Some(file) = self
            .parts_mut()
            .extensions
            .remove::<crate::storage::FileResponse>()
        {
            file.serve(method, headers).await?
        } else if let Some(PendingFile(file)) = self.parts_mut().extensions.remove::<PendingFile>()
        {
            Arc::unwrap_or_clone(file).open().await?
        } else {
            return Ok(());
        };
        let status = self.status();
        let placeholder = self.parts_mut();
        for header in FILE_FRAMING_HEADERS {
            placeholder.headers.remove(header);
        }
        let parts = served.parts_mut();
        if status != StatusCode::OK {
            parts.status = status;
        }
        parts.version = placeholder.version;
        parts
            .headers
            .extend(std::mem::take(&mut placeholder.headers));
        parts
            .extensions
            .extend(std::mem::take(&mut placeholder.extensions));
        *self = served;
        Ok(())
    }

    pub(crate) fn preserve_non_file_headers(&mut self, placeholder: &Response) {
        let headers = &mut self.parts_mut().headers;
        for name in placeholder.headers().keys() {
            if name != CONTENT_TYPE
                && !FILE_FRAMING_HEADERS.contains(name)
                && !headers.contains_key(name)
            {
                for value in placeholder.headers().get_all(name) {
                    headers.append(name, value.clone());
                }
            }
        }
    }
}
