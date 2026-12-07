use ::inertia::{ProvidesScrollMetadata, ScrollMetadata, props::PropError};

use crate::pagination::{Cursor, CursorPaginator, Paginator, SimplePaginator};

impl<T> ProvidesScrollMetadata for Paginator<T> {
    fn scroll_metadata(&self) -> ScrollMetadata {
        ScrollMetadata::pages(self.get_page_name(), self.current_page(), self.last_page())
    }
}

impl<T> ProvidesScrollMetadata for SimplePaginator<T> {
    fn scroll_metadata(&self) -> ScrollMetadata {
        let page = self.current_page();
        ScrollMetadata {
            page_name: self.get_page_name().to_owned(),
            previous_page: (page > 1).then(|| (page - 1).into()),
            next_page: page
                .checked_add(1)
                .filter(|_| self.has_more_pages())
                .map(Into::into),
            current_page: Some(page.into()),
        }
    }
}

impl<T> ProvidesScrollMetadata for CursorPaginator<T> {
    fn scroll_metadata(&self) -> ScrollMetadata {
        self.try_scroll_metadata()
            .unwrap_or_else(|_| ScrollMetadata::cursors(self.get_cursor_name(), None, None, None))
    }

    fn try_scroll_metadata(&self) -> Result<ScrollMetadata, PropError> {
        let current = self
            .cursor()
            .filter(|_| !self.on_first_page())
            .map(Cursor::encode_requested)
            .transpose()
            .map_err(PropError::new)?;
        Ok(ScrollMetadata::cursors(
            self.get_cursor_name(),
            self.try_previous_cursor()
                .map_err(PropError::new)?
                .map(str::to_owned),
            self.try_next_cursor()
                .map_err(PropError::new)?
                .map(str::to_owned),
            current,
        ))
    }
}
