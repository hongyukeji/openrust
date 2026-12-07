use crate::pagination::{CursorPaginator, Paginator, SimplePaginator};

/// 为页面头部的分页链接提供查询键和前后页链接。
pub trait Paginated {
    fn page_param(&self) -> &str;
    fn previous_page_url(&self) -> Option<String>;
    fn next_page_url(&self) -> Option<String>;
}

impl<T> Paginated for SimplePaginator<T> {
    fn page_param(&self) -> &str {
        self.get_page_name()
    }

    fn previous_page_url(&self) -> Option<String> {
        self.previous_page_url()
    }

    fn next_page_url(&self) -> Option<String> {
        self.next_page_url()
    }
}

impl<T> Paginated for Paginator<T> {
    fn page_param(&self) -> &str {
        self.get_page_name()
    }

    fn previous_page_url(&self) -> Option<String> {
        SimplePaginator::previous_page_url(self)
    }

    fn next_page_url(&self) -> Option<String> {
        SimplePaginator::next_page_url(self)
    }
}

impl<T> Paginated for CursorPaginator<T> {
    fn page_param(&self) -> &str {
        self.get_cursor_name()
    }

    fn previous_page_url(&self) -> Option<String> {
        CursorPaginator::previous_page_url(self).ok().flatten()
    }

    fn next_page_url(&self) -> Option<String> {
        CursorPaginator::next_page_url(self).ok().flatten()
    }
}
