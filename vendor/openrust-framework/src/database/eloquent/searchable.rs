use serde_json::{Map, Value as Json};

use crate::{
    database::{
        Connection, DatabaseError, DatabaseFuture, DatabaseResult, QueryDecode, Value,
        events::with_query_caller,
        query::{Conditions, FullTextOptions, IntoCondition, Order, any, col, search},
    },
    pagination::{Links, OffsetPage, PageOptions, Paginate, Paginator, SimplePaginator, lookahead},
    search::{__Declared, __Schema, Field, Filter, Sort, Text},
};

use super::{Builder, Changes, Collection, IntoEager, Model, OrderColumn};

mod remote;
use remote::Remote;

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

    /// 判断模型字段变更是否需要刷新索引。
    fn needs_reindex(&self, changes: &Changes<Self>) -> bool {
        let schema = Self::__search_schema();
        if schema.is_some_and(|schema| {
            schema.custom_document
                || (schema.dimensions.is_some() && self.embedding_input().is_some())
        }) || Self::indexed(Self::__declared_query()).has_search_filters()
        {
            return true;
        }
        changes.columns().any(|column| {
            column == Self::__primary_key()
                || schema.map_or_else(
                    || {
                        Self::searchable_columns()
                            .iter()
                            .any(|field| field.name() == column)
                    },
                    |schema| schema.fields.iter().any(|field| field.name == column),
                )
        })
    }

    /// 为声明了向量维数的模型提供嵌入文本。默认由标记的文本字段构成。
    fn embedding_input(&self) -> Option<String> {
        None
    }

    fn search(term: &str) -> DatabaseResult<SearchBuilder<Self>> {
        let mut query = Self::indexed(Self::query()?);
        let postgres = query.bind_source_connection()?.is_postgres();
        if let Some(schema) = Self::__search_schema() {
            return Ok(SearchBuilder::with_schema(query, term.into(), schema));
        }
        Ok(SearchBuilder::new(query, term, postgres))
    }

    fn search_on(connection: &Connection, term: &str) -> SearchBuilder<Self> {
        let query = Self::indexed(Self::query_on(connection));
        if let Some(schema) = Self::__search_schema() {
            return SearchBuilder::with_schema(query, term.into(), schema);
        }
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
    options: Map<String, Json>,
    declared: Option<DeclaredSearch>,
    mode: Mode,
    similarity: Option<f64>,
    weights: Option<(f64, f64)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Text,
    Semantic,
    Hybrid,
}

#[derive(Clone)]
struct DeclaredSearch {
    terms: String,
    schema: __Schema,
    explicit_order: bool,
    invalid_column: Option<String>,
    filters: Vec<(Conditions, Filter)>,
    orders: Vec<(Order, Option<Sort>)>,
    sql_controls: bool,
}

enum SearchError {
    Invalid(String),
    Unsupported(&'static str),
}

impl SearchError {
    fn to_database_error(&self) -> DatabaseError {
        match self {
            Self::Invalid(message) => DatabaseError::InvalidSearch(message.clone()),
            Self::Unsupported(message) => DatabaseError::UnsupportedOperation(message),
        }
    }
}

impl DeclaredSearch {
    fn text_columns(&self) -> impl Iterator<Item = (&'static str, Text)> {
        self.schema.fields.iter().filter_map(|field| {
            self.schema
                .columns
                .contains(&field.name)
                .then_some((field.name, field.text?))
        })
    }

    fn apply<M: Searchable>(self, mut query: Builder<'static, M>) -> Builder<'static, M> {
        let terms = self.terms.trim();
        if !terms.is_empty() {
            let connection = query.source_connection().ok();
            let driver = connection.as_ref().map(Connection::get_driver_name);
            let native_full_text = matches!(driver, Some("pgsql" | "mysql" | "mariadb"));
            let mut alternatives = Vec::new();
            let mut full_text = Vec::new();
            for (name, matching) in self.text_columns() {
                let column = col(query.qualify_column(name));
                match matching {
                    Text::Prefix => alternatives.push(column.starts_with(terms)),
                    Text::FullText if native_full_text => full_text.push(column),
                    Text::FullText | Text::Contains => alternatives.push(column.contains(terms)),
                }
            }
            if !full_text.is_empty() {
                let relevance = search(full_text, terms);
                if driver == Some("pgsql") && !alternatives.is_empty() {
                    query = mixed_text_search(query, any(alternatives), relevance.clone().into());
                    alternatives = Vec::new();
                } else {
                    alternatives.push(relevance.clone().into());
                }
                if !self.explicit_order {
                    query = query.order_by(relevance);
                }
            }
            if !alternatives.is_empty() {
                query = query.filter(any(alternatives));
            }
        }
        for (condition, _) in self.filters {
            query = query.filter(condition);
        }
        for (order, _) in self.orders {
            query = query.order_by(order);
        }
        let key = query.qualify_column(M::metadata().primary_key);
        query.order_by_column(&key, "desc")
    }
}

fn mixed_text_search<M: Searchable>(
    query: Builder<'static, M>,
    text: Conditions,
    full_text: Conditions,
) -> Builder<'static, M> {
    let key = query.qualify_column(M::metadata().primary_key);
    query.before_query(move |base| base.search_key_union(&key, text.clone(), full_text.clone()))
}

impl<M: Searchable> SearchBuilder<M> {
    #[doc(hidden)]
    pub fn __declared(terms: impl Into<String>) -> Self
    where
        M: __Declared,
    {
        Self::with_schema(
            M::indexed(M::__declared_query()),
            terms.into(),
            __Schema::of::<M>(),
        )
    }

    fn with_schema(query: Builder<'static, M>, terms: String, schema: __Schema) -> Self {
        Self {
            query,
            key_order: None,
            relevance: None,
            limit: None,
            invalid: None,
            options: Map::new(),
            mode: Mode::Text,
            similarity: None,
            weights: None,
            declared: Some(DeclaredSearch {
                terms,
                schema,
                explicit_order: false,
                invalid_column: None,
                filters: Vec::new(),
                orders: Vec::new(),
                sql_controls: false,
            }),
        }
    }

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
            let has_text = exact_key.is_some() || !alternatives.is_empty();
            let text = |mut group: Conditions| {
                if let Some(value) = exact_key {
                    group = group.or_where(&qualified_key, "=", value);
                }
                for (column, pattern) in alternatives {
                    group = group.or_where_like(&column, &pattern, false);
                }
                group
            };
            let columns = full_text.iter().map(String::as_str).collect::<Vec<_>>();
            if postgres && !columns.is_empty() && has_text {
                query = mixed_text_search(
                    query,
                    Conditions::default().where_nested(text),
                    Conditions::default().where_full_text_with(
                        &columns,
                        term,
                        M::full_text_options(),
                    ),
                );
            } else {
                query.where_nested(|group| {
                    let group = text(group);
                    if columns.is_empty() {
                        group
                    } else {
                        group.or_where_full_text_with(&columns, term, M::full_text_options())
                    }
                });
            }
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
            options: Map::new(),
            declared: None,
            mode: Mode::Text,
            similarity: None,
            weights: None,
        }
    }

    pub fn r#where(mut self, column: &str, operator: &str, value: impl Into<Value>) -> Self {
        self.query.r#where(column, operator, value);
        if let Some(declared) = &mut self.declared {
            declared.sql_controls = true;
        }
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
        let Some(mut filter) = condition.search_filter() else {
            return self.reject("搜索筛选每次接受一个字段与值的比较、空值判断或列表条件".into());
        };
        let field = match self.validate_field(
            &filter.field,
            M::metadata().filterable,
            |field| field.filter,
            "筛选",
            "filterable",
        ) {
            Ok(field) => field,
            Err(error) => return self.reject(error),
        };
        if let Some(declared) = &mut self.declared {
            filter.field = field.to_owned();
            declared.filters.push((condition, filter));
        } else {
            self.query = self.query.filter(condition);
        }
        self
    }

    /// 按声明为可排序的模型字段或主键排序。
    pub fn order_by(mut self, order: impl Into<Order>) -> Self {
        let order = order.into();
        let Some((column, descending)) = order.search_sort() else {
            return self.reject("搜索排序需要使用模型字段".into());
        };
        let field = match self.validate_field(
            column,
            M::metadata().sortable,
            |field| field.sort,
            "排序",
            "sortable",
        ) {
            Ok(field) => field.to_owned(),
            Err(error) => return self.reject(error),
        };
        self.relevance = None;
        if let Some(declared) = &mut self.declared {
            declared.explicit_order = true;
            declared
                .orders
                .push((order, Some(Sort { field, descending })));
        } else {
            self.query = self.query.order_by(order);
        }
        self
    }

    /// 通过数据库列名和方向追加排序。
    pub fn order_by_column(mut self, column: &str, direction: &str) -> Self {
        self.relevance = None;
        if let Some(declared) = &mut self.declared {
            declared.explicit_order = true;
            declared.sql_controls = true;
            declared
                .orders
                .push((Order::column(col(column), direction, false), None));
        } else {
            self.query = self.query.order_by_column(column, direction);
        }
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

    fn validate_field<'a>(
        &mut self,
        column: &'a str,
        allowed: &[&str],
        marked: impl Fn(&Field) -> bool,
        operation: &str,
        mark: &str,
    ) -> Result<&'a str, String> {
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
        let permitted = self.declared.as_ref().map_or_else(
            || allowed.contains(&field),
            |declared| {
                declared
                    .schema
                    .fields
                    .iter()
                    .any(|spec| spec.name == field && marked(spec))
            },
        );
        if field == metadata.primary_key {
            return Ok(field);
        }
        if !permitted {
            return Err(format!(
                "搜索不能使用 `{field}` {operation}，请将该字段声明为 `#[search({mark})]`"
            ));
        }
        if let Some(declared) = &mut self.declared
            && !declared.schema.columns.contains(&field)
        {
            declared.invalid_column.get_or_insert_with(|| {
                format!(
                    "数据库搜索无法使用 `{field}` {operation}，该搜索文档字段不是 `{}` 的数据库列",
                    metadata.table
                )
            });
        }
        Ok(field)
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

    /// 将 JSON 对象中的键合并到引擎请求。非空设置只用于外部引擎。
    ///
    /// # Panics
    ///
    /// 传入 JSON 对象以外的值时立即 panic。
    #[track_caller]
    pub fn options(mut self, options: serde_json::Value) -> Self {
        let serde_json::Value::Object(options) = options else {
            panic!("搜索 options 需要 JSON 对象");
        };
        self.options.extend(options);
        self
    }

    /// 限制直接读取的结果数量。分页仍在全部匹配结果中选页。
    #[must_use]
    pub const fn limit(mut self, limit: u64) -> Self {
        self.limit = Some(limit);
        self
    }

    /// 按查询文本与文档向量的相似度排序。
    pub const fn semantic(mut self) -> Self {
        self.mode = Mode::Semantic;
        self
    }

    /// 结合文本排名和向量相似度排名。
    pub const fn hybrid(mut self) -> Self {
        self.mode = Mode::Hybrid;
        self
    }

    /// 设置语义匹配的最低相似度，范围为 0 到 1。
    pub const fn min_similarity(mut self, similarity: f64) -> Self {
        self.similarity = Some(similarity);
        self
    }

    /// 设置混合搜索中文本和语义排名的相对权重。
    pub const fn weights(mut self, text: f64, semantic: f64) -> Self {
        self.weights = Some((text, semantic));
        self
    }

    fn validate_ranking(&self) -> DatabaseResult<()> {
        let invalid = |message: &str| Err(DatabaseError::InvalidSearch(message.into()));
        if let Some(similarity) = self.similarity {
            if self.mode == Mode::Text {
                return invalid("min_similarity 仅用于语义或混合搜索");
            }
            if !(0.0..=1.0).contains(&similarity) {
                return invalid("搜索相似度必须在 0 到 1 之间");
            }
        }
        if let Some((text, semantic)) = self.weights {
            if self.mode != Mode::Hybrid {
                return invalid("weights 仅用于混合搜索");
            }
            if !text.is_finite() || !semantic.is_finite() || text <= 0.0 || semantic <= 0.0 {
                return invalid("混合搜索权重必须为有限正数");
            }
        }
        if self.mode != Mode::Text
            && self
                .declared
                .as_ref()
                .is_some_and(|search| search.explicit_order)
        {
            return invalid("语义和混合搜索按相似度排名，请移除字段排序");
        }
        Ok(())
    }

    pub fn into_query(self) -> Builder<'static, M> {
        if self.mode != Mode::Text {
            return self.query.before_query(|_| {
                Err(DatabaseError::UnsupportedOperation(
                    "语义和混合搜索需要异步准备，请使用 get、keys 或分页",
                ))
            });
        }
        if self.remote().is_some() {
            return self.query.before_query(|_| {
                Err(DatabaseError::UnsupportedOperation(
                    "外部引擎搜索无法转换成数据库查询",
                ))
            });
        }
        self.limited_database_query()
    }

    fn limited_database_query(self) -> Builder<'static, M> {
        let limit = self.limit;
        let query = self.ordered_query();
        match limit {
            Some(limit) => query.limit(limit),
            None => query,
        }
    }

    async fn ranked_models(
        query: Builder<'static, M>,
        keys: Vec<Value>,
        offset: Option<u64>,
        limit: u64,
    ) -> DatabaseResult<Collection<M>> {
        let start = offset
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(usize::MAX);
        if start >= keys.len() || limit == 0 {
            return Ok(M::new_collection(Vec::new()));
        }
        let keys = keys
            .into_iter()
            .skip(start)
            .take(usize::try_from(limit).unwrap_or(usize::MAX))
            .collect();
        Self::load_keys(query, keys).await
    }

    async fn load_keys(
        mut base: Builder<'static, M>,
        keys: Vec<Value>,
    ) -> DatabaseResult<Collection<M>> {
        let column = base.qualify_column(M::__primary_key());
        base.where_in(&column, keys.clone());
        base.reorder()
            .in_order_of(column.as_str(), keys)
            .get_collection()
            .await
    }

    // 混合排名已包含完整的主键序列；仅加载模型时才需要回表。
    async fn database_ranking(self) -> DatabaseResult<(Builder<'static, M>, Option<Vec<Value>>)> {
        if self.mode == Mode::Text {
            return Ok((self.ordered_query(), None));
        }
        if let Some(error) = self.database_error() {
            return Err(error.to_database_error());
        }
        let declared = self.declared.as_ref().ok_or_else(|| {
            DatabaseError::InvalidSearch(
                "语义和混合搜索需要模型声明 embedding(dimensions = N)".into(),
            )
        })?;
        let index = (declared.schema.index)();
        let dimensions = index.dimensions.ok_or_else(|| {
            DatabaseError::InvalidSearch(
                "语义和混合搜索需要模型声明 embedding(dimensions = N)".into(),
            )
        })?;
        let connection = self.query.source_connection()?;
        let vector = crate::search::embed_on(
            &connection,
            index.model,
            dimensions,
            vec![declared.terms.clone()],
        )
        .await?
        .pop()
        .expect("嵌入函数已校验结果数量");

        let mut meaning = self.query.snapshot_connection_query()?.reorder();
        for (condition, _) in &declared.filters {
            meaning = meaning.filter(condition.clone());
        }
        let embedding = meaning.qualify_column(crate::search::semantic::EMBEDDING_COLUMN);
        let key = meaning.qualify_column(M::__primary_key());
        let vector = vector
            .iter()
            .map(|value| f64::from(*value))
            .collect::<Vec<_>>();
        let meaning = meaning
            .where_vector_similar_to(
                col(embedding),
                &vector,
                self.similarity.unwrap_or(0.4),
                true,
            )?
            .order_by_column(&key, "desc");
        if self.mode == Mode::Semantic {
            return Ok((meaning, None));
        }

        let text = declared
            .clone()
            .apply(self.query.snapshot_connection_query()?.reorder());
        let (text, meaning) = futures_util::try_join!(
            text.limit(crate::search::DATABASE_VECTOR_CANDIDATES)
                .to_base()?
                .pluck_values(&key),
            meaning
                .limit(crate::search::DATABASE_VECTOR_CANDIDATES)
                .to_base()?
                .pluck_values(&key),
        )?;
        let (text_weight, semantic_weight) = self.weights.unwrap_or((1.0, 1.0));
        let keys = crate::search::semantic::fuse(
            declared.schema,
            &text,
            &meaning,
            text_weight,
            semantic_weight,
        )?;
        Ok((self.query, Some(keys)))
    }

    fn ordered_query(self) -> Builder<'static, M> {
        if let Some(error) = self.database_error() {
            return self
                .query
                .before_query(move |_| Err(error.to_database_error()));
        }
        if let Some(declared) = self.declared {
            return declared.apply(self.query);
        }
        let query = self.query;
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
            options: self.options.clone(),
            declared: self.declared.clone(),
            mode: self.mode,
            similarity: self.similarity,
            weights: self.weights,
        })
    }

    fn database_error(&self) -> Option<SearchError> {
        if let Err(DatabaseError::InvalidSearch(message)) = self.validate_ranking() {
            return Some(SearchError::Invalid(message));
        }
        if let Some(error) = &self.invalid {
            return Some(SearchError::Invalid(error.clone()));
        }
        if !self.options.is_empty() {
            return Some(SearchError::Unsupported(ENGINE_OPTIONS_UNSUPPORTED));
        }
        if let Some(declared) = &self.declared {
            if let Some(error) = &declared.invalid_column {
                return Some(SearchError::Invalid(error.clone()));
            }
            if self.mode != Mode::Semantic && declared.text_columns().next().is_none() {
                return Some(SearchError::Invalid(format!(
                    "模型表 `{}` 没有可用于搜索的文本列",
                    M::metadata().table
                )));
            }
        }
        None
    }

    fn remote(&self) -> Option<Remote> {
        self.declared.as_ref()?;
        Remote::configured(&self.query)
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
        with_query_caller(std::panic::Location::caller(), async move {
            let Some(remote) = self.remote() else {
                let limit = self.limit;
                let (query, ranking) = self.database_ranking().await?;
                if let Some(keys) = ranking {
                    return Self::ranked_models(query, keys, Some(0), limit.unwrap_or(u64::MAX))
                        .await;
                }
                return match limit {
                    Some(limit) => query.limit(limit).get_collection().await,
                    None => query.get_collection().await,
                };
            };
            let hits = remote.hits(&self, 0, self.limit, false).await?;
            remote::load(self.query, hits).await
        })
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
                let search = search?;
                if let Some(remote) = search.remote() {
                    let schema = search
                        .declared
                        .as_ref()
                        .expect("外部搜索需要模型声明")
                        .schema;
                    return remote
                        .hits(&search, 0, search.limit, false)
                        .await?
                        .keys
                        .into_iter()
                        .map(|key| {
                            crate::search::lookup_key(schema, key)
                                .and_then(M::Key::decode_query_value)
                        })
                        .collect();
                }
                let limit = search.limit;
                let (query, ranking) = search.database_ranking().await?;
                if let Some(mut keys) = ranking {
                    if let Some(limit) = limit {
                        keys.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
                    }
                    return keys.into_iter().map(M::Key::decode_query_value).collect();
                }
                let query = match limit {
                    Some(limit) => query.limit(limit),
                    None => query,
                };
                let key = query.qualify_column(M::metadata().primary_key);
                query.to_base()?.pluck(key).await
            },
        ))
    }

    /// 读取外部引擎的原始响应，无需装配模型。
    #[track_caller]
    pub fn raw(&self) -> impl Future<Output = DatabaseResult<serde_json::Value>> + Send + 'static {
        let search = self.snapshot();
        with_query_caller(std::panic::Location::caller(), async move {
            let search = search?;
            if let Some(remote) = search.remote() {
                return Ok(remote.hits(&search, 0, search.limit, false).await?.raw);
            }
            Err(search.database_error().map_or(
                DatabaseError::UnsupportedOperation(
                    "数据库模型搜索无法读取引擎原始响应，请使用 get 或 keys",
                ),
                |error| error.to_database_error(),
            ))
        })
    }

    /// 按匹配结果分页并统计总数。分页链接保留当前请求的查询参数。
    #[track_caller]
    pub fn paginate(&self, per_page: u64) -> Paginate<Paginator<M>> {
        let query = self.snapshot();
        let caller = std::panic::Location::caller();
        Paginate::new("page", move |links, requested| {
            Box::pin(with_query_caller(caller, async move {
                let page = OffsetPage::new(requested.as_deref(), per_page);
                let query = query?;
                if let Some(remote) = query.remote() {
                    return query
                        .engine_page(remote, page, links, None)
                        .await
                        .map(Paginator::with_query_string);
                }
                let (query, ranking) = query.database_ranking().await?;
                if let Some(keys) = ranking {
                    let total = keys.len() as u64;
                    let models =
                        Self::ranked_models(query, keys, page.offset(), page.limit()).await?;
                    return Ok(Paginator::from_model_query(
                        models,
                        total,
                        page.number,
                        page.size,
                        links,
                    )
                    .with_query_string());
                }
                query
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
            let Some(remote) = self.remote() else {
                let (query, ranking) = self.database_ranking().await?;
                let Some(keys) = ranking else {
                    return query.paginate_with(options).await;
                };
                let page = options.resolve_page();
                let total = options.resolve_total()?.unwrap_or(keys.len() as u64);
                let size = crate::pagination::page_size(
                    options
                        .resolve_per_page(total)?
                        .or(Some(M::metadata().per_page)),
                )?;
                let offset = crate::pagination::page_offset(page, size)?;
                let models = Self::ranked_models(
                    query.select_page_columns(options.columns),
                    keys,
                    (total != 0).then_some(offset),
                    size,
                )
                .await?;
                return Ok(Paginator::from_model_query(
                    models,
                    total,
                    page,
                    size,
                    Links::current(options.page_name),
                ));
            };
            let mut search = self;
            let page = options.resolve_page().to_string();
            let mut total = options.resolve_total()?;
            if options.per_page_using.is_some() && total.is_none() {
                total = Some(remote.hits(&search, 0, Some(0), true).await?.total);
            }
            let size = options
                .resolve_per_page(total.unwrap_or_default())?
                .unwrap_or(M::metadata().per_page);
            search.query = search.query.select(options.columns.iter().copied());
            search
                .engine_page(
                    remote,
                    OffsetPage::new(Some(&page), size),
                    Links::current(options.page_name),
                    total,
                )
                .await
        })
    }

    /// 多读一条匹配结果判断是否有下一页。分页链接保留当前请求的查询参数。
    #[track_caller]
    pub fn simple_paginate(&self, per_page: u64) -> Paginate<SimplePaginator<M>> {
        let query = self.snapshot();
        let caller = std::panic::Location::caller();
        Paginate::new("page", move |links, requested| {
            Box::pin(with_query_caller(caller, async move {
                let page = OffsetPage::new(requested.as_deref(), per_page);
                let query = query?;
                if let Some(remote) = query.remote() {
                    remote.validate(&query)?;
                    let models = match page.offset() {
                        Some(offset) => {
                            let hits = remote
                                .hits(&query, offset, Some(lookahead(page.size)), false)
                                .await?;
                            remote::load(query.query, hits).await?
                        }
                        None => M::new_collection(Vec::new()),
                    };
                    return Ok(SimplePaginator::from_model_query(
                        models,
                        page.number,
                        page.size,
                        links,
                    )
                    .with_query_string());
                }
                let (query, ranking) = query.database_ranking().await?;
                if let Some(keys) = ranking {
                    let models =
                        Self::ranked_models(query, keys, page.offset(), lookahead(page.size))
                            .await?;
                    return Ok(SimplePaginator::from_model_query(
                        models,
                        page.number,
                        page.size,
                        links,
                    )
                    .with_query_string());
                }
                query
                    .simple_paginate_selected(page, links, |_, _| Ok(()))
                    .await
                    .map(SimplePaginator::with_query_string)
            }))
        })
    }

    async fn engine_page(
        self,
        remote: Remote,
        page: OffsetPage,
        links: Links,
        total: Option<u64>,
    ) -> DatabaseResult<Paginator<M>> {
        remote.validate(&self)?;
        let hits = match (page.offset(), total) {
            (Some(offset), Some(total)) if offset >= total => {
                crate::search::Hits::new(Vec::new(), total)
            }
            (Some(offset), _) => {
                remote
                    .hits(&self, offset, Some(page.limit()), total.is_none())
                    .await?
            }
            (None, Some(total)) => crate::search::Hits::new(Vec::new(), total),
            (None, None) => remote.hits(&self, 0, Some(0), true).await?,
        };
        let total = total.unwrap_or(hits.total);
        let models = remote::load(self.query, hits).await?;
        Ok(Paginator::from_model_query(
            models,
            total,
            page.number,
            page.size,
            links,
        ))
    }
}
