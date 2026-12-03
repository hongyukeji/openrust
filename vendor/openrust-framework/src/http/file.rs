use std::path::PathBuf;

use http::{
    HeaderMap, HeaderName, HeaderValue,
    header::{CONTENT_DISPOSITION, CONTENT_TYPE},
};

use crate::{contracts::support::Responsable, support::facades::App};

use super::{
    HttpError, Request, Response,
    binary_file_response::{BinaryFile, FileMode},
    filename_header,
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

impl Responsable for File {
    async fn to_response(self, _: &mut Request) -> Result<Response, HttpError> {
        let path = if self.path.is_absolute() {
            self.path
        } else {
            App::base_path("")?.join(self.path)
        };
        let mut headers = self
            .headers
            .map_err(InvalidResponseHeader::into_http_error)?;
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
            let value = filename_header(disposition, name)?;
            headers.entry(CONTENT_DISPOSITION).or_insert(value);
        }
        let mut response = BinaryFile::open(&path, headers, FileMode::Typed).await?;
        if self.delete_after_send {
            response.delete_binary_file_after_send(path);
        }
        Ok(response)
    }
}
