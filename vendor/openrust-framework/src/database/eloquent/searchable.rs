use crate::{
    database::{
        Connection, DatabaseError, DatabaseFuture, DatabaseResult, QueryDecode, Value,
        events::with_query_caller,
        query::{FullTextOptions, IntoCondition, Order},
    },
    pagination::{OffsetPage, PageOptions, Paginate, Paginator, SimplePaginator},
};

use super::{Builder, Collection, IntoEager, Model, OrderColumn};

const ENGINE_OPTIONS_UNSUPPORTED: &str = "数据库模型搜索不接受引擎专用选项，请使用 filter 或 limit";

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
    fn searchable_columns() -> &'static [SearchColumn] {
        Self::metadata().search_columns
    }

    fn full_text_options() -> FullTextOptions {
        FullTextOptions::default()
    }

    /// 限定参与搜索的模型，并可为搜索结果指定默认预加载关系。
    fn indexed(query: Builder<'static, Self>) -> Builder<'static, Self> {
        query
    }

    fn search(term: &str) -> DatabaseResult<SearchBuilder<Self>> {
        let mut query = Self::indexed(Self::query()?);
        let postgres = query.bind_source_connection()?.is_postgres();
        Ok(SearchBuilder::new(query, term, postgres))
    }

    fn search_on(connection: &Connection, term: &str) -> SearchBuilder<Self> {
        let query = Self::indexed(Self::query_on(connection));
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
    limit: Option<u64>,
    invalid: Option<String>,
    has_engine_options: bool,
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
            limit: None,
            invalid: None,
            has_engine_options: false,
        }
    }

    pub fn r#where(mut self, column: &str, operator: &str, value: impl Into<Value>) -> Self {
        self.query.r#where(column, operator, value);
        self
    }

    /// 追加一个声明为可筛选的模型字段条件，或按主键筛选。
    pub fn filter(mut self, condition: impl IntoCondition) -> Self {
        let Some(condition) = condition.into_condition() else {
            return self;
        };
        if let Some(error) = condition.binding_failure() {
            return self.reject(error.to_string());
        }
        let Some(column) = condition.search_filter_column() else {
            return self.reject("搜索筛选每次接受一个字段与值的比较、空值判断或列表条件".into());
        };
        if let Err(error) =
            Self::validate_field(column, M::metadata().filterable, "筛选", "filterable")
        {
            return self.reject(error);
        }
        self.query = self.query.filter(condition);
        self
    }

    /// 按声明为可排序的模型字段或主键排序。
    pub fn order_by(mut self, order: impl Into<Order>) -> Self {
        let order = order.into();
        let Some(column) = order.search_sort_column() else {
            return self.reject("搜索排序需要使用模型字段".into());
        };
        if let Err(error) = Self::validate_field(column, M::metadata().sortable, "排序", "sortable")
        {
            return self.reject(error);
        }
        self.query = self.query.order_by(order);
        self.relevance = None;
        self
    }

    /// 通过数据库列名和方向追加排序。
    pub fn order_by_column(mut self, column: &str, direction: &str) -> Self {
        self.query = self.query.order_by_column(column, direction);
        self.relevance = None;
        self
    }

    /// 按模型的可排序字段降序排列。
    pub fn latest(self, column: impl OrderColumn<M>) -> Self {
        self.order_by(
            column
                .into_order_column()
                .unwrap_or_else(Self::default_timestamp)
                .desc(),
        )
    }

    /// 按模型的可排序字段升序排列。
    pub fn oldest(self, column: impl OrderColumn<M>) -> Self {
        self.order_by(
            column
                .into_order_column()
                .unwrap_or_else(Self::default_timestamp)
                .asc(),
        )
    }

    fn default_timestamp() -> crate::database::query::Column {
        M::metadata().created_at.unwrap_or("created_at").into()
    }

    pub fn when(self, condition: bool, configure: impl FnOnce(Self) -> Self) -> Self {
        if condition { configure(self) } else { self }
    }

    pub fn when_some<T>(self, value: Option<T>, configure: impl FnOnce(Self, T) -> Self) -> Self {
        match value {
            Some(value) => configure(self, value),
            None => self,
        }
    }

    fn validate_field(
        column: &str,
        allowed: &[&str],
        operation: &str,
        mark: &str,
    ) -> Result<(), String> {
        let metadata = M::metadata();
        let field = match column.rsplit_once('.') {
            Some((table, field)) if table == metadata.table => field,
            Some(_) => {
                return Err(format!(
                    "搜索只能使用模型表 `{}` 的字段，不能使用 `{column}`",
                    metadata.table
                ));
            }
            None => column,
        };
        if field == metadata.primary_key || allowed.contains(&field) {
            Ok(())
        } else {
            Err(format!(
                "搜索不能使用 `{field}` {operation}，请将该字段声明为 `#[search({mark})]`"
            ))
        }
    }

    fn reject(mut self, message: String) -> Self {
        self.invalid.get_or_insert(message);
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

    /// 为匹配的模型预加载单个关系或一组关系。
    #[track_caller]
    pub fn with(mut self, relations: impl IntoEager<M>) -> Self {
        self.query = self.query.with(relations);
        self
    }

    /// 接受 JSON 对象。非空对象会使数据库搜索在执行时返回不支持错误。
    ///
    /// # Panics
    ///
    /// 传入 JSON 对象以外的值时立即 panic。
    #[track_caller]
    pub fn options(mut self, options: serde_json::Value) -> Self {
        let serde_json::Value::Object(options) = options else {
            panic!("搜索 options 需要 JSON 对象");
        };
        self.has_engine_options |= !options.is_empty();
        self
    }

    /// 限制直接读取的结果数量。分页仍在全部匹配结果中选页。
    #[must_use]
    pub const fn limit(mut self, limit: u64) -> Self {
        self.limit = Some(limit);
        self
    }

    pub fn into_query(self) -> Builder<'static, M> {
        let limit = self.limit;
        let query = self.ordered_query();
        match limit {
            Some(limit) => query.limit(limit),
            None => query,
        }
    }

    fn ordered_query(self) -> Builder<'static, M> {
        let query = match (self.invalid, self.has_engine_options) {
            (Some(error), _) => self
                .query
                .before_query(move |_| Err(DatabaseError::InvalidSearch(error.clone()))),
            (None, true) => self.query.before_query(|_| {
                Err(DatabaseError::UnsupportedOperation(
                    ENGINE_OPTIONS_UNSUPPORTED,
                ))
            }),
            (None, false) => self.query,
        };
        if let Some((columns, term, key)) = self.relevance {
            return query
                .order_by_full_text(columns, term, M::full_text_options())
                .order_by_column(&key, "desc");
        }
        match self.key_order {
            Some(key) => query.order_by_column(&key, "desc"),
            None => query,
        }
    }

    fn snapshot(&self) -> DatabaseResult<Self> {
        Ok(Self {
            query: self.query.snapshot_connection_query()?,
            key_order: self.key_order.clone(),
            relevance: self.relevance.clone(),
            limit: self.limit,
            invalid: self.invalid.clone(),
            has_engine_options: self.has_engine_options,
        })
    }

    /// 捕获当前搜索并按排序返回模型列表。
    #[track_caller]
    pub fn get(&self) -> DatabaseFuture<'static, DatabaseResult<Vec<M>>> {
        let search = self.snapshot();
        Box::pin(with_query_caller(
            std::panic::Location::caller(),
            async move { Ok(search?.get_collection().await?.into_iter().collect()) },
        ))
    }

    /// 返回由模型集合工厂建立的搜索结果集合。
    #[track_caller]
    pub fn get_collection(self) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        self.into_query().get_collection()
    }

    /// 按当前排序读取第一个匹配模型。搜索无匹配时返回 `None`。
    #[track_caller]
    pub fn first(&self) -> DatabaseFuture<'static, DatabaseResult<Option<M>>> {
        let search = self.snapshot();
        Box::pin(with_query_caller(
            std::panic::Location::caller(),
            async move { Ok(search?.limit(1).get_collection().await?.into_iter().next()) },
        ))
    }

    /// 按当前排序读取主键，不装配模型或触发模型检索事件。
    #[track_caller]
    pub fn keys(&self) -> DatabaseFuture<'static, DatabaseResult<Vec<M::Key>>>
    where
        M::Key: QueryDecode,
    {
        let search = self.snapshot();
        Box::pin(with_query_caller(
            std::panic::Location::caller(),
            async move {
                let query = search?.into_query();
                let key = query.qualify_column(M::metadata().primary_key);
                query.to_base()?.pluck(key).await
            },
        ))
    }

    /// 数据库搜索直接执行模型查询，因此没有可返回的搜索引擎响应。
    pub fn raw(&self) -> impl Future<Output = DatabaseResult<serde_json::Value>> + Send + 'static {
        std::future::ready(Err(match &self.invalid {
            Some(error) => DatabaseError::InvalidSearch(error.clone()),
            None if self.has_engine_options => {
                DatabaseError::UnsupportedOperation(ENGINE_OPTIONS_UNSUPPORTED)
            }
            None => DatabaseError::UnsupportedOperation(
                "数据库模型搜索无法读取引擎原始响应，请使用 get 或 keys",
            ),
        }))
    }

    /// 按匹配结果分页并统计总数。分页链接保留当前请求的查询参数。
    #[track_caller]
    pub fn paginate(&self, per_page: u64) -> Paginate<Paginator<M>> {
        let query = self.snapshot().map(Self::ordered_query);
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
            self.ordered_query().paginate_with(options).await
        })
    }

    /// 多读一条匹配结果判断是否有下一页。分页链接保留当前请求的查询参数。
    #[track_caller]
    pub fn simple_paginate(&self, per_page: u64) -> Paginate<SimplePaginator<M>> {
        let query = self.snapshot().map(Self::ordered_query);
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
