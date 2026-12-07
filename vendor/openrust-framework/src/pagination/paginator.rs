use crate::{
    database::eloquent::Model,
    support::{ArrayKey, Collection},
    view::{View, ViewData, ViewResult},
};

use serde::{Serialize, Serializer, ser::SerializeMap as _};

use super::{Links, PaginationResult, PaginatorOptions, page_offset, page_size};

/// An offset-based page that checks for one extra row.
#[derive(Clone, Debug)]
pub struct SimplePaginator<T> {
    pub(super) items: Vec<T>,
    pub(super) keys: Option<Vec<ArrayKey>>,
    pub(super) page: u64,
    pub(super) per_page: u64,
    pub(super) links: Links,
    pub(super) more: bool,
}

impl<T> SimplePaginator<T> {
    /// Creates a paginator from the current slice plus one look-ahead item.
    pub fn new(
        items: Vec<T>,
        per_page: u64,
        page: Option<u64>,
        options: PaginatorOptions<'_>,
    ) -> PaginationResult<Self> {
        let size = page_size(Some(per_page))?;
        let links = Links::manual(options.page_name.unwrap_or("page"), options);
        let page = links.current_page(page);
        page_offset(page, size)?;
        Ok(Self::from_query(items, page, size, links))
    }

    pub(crate) fn from_query(mut items: Vec<T>, page: u64, per_page: u64, links: Links) -> Self {
        let more = items.len() as u64 > per_page;
        items.truncate(usize::try_from(per_page).unwrap_or(usize::MAX));
        Self {
            items,
            keys: None,
            page,
            per_page,
            links,
            more,
        }
    }

    pub(crate) fn items_mut(&mut self) -> &mut [T] {
        &mut self.items
    }

    pub fn links(&self) -> ViewResult<View> {
        self.render()
    }

    pub fn links_with(&self, view: &str, data: ViewData) -> ViewResult<View> {
        self.render_with(view, data)
    }

    pub fn render(&self) -> ViewResult<View> {
        self.render_with(&super::views::DefaultViews::get(true)?, ViewData::new())
    }

    pub fn render_with(&self, view: &str, data: ViewData) -> ViewResult<View> {
        let paginator = super::views::paginator_data(
            self.has_pages(),
            self.previous_page_url(),
            self.next_page_url(),
        );
        super::views::make(view, data, paginator, None)
    }

    pub fn items(&self) -> &[T] {
        &self.items
    }

    pub fn into_items(self) -> Vec<T> {
        self.items
    }

    pub(crate) fn collection_keys(&self) -> Option<&[ArrayKey]> {
        self.keys.as_deref()
    }
    /// Looks up the collection key for an item on the current page.
    pub fn get_by_key(&self, key: impl Into<ArrayKey>) -> Option<&T> {
        let key = key.into().normalized();
        if let Some(keys) = &self.keys {
            return keys
                .iter()
                .position(|candidate| *candidate == key)
                .map(|index| &self.items[index]);
        }
        match key {
            ArrayKey::Integer(index) => usize::try_from(index)
                .ok()
                .and_then(|index| self.items.get(index)),
            ArrayKey::String(_) => None,
        }
    }

    pub const fn per_page(&self) -> u64 {
        self.per_page
    }
    pub const fn current_page(&self) -> u64 {
        self.page
    }
    /// Overrides the look-ahead result when a search engine provides a total.
    pub fn has_more_pages_when(&mut self, more: bool) -> &mut Self {
        self.more = more;
        self
    }

    pub const fn has_more_pages(&self) -> bool {
        self.more
    }
    pub fn has_pages(&self) -> bool {
        self.page > 1 || self.more
    }

    pub fn count(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn is_not_empty(&self) -> bool {
        !self.is_empty()
    }

    pub fn on_first_page(&self) -> bool {
        self.current_page() == 1
    }

    pub fn on_last_page(&self) -> bool {
        !self.has_more_pages()
    }

    pub fn get_options(&self) -> PaginatorOptions<'_> {
        self.links.options(false)
    }

    pub fn get_page_name(&self) -> &str {
        self.page_name()
    }

    pub fn page_name(&self) -> &str {
        &self.links.name
    }

    pub fn set_page_name(&mut self, name: impl Into<String>) -> &mut Self {
        self.links.name = name.into();
        self
    }

    pub fn path(&self) -> &str {
        &self.links.path
    }

    pub fn with_path(mut self, path: impl Into<String>) -> Self {
        self.set_path(path);
        self
    }

    pub fn set_path(&mut self, path: impl Into<String>) -> &mut Self {
        self.links.path = path.into();
        self
    }

    pub fn get_url_range(&self, start: u64, end: u64) -> impl Iterator<Item = (u64, String)> + '_ {
        (start..=end).map(|page| (page, self.url(page)))
    }

    pub fn first_item(&self) -> Option<u64> {
        (!self.items.is_empty()).then(|| {
            (self.page - 1)
                .saturating_mul(self.per_page)
                .saturating_add(1)
        })
    }
    pub fn last_item(&self) -> Option<u64> {
        self.first_item()?.checked_add(self.items.len() as u64 - 1)
    }
    pub fn url(&self, page: u64) -> String {
        self.links.url(Some(&page.max(1).to_string()))
    }
    pub fn next_page_url(&self) -> Option<String> {
        self.more
            .then(|| self.page.checked_add(1).map(|page| self.url(page)))
            .flatten()
    }
    pub fn previous_page_url(&self) -> Option<String> {
        (self.page > 1).then(|| self.url(self.page - 1))
    }
    pub fn appends(mut self, query: impl Serialize) -> Self {
        self.links.append_serialized(query);
        self
    }
    pub fn append_query(&mut self, query: &[(String, String)]) -> &mut Self {
        self.links.appends(query);
        self
    }
    pub fn fragment(&mut self, fragment: Option<&str>) -> &mut Self {
        self.links.fragment = fragment.map(str::to_owned);
        self
    }
    pub fn with_query_string(mut self) -> Self {
        self.links.inherit_query();
        self
    }
    pub fn append_request_query(&mut self) -> &mut Self {
        self.links.with_query_string();
        self
    }
    pub fn map<U>(self, map: impl FnMut(T) -> U) -> SimplePaginator<U> {
        self.map_items(|items| items.into_iter().map(map).collect())
    }
    pub fn through<U>(self, transform: impl FnMut(T) -> U) -> SimplePaginator<U> {
        self.map(transform)
    }

    pub(crate) fn try_map<U, E>(
        self,
        map: impl FnMut(T) -> Result<U, E>,
    ) -> Result<SimplePaginator<U>, E> {
        Ok(SimplePaginator {
            items: self.items.into_iter().map(map).collect::<Result<_, _>>()?,
            keys: self.keys,
            page: self.page,
            per_page: self.per_page,
            links: self.links,
            more: self.more,
        })
    }

    pub(crate) fn map_items<U>(self, map: impl FnOnce(Vec<T>) -> Vec<U>) -> SimplePaginator<U> {
        SimplePaginator {
            items: map(self.items),
            keys: self.keys,
            page: self.page,
            per_page: self.per_page,
            links: self.links,
            more: self.more,
        }
    }
    /// 使用指定数据序列化分页响应，保留当前页的项目范围和链接。
    pub fn serialize_with_data<S: Serializer>(
        &self,
        serializer: S,
        data: &impl Serialize,
    ) -> Result<S::Ok, S::Error> {
        let mut fields = serializer.serialize_map(Some(9))?;
        self.serialize_metadata(&mut fields)?;
        fields.serialize_entry("data", data)?;
        fields.end()
    }

    pub(crate) fn serialize_metadata<S: serde::ser::SerializeMap>(
        &self,
        fields: &mut S,
    ) -> Result<(), S::Error> {
        fields.serialize_entry("current_page", &self.current_page())?;
        fields.serialize_entry("first_page_url", &self.url(1))?;
        fields.serialize_entry("from", &self.first_item())?;
        fields.serialize_entry("next_page_url", &self.next_page_url())?;
        fields.serialize_entry("path", &self.links.path)?;
        fields.serialize_entry("per_page", &self.per_page())?;
        fields.serialize_entry("prev_page_url", &self.previous_page_url())?;
        fields.serialize_entry("to", &self.last_item())
    }
}

impl<M: Model> SimplePaginator<M> {
    pub(crate) fn from_model_query(
        models: crate::database::eloquent::Collection<M>,
        page: u64,
        size: u64,
        links: Links,
    ) -> Self {
        let (items, keys) = models.into_parts();
        let mut paginator = Self::from_query(items, page, size, links);
        paginator.keys = keys.map(|mut keys| {
            keys.truncate(paginator.items.len());
            keys
        });
        paginator
    }
}

impl<T: Serialize> SimplePaginator<T> {
    pub(super) fn serialize_items<S: serde::ser::SerializeMap>(
        &self,
        fields: &mut S,
    ) -> Result<(), S::Error> {
        match &self.keys {
            Some(keys) => fields.serialize_entry(
                "data",
                &Collection::from_entries(keys.iter().zip(&self.items)),
            ),
            None => fields.serialize_entry("data", &self.items),
        }
    }
}

super::paginator_json!(SimplePaginator);

impl<T: Serialize> Serialize for SimplePaginator<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut fields = serializer.serialize_map(Some(9))?;
        self.serialize_metadata(&mut fields)?;
        self.serialize_items(&mut fields)?;
        fields.end()
    }
}
