//! Pagination contracts used by query results and resources.

use crate::pagination::{self, Cursor, PaginationResult};

pub trait Paginator {
    type Item;

    fn items(&self) -> &[Self::Item];
    fn per_page(&self) -> u64;
    fn current_page(&self) -> u64;
    fn next_page_url(&self) -> Option<String>;
    fn previous_page_url(&self) -> Option<String>;
}

pub trait LengthAwarePaginator: Paginator {
    fn total(&self) -> u64;
    fn last_page(&self) -> u64;
}

pub trait CursorPaginator {
    type Item;

    fn items(&self) -> &[Self::Item];
    fn per_page(&self) -> u64;
    fn next_cursor(&self) -> Option<&Cursor>;
    fn previous_cursor(&self) -> Option<&Cursor>;
    fn next_page_url(&self) -> PaginationResult<Option<String>>;
    fn previous_page_url(&self) -> PaginationResult<Option<String>>;
}

macro_rules! offset_paginator {
    ($name:ident) => {
        impl<T> Paginator for pagination::$name<T> {
            type Item = T;
            fn items(&self) -> &[T] {
                pagination::SimplePaginator::items(self)
            }
            fn per_page(&self) -> u64 {
                pagination::SimplePaginator::per_page(self)
            }
            fn current_page(&self) -> u64 {
                pagination::SimplePaginator::current_page(self)
            }
            fn next_page_url(&self) -> Option<String> {
                pagination::SimplePaginator::next_page_url(self)
            }
            fn previous_page_url(&self) -> Option<String> {
                pagination::SimplePaginator::previous_page_url(self)
            }
        }
    };
}

offset_paginator!(Paginator);
offset_paginator!(SimplePaginator);

impl<T> LengthAwarePaginator for pagination::Paginator<T> {
    fn total(&self) -> u64 {
        self.total()
    }
    fn last_page(&self) -> u64 {
        self.last_page()
    }
}

impl<T> CursorPaginator for pagination::CursorPaginator<T> {
    type Item = T;
    fn items(&self) -> &[T] {
        self.items()
    }
    fn per_page(&self) -> u64 {
        self.per_page()
    }
    fn next_cursor(&self) -> Option<&Cursor> {
        self.next_cursor_value()
    }
    fn previous_cursor(&self) -> Option<&Cursor> {
        self.previous_cursor_value()
    }
    fn next_page_url(&self) -> PaginationResult<Option<String>> {
        self.try_next_page_url()
    }
    fn previous_page_url(&self) -> PaginationResult<Option<String>> {
        self.try_previous_page_url()
    }
}
