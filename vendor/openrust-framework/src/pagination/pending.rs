use std::{fmt, future::IntoFuture};

use crate::database::{DatabaseFuture, DatabaseResult};

use super::{CursorPaginator, Links, Paginator, SimplePaginator, page_number};

type Fetch<P> =
    Box<dyn FnOnce(Links, Option<String>) -> DatabaseFuture<'static, DatabaseResult<P>> + Send>;

/// 等待时执行的分页查询。可在执行前指定页码、游标或查询参数名。
#[must_use = "分页查询需要等待后执行"]
pub struct Paginate<P> {
    name: String,
    requested: Option<String>,
    fetch: Fetch<P>,
}

impl<P> Paginate<P> {
    pub(crate) fn new(
        name: &str,
        fetch: impl FnOnce(Links, Option<String>) -> DatabaseFuture<'static, DatabaseResult<P>>
        + Send
        + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            requested: None,
            fetch: Box::new(fetch),
        }
    }
}

impl<P> fmt::Debug for Paginate<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Paginate")
            .field("name", &self.name)
            .field("requested", &self.requested)
            .finish_non_exhaustive()
    }
}

impl<P: Send + 'static> IntoFuture for Paginate<P> {
    type Output = DatabaseResult<P>;
    type IntoFuture = DatabaseFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let links = Links::current(&self.name);
        let requested = self
            .requested
            .or_else(|| links.requested().map(str::to_owned));
        (self.fetch)(links, requested)
    }
}

macro_rules! offset_options {
    ($paginator:ident) => {
        impl<T> Paginate<$paginator<T>> {
            /// 指定页码。传入 `None` 时从请求读取。
            pub fn page(mut self, page: impl Into<Option<u64>>) -> Self {
                self.requested = page.into().map(|page| page.to_string());
                self
            }

            /// 设置读取页码和生成分页链接所用的查询参数名。
            pub fn page_name(mut self, name: impl Into<String>) -> Self {
                self.name = name.into();
                self
            }
        }
    };
}

offset_options!(Paginator);
offset_options!(SimplePaginator);

impl<T> Paginate<CursorPaginator<T>> {
    /// 指定游标文本。传入 `None` 时从请求读取。
    pub fn cursor(mut self, cursor: impl IntoCursor) -> Self {
        self.requested = cursor.into_cursor();
        self
    }

    /// 设置读取游标和生成分页链接所用的查询参数名。
    pub fn cursor_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }
}

/// 接受持有所有权或借用的游标文本。
pub trait IntoCursor {
    fn into_cursor(self) -> Option<String>;
}

impl IntoCursor for String {
    fn into_cursor(self) -> Option<String> {
        Some(self)
    }
}

impl IntoCursor for &str {
    fn into_cursor(self) -> Option<String> {
        Some(self.to_owned())
    }
}

impl IntoCursor for &String {
    fn into_cursor(self) -> Option<String> {
        self.as_str().into_cursor()
    }
}

impl<T: Into<String>> IntoCursor for Option<T> {
    fn into_cursor(self) -> Option<String> {
        self.map(Into::into)
    }
}

impl<T: AsRef<str>> IntoCursor for &Option<T> {
    fn into_cursor(self) -> Option<String> {
        self.as_ref().map(|cursor| cursor.as_ref().to_owned())
    }
}

pub(crate) const MAX_ROWS: u64 = i64::MAX as u64;

pub(crate) struct OffsetPage {
    pub(crate) number: u64,
    pub(crate) size: u64,
}

impl OffsetPage {
    pub(crate) fn new(requested: Option<&str>, per_page: u64) -> Self {
        Self {
            number: page_number(requested),
            size: per_page.max(1),
        }
    }

    pub(crate) fn offset(&self) -> Option<u64> {
        (self.number - 1)
            .checked_mul(self.size)
            .filter(|offset| *offset <= MAX_ROWS)
    }

    pub(crate) fn limit(&self) -> u64 {
        self.size.min(MAX_ROWS)
    }
}

pub(crate) fn lookahead(size: u64) -> u64 {
    size.saturating_add(1).min(MAX_ROWS)
}
