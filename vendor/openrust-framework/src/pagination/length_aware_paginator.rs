use crate::view::{View, ViewData, ViewResult};

use serde::{Serialize, Serializer, ser::SerializeMap as _};

use super::{
    Links, PaginationResult, PaginatorOptions, SimplePaginator, UrlWindow, page_offset, page_size,
};

/// An offset-based page with a total result count.
#[derive(Clone, Debug)]
pub struct Paginator<T> {
    inner: SimplePaginator<T>,
    total: u64,
    on_each_side: u64,
}

impl<T> Paginator<T> {
    /// 使用已切好的当前页记录与切片前的总数创建分页器。
    pub fn new(items: Vec<T>, total: u64, per_page: u64, current_page: u64) -> Self {
        Self::from_query(
            items,
            total,
            current_page.clamp(1, super::MAX_PAGE),
            per_page.max(1),
            Links::current("page"),
        )
    }

    /// Creates a paginator from an already sliced page and the unsliced total.
    pub fn with_options(
        items: Vec<T>,
        total: u64,
        per_page: u64,
        page: Option<u64>,
        options: PaginatorOptions<'_>,
    ) -> PaginationResult<Self> {
        let size = if per_page == 0 {
            0
        } else {
            page_size(Some(per_page))?
        };
        let links = Links::manual(options.page_name.unwrap_or("page"), options);
        let page = links.current_page(page);
        page_offset(page, size)?;
        Ok(Self::from_query(items, total, page, size, links))
    }

    pub(crate) fn from_query(
        items: Vec<T>,
        total: u64,
        page: u64,
        per_page: u64,
        links: Links,
    ) -> Self {
        Self {
            inner: SimplePaginator {
                items,
                keys: None,
                page,
                per_page,
                links,
                more: page < total.div_ceil(per_page.max(1)),
            },
            total,
            on_each_side: 3,
        }
    }

    pub const fn on_each_side(mut self, pages: u64) -> Self {
        self.on_each_side = pages;
        self
    }

    pub fn set_on_each_side(&mut self, pages: u64) -> &mut Self {
        self.on_each_side = pages;
        self
    }

    pub(super) fn window_side_count(&self) -> u64 {
        self.on_each_side
    }

    pub fn links(&self) -> ViewResult<View> {
        self.render()
    }

    pub fn links_with(&self, view: &str, data: ViewData) -> ViewResult<View> {
        self.render_with(view, data)
    }

    pub fn render(&self) -> ViewResult<View> {
        self.render_with(&super::views::DefaultViews::get(false)?, ViewData::new())
    }

    pub fn render_with(&self, view: &str, data: ViewData) -> ViewResult<View> {
        let mut paginator = super::views::paginator_data(
            self.has_pages(),
            self.previous_page_url(),
            self.next_page_url(),
        );
        paginator["first_item"] = serde_json::json!(self.first_item());
        paginator["last_item"] = serde_json::json!(self.last_item());
        paginator["total"] = serde_json::json!(self.total());
        paginator["current_page"] = serde_json::json!(self.current_page());
        paginator["last_page"] = serde_json::json!(self.last_page());
        super::views::make(
            view,
            data,
            paginator,
            Some(serde_json::Value::Array(self.elements())),
        )
    }

    pub const fn current_page(&self) -> u64 {
        self.inner.current_page()
    }

    pub const fn per_page(&self) -> u64 {
        self.inner.per_page()
    }

    pub const fn total(&self) -> u64 {
        self.total
    }
    pub fn last_page(&self) -> u64 {
        self.total.div_ceil(self.inner.per_page().max(1)).max(1)
    }

    pub fn into_items(self) -> Vec<T> {
        self.inner.into_items()
    }

    pub fn with_path(mut self, path: impl Into<String>) -> Self {
        self.inner.set_path(path);
        self
    }

    pub fn with_query_string(mut self) -> Self {
        self.inner.links.inherit_query();
        self
    }

    pub fn appends(mut self, query: impl Serialize) -> Self {
        self.inner.links.append_serialized(query);
        self
    }
    pub fn map<U>(self, map: impl FnMut(T) -> U) -> Paginator<U> {
        Paginator {
            inner: self.inner.map(map),
            total: self.total,
            on_each_side: self.on_each_side,
        }
    }
    pub fn through<U>(self, transform: impl FnMut(T) -> U) -> Paginator<U> {
        self.map(transform)
    }

    pub(crate) fn try_map<U, E>(
        self,
        map: impl FnMut(T) -> Result<U, E>,
    ) -> Result<Paginator<U>, E> {
        Ok(Paginator {
            inner: self.inner.try_map(map)?,
            total: self.total,
            on_each_side: self.on_each_side,
        })
    }
}

impl<T> std::ops::Deref for Paginator<T> {
    type Target = SimplePaginator<T>;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<T> std::ops::DerefMut for Paginator<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

super::paginator_json!(Paginator);

impl<M: crate::database::eloquent::Model> Paginator<M> {
    pub(crate) fn from_model_query(
        models: crate::database::eloquent::Collection<M>,
        total: u64,
        page: u64,
        size: u64,
        links: Links,
    ) -> Self {
        let (items, keys) = models.into_parts();
        let mut paginator = Self::from_query(items, total, page, size, links);
        paginator.inner.keys = keys;
        paginator
    }
}

impl<T: Serialize> Serialize for Paginator<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut fields = serializer.serialize_map(Some(13))?;
        self.serialize_metadata(&mut fields)?;
        self.inner.serialize_items(&mut fields)?;
        fields.end()
    }
}

impl<T> Paginator<T> {
    /// 使用指定数据序列化分页响应，保留当前页的项目范围和链接。
    pub fn serialize_with_data<S: Serializer>(
        &self,
        serializer: S,
        data: &impl Serialize,
    ) -> Result<S::Ok, S::Error> {
        let mut fields = serializer.serialize_map(Some(13))?;
        self.serialize_metadata(&mut fields)?;
        fields.serialize_entry("data", data)?;
        fields.end()
    }

    pub(crate) fn serialize_metadata<S: serde::ser::SerializeMap>(
        &self,
        fields: &mut S,
    ) -> Result<(), S::Error> {
        self.inner.serialize_metadata(fields)?;
        let last = self.last_page();
        fields.serialize_entry("last_page", &last)?;
        fields.serialize_entry("last_page_url", &self.url(last))?;
        fields.serialize_entry("links", &self.link_collection())?;
        fields.serialize_entry("total", &self.total)
    }

    pub fn link_collection(&self) -> Vec<serde_json::Value> {
        use serde_json::json;
        let page = self.current_page();
        let mut links = vec![json!({
            "url":self.previous_page_url(),"label":super::views::navigation_label(true),
            "page":page.checked_sub(1).filter(|previous| *previous > 0),"active":false
        })];
        links.extend(self.elements());
        links.push(json!({
            "url":self.next_page_url(),"label":super::views::navigation_label(false),
            "page":self.has_more_pages().then(|| page + 1),"active":false
        }));
        links
    }

    fn elements(&self) -> Vec<serde_json::Value> {
        use serde_json::json;
        let page = self.current_page();
        let window = UrlWindow::make(self);
        let mut links = Vec::new();
        for (index, pages) in [window.first, window.slider, window.last]
            .into_iter()
            .flatten()
            .enumerate()
        {
            if index > 0 {
                links.push(json!({"url":null,"label":"...","active":false}));
            }
            links.extend(pages.into_iter().map(|(current, url)| {
                json!({
                    "url":url,"label":current.to_string(),"page":current,"active":current == page
                })
            }));
        }
        links
    }
}

/// Application-wide view defaults shared by all three paginator types.
impl Paginator<()> {
    pub fn default_view(view: impl Into<String>) -> ViewResult<()> {
        super::views::DefaultViews::configure(Some(view.into()), None)
    }

    pub fn default_simple_view(view: impl Into<String>) -> ViewResult<()> {
        super::views::DefaultViews::configure(None, Some(view.into()))
    }

    pub fn use_tailwind() -> ViewResult<()> {
        Self::use_views(
            super::views::DEFAULT_VIEW,
            super::views::DEFAULT_SIMPLE_VIEW,
        )
    }

    pub fn use_bootstrap() -> ViewResult<()> {
        Self::use_bootstrap_four()
    }

    pub fn use_bootstrap_three() -> ViewResult<()> {
        Self::use_views("pagination::bootstrap-3", "pagination::simple-bootstrap-3")
    }

    pub fn use_bootstrap_four() -> ViewResult<()> {
        Self::use_views("pagination::bootstrap-4", "pagination::simple-bootstrap-4")
    }

    pub fn use_bootstrap_five() -> ViewResult<()> {
        Self::use_views("pagination::bootstrap-5", "pagination::simple-bootstrap-5")
    }

    fn use_views(view: &str, simple: &str) -> ViewResult<()> {
        super::views::DefaultViews::configure(Some(view.into()), Some(simple.into()))
    }
}
