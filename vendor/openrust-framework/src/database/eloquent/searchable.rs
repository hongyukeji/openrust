use crate::{
    database::{
        Connection, DatabaseResult, Value, events::with_query_caller, query::FullTextOptions,
    },
    pagination::{OffsetPage, PageOptions, Paginate, Paginator, SimplePaginator},
};

use super::{Builder, Collection, Model};

/// A database search strategy for an Eloquent column.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SearchColumn {
    Contains(&'static str),
    Prefix(&'static str),
    FullText(&'static str),
}

impl SearchColumn {
    fn name(self) -> &'static str {
        match self {
            Self::Contains(column) | Self::Prefix(column) | Self::FullText(column) => column,
        }
    }
}

/// Opts an Eloquent model into searching its own database columns.
pub trait Searchable: Model {
    fn searchable_columns() -> &'static [SearchColumn];

    fn full_text_options() -> FullTextOptions {
        FullTextOptions::default()
    }

    fn search(term: &str) -> DatabaseResult<SearchBuilder<Self>> {
        let mut query = Self::query()?;
        let postgres = query.bind_source_connection()?.is_postgres();
        Ok(SearchBuilder::new(query, term, postgres))
    }

    fn search_on(connection: &Connection, term: &str) -> SearchBuilder<Self> {
        let query = Self::query_on(connection);
        let postgres = query.source_connection().map_or_else(
            |_| connection.is_postgres(),
            |selected| selected.is_postgres(),
        );
        SearchBuilder::new(query, term, postgres)
    }
}

/// A search against the same table and scopes as the model.
pub struct SearchBuilder<M: Searchable> {
    query: Builder<'static, M>,
    key_order: Option<String>,
    relevance: Option<(Vec<String>, String, String)>,
}

impl<M: Searchable> SearchBuilder<M> {
    fn new(mut query: Builder<'static, M>, term: &str, postgres: bool) -> Self {
        let columns = M::searchable_columns();
        let key = M::metadata().primary_key;
        let qualified_key = query.qualify_column(key);
        let full_text = columns
            .iter()
            .filter_map(|column| match column {
                SearchColumn::FullText(column) => Some(query.qualify_column(column)),
                _ => None,
            })
            .collect::<Vec<_>>();
        let has_term = !term.trim().is_empty();
        if has_term {
            let exact_key = if M::get_incrementing()
                && columns.iter().any(|column| column.name() == key)
                && term.bytes().all(|byte| byte.is_ascii_digit())
            {
                term.parse::<i64>()
                    .map(Value::Integer)
                    .or_else(|_| term.parse::<u64>().map(Value::Unsigned))
                    .ok()
            } else {
                None
            };
            let alternatives = columns
                .iter()
                .filter_map(|column| {
                    if exact_key.is_some() && column.name() == key {
                        return None;
                    }
                    let pattern = match column {
                        SearchColumn::Contains(_) => format!("%{term}%"),
                        SearchColumn::Prefix(_) => format!("{term}%"),
                        SearchColumn::FullText(_) => return None,
                    };
                    Some((query.qualify_column(column.name()), pattern))
                })
                .collect::<Vec<_>>();
            query.where_nested(|mut group| {
                if let Some(value) = exact_key {
                    group = group.or_where(&qualified_key, "=", value);
                }
                for (column, pattern) in alternatives {
                    group = group.or_where_like(&column, &pattern, false);
                }
                if !full_text.is_empty() {
                    let columns = full_text.iter().map(String::as_str).collect::<Vec<_>>();
                    group = group.or_where_full_text_with(&columns, term, M::full_text_options());
                }
                group
            });
        }
        let key_order =
            (full_text.is_empty() || (postgres && !has_term)).then(|| qualified_key.clone());
        let relevance = (postgres && has_term && !full_text.is_empty())
            .then(|| (full_text, term.to_owned(), qualified_key));
        Self {
            query,
            key_order,
            relevance,
        }
    }

    pub fn r#where(mut self, column: &str, operator: &str, value: impl Into<Value>) -> Self {
        self.query.r#where(column, operator, value);
        self
    }

    pub fn order_by(mut self, column: &str, direction: &str) -> Self {
        self.query = self.query.order_by_column(column, direction);
        self.relevance = None;
        self
    }

    pub fn with_trashed(mut self) -> Self {
        self.query = self.query.with_trashed();
        self
    }

    pub fn only_trashed(mut self) -> Self {
        self.query = self.query.only_trashed();
        self
    }

    pub fn into_query(self) -> Builder<'static, M> {
        if let Some((columns, term, key)) = self.relevance {
            return self
                .query
                .order_by_full_text(columns, term, M::full_text_options())
                .order_by_column(&key, "desc");
        }
        match self.key_order {
            Some(key) => self.query.order_by_column(&key, "desc"),
            None => self.query,
        }
    }

    pub async fn get(self) -> DatabaseResult<Collection<M>> {
        self.into_query().get_collection().await
    }

    fn pagination_query(&self) -> DatabaseResult<Builder<'static, M>> {
        Ok(Self {
            query: self.query.snapshot_connection_query()?,
            key_order: self.key_order.clone(),
            relevance: self.relevance.clone(),
        }
        .into_query())
    }

    /// 按匹配结果分页并统计总数。分页链接保留当前请求的查询参数。
    #[track_caller]
    pub fn paginate(&self, per_page: u64) -> Paginate<Paginator<M>> {
        let query = self.pagination_query();
        let caller = std::panic::Location::caller();
        Paginate::new("page", move |links, requested| {
            Box::pin(with_query_caller(caller, async move {
                let page = OffsetPage::new(requested.as_deref(), per_page);
                query?
                    .paginate_selected(page, links, |_, _| Ok(()))
                    .await
                    .map(Paginator::with_query_string)
            }))
        })
    }

    #[track_caller]
    pub fn paginate_with(
        self,
        options: PageOptions<'_>,
    ) -> impl Future<Output = DatabaseResult<Paginator<M>>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.into_query().paginate_with(options).await
        })
    }

    /// 多读一条匹配结果判断是否有下一页。分页链接保留当前请求的查询参数。
    #[track_caller]
    pub fn simple_paginate(&self, per_page: u64) -> Paginate<SimplePaginator<M>> {
        let query = self.pagination_query();
        let caller = std::panic::Location::caller();
        Paginate::new("page", move |links, requested| {
            Box::pin(with_query_caller(caller, async move {
                let page = OffsetPage::new(requested.as_deref(), per_page);
                query?
                    .simple_paginate_selected(page, links, |_, _| Ok(()))
                    .await
                    .map(SimplePaginator::with_query_string)
            }))
        })
    }
}
