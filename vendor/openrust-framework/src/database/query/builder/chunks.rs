use futures_util::{Stream, TryStreamExt as _};

use crate::{
    database::{DatabaseCursor, DatabaseError, DatabaseResult, FromRow, Row, Value},
    support::{ArrayKey, Collection},
};

use super::{Builder, Column, ColumnOperation, Conditions, Order, OrderClause};

pub(in crate::database) struct ChunkKey {
    pub column: String,
    pub qualify_source: bool,
    pub alias: String,
    pub descending: bool,
    pub lazy: bool,
}

impl<'connection> Builder<'connection> {
    /// 按需读取有序查询的非空偏移页，保留原有的偏移量和总行数上限。
    #[track_caller]
    pub fn chunk<T: FromRow + Send + 'static>(&self, size: u64) -> DatabaseCursor<'static, Vec<T>> {
        let query = self.native_page_query();
        let stream = async_stream::try_stream! {
            let (mut query, tx) = query?;
            if query.active_orders().is_empty() {
                Err(DatabaseError::InvalidQuery("chunk 需要 order_by，以避免页面重叠"))?;
            }
            if size == 0 {
                Err(DatabaseError::InvalidQuery("chunk 的批大小至少为 1"))?;
            }
            let (offset, mut remaining) = if query.unions.is_empty() {
                (query.offset, query.limit)
            } else {
                (query.union_offset, query.union_limit)
            };
            let mut offset = offset.unwrap_or(0);
            loop {
                let page_size = remaining.map_or(size, |limit| size.min(limit));
                if page_size == 0 {
                    break;
                }
                let page = query.clone_connection_query()?.limit(page_size).offset(offset);
                let rows = page.into_read_query(tx.as_ref()).select_as::<T>().await?;
                let length = rows.len() as u64;
                if length == 0 {
                    break;
                }
                yield rows;
                remaining = remaining.map(|limit| limit - length);
                if length < page_size || remaining == Some(0) {
                    break;
                }
                offset = offset.checked_add(page_size).ok_or(DatabaseError::InvalidQuery("chunk 的偏移量溢出"))?;
            }
        };
        Box::pin(crate::database::events::stream_with_query_caller(
            std::panic::Location::caller(),
            stream,
        ))
    }

    fn native_page_query(&self) -> DatabaseResult<(Builder<'static>, Option<super::Transaction>)> {
        let (mut query, tx) = self.typed_snapshot()?;
        query.prepare_execution()?;
        Ok((query, tx.map(super::Transaction::query_view)))
    }

    /// 按整数键读取非空页。首批使用原偏移量，之后从上一批的边界继续。
    #[track_caller]
    pub fn chunk_by_id<T: FromRow + Send + 'static>(
        &self,
        size: u64,
        key: impl Into<Order>,
    ) -> DatabaseCursor<'static, Vec<T>> {
        let query = self.native_page_query();
        let key = key.into();
        let stream = async_stream::try_stream! {
            let (mut query, tx) = query?;
            if size == 0 {
                Err(DatabaseError::InvalidQuery("chunk_by_id 的批大小至少为 1"))?;
            }
            let OrderClause::Column { column: Column::Identifier(key), direction, .. } = key.0 else {
                Err(DatabaseError::InvalidQuery("chunk_by_id 需要整数键的列名"))?;
                return;
            };
            if key.split('.').any(|part| part.is_empty() || part == "*")
                || super::writes::table_alias(&key).is_some()
            {
                Err(DatabaseError::InvalidQuery("chunk_by_id 需要整数键的列名"))?;
            }
            if !query.unions.is_empty() {
                Err(DatabaseError::InvalidQuery("chunk_by_id 需要单一查询来源，联合查询可用 from_sub 包装"))?;
            }
            let read_key = query.native_page_key(&key, tx.as_ref()).await?;
            let operator = if direction == "desc" { "<" } else { ">" };
            query = query.reorder().order_by_column(&key, &direction).group_predicates();
            let mut remaining = query.limit;
            let mut offset = query.offset.take();
            let mut after = None;
            loop {
                let page_size = remaining.map_or(size, |limit| size.min(limit));
                if page_size == 0 {
                    break;
                }
                let mut page = query.clone_connection_query()?.limit(page_size);
                page.offset = offset.take();
                if let Some(after) = after {
                    page = page.filter(Conditions::default().r#where(&key, operator, after));
                }
                let page = page.into_read_query(tx.as_ref());
                let decode = page.row_mapper::<T>();
                let rows = page.select().await?;
                let length = rows.len() as u64;
                let Some(last) = rows.last() else { break };
                after = Some(match &read_key {
                    NativePageKey::Name(name) => last.try_get::<i64>(name.as_str())?,
                    NativePageKey::Position(position) => last.try_get::<i64>(*position)?,
                });
                yield rows.iter().map(decode).collect::<DatabaseResult<Vec<_>>>()?;
                remaining = remaining.map(|limit| limit - length);
                if length < page_size || remaining == Some(0) {
                    break;
                }
            }
        };
        Box::pin(crate::database::events::stream_with_query_caller(
            std::panic::Location::caller(),
            stream,
        ))
    }

    /// 按需读取整数键分页，每次输出一个解码后的结果。
    #[track_caller]
    pub fn lazy_by_id<T: FromRow + Send + 'static>(
        &self,
        size: u64,
        key: impl Into<Order>,
    ) -> DatabaseCursor<'static, T> {
        flatten_batches(self.chunk_by_id(size, key), |rows| rows)
    }

    async fn native_page_key(
        &self,
        key: &str,
        tx: Option<&super::Transaction>,
    ) -> DatabaseResult<NativePageKey> {
        let name = key.rsplit('.').next().unwrap_or(key);
        let explicit_alias = self.columns.iter().find_map(|column| {
            let (source, output) = named_projection(column)?;
            (source == key && output != name).then_some(output)
        });
        if let Some(alias) = explicit_alias {
            return Ok(NativePageKey::Name(alias.into()));
        }
        if key.contains('.') && !self.joins.is_empty() {
            return self
                .page_projection(true, tx)
                .await?
                .iter()
                .position(|source| projection_matches(source, key, name))
                .map(NativePageKey::Position)
                .ok_or(DatabaseError::InvalidQuery(
                    "chunk_by_id 的限定键必须出现在查询投影中",
                ));
        }
        let output = self.columns.iter().find_map(|column| {
            let (source, output) = named_projection(column)?;
            (source == key
                || source == name
                || (key == name && source.rsplit('.').next() == Some(name)))
            .then_some(output)
        });
        Ok(NativePageKey::Name(output.unwrap_or(name).into()))
    }

    // 由驱动预备独立投影以确定列的位置，保留交给 FromRow 的原查询。
    pub(super) async fn page_projection(
        &self,
        include_renamed: bool,
        tx: Option<&super::Transaction>,
    ) -> DatabaseResult<Vec<String>> {
        let mut probe = self.clone_connection_query()?.new_query();
        probe.source = self.source.clone();
        probe.joins = self.joins.clone();
        probe.use_write = self.use_write || self.lock.is_some();
        let wildcard = [Column::from("*")];
        let selections = if self.columns.is_empty() {
            &wildcard[..]
        } else {
            &self.columns
        };
        let mut projection = Vec::new();
        for column in selections {
            match column {
                Column::Identifier(source) if source == "*" => {
                    for source in std::iter::once(&self.source)
                        .chain(self.joins.iter().map(|join| &join.source))
                    {
                        let qualifier = source.qualifier().ok_or(DatabaseError::InvalidQuery(
                            "确定分页列位置时，通配投影需要具名查询来源",
                        ))?;
                        projection.extend(page_wildcard_columns(&probe, qualifier, tx).await?);
                    }
                }
                Column::Identifier(source) if source.ends_with(".*") => {
                    let qualifier = source.strip_suffix(".*").expect("已确认限定通配投影");
                    projection.extend(page_wildcard_columns(&probe, qualifier, tx).await?);
                }
                Column::Raw(_) => {
                    let count = self
                        .clone_connection_query()?
                        .select([column.clone()])
                        .unordered()
                        .into_read_query(tx)
                        .column_names()
                        .await?
                        .len();
                    projection.resize(projection.len() + count, String::new());
                }
                _ => projection.push(
                    named_projection(column)
                        .filter(|(source, output)| {
                            include_renamed || source.rsplit('.').next() == Some(*output)
                        })
                        .map_or_else(String::new, |(source, _)| source.to_owned()),
                ),
            }
        }
        Ok(projection)
    }

    /// Streams rows from successive offset batches as the caller polls the stream.
    #[track_caller]
    pub fn lazy(mut self, chunk_size: u64) -> DatabaseCursor<'connection, Row> {
        let caller = std::panic::Location::caller();
        let stream = async_stream::try_stream! {
            let mut rows = flatten_batches(self.chunk_pages(chunk_size, true), |rows| rows);
            while let Some(row) = rows.try_next().await? {
                yield row;
            }
        };
        Box::pin(crate::database::events::stream_with_query_caller(
            caller, stream,
        ))
    }

    #[track_caller]
    pub fn lazy_by_id_column(
        self,
        chunk_size: u64,
        column: Option<&str>,
        alias: Option<&str>,
    ) -> DatabaseCursor<'connection, Row> {
        let caller = std::panic::Location::caller();
        let stream = self.lazy_by_key(chunk_size, query_chunk_key(column, alias, false));
        Box::pin(crate::database::events::stream_with_query_caller(
            caller, stream,
        ))
    }

    #[track_caller]
    pub fn lazy_by_id_desc(
        self,
        chunk_size: u64,
        column: Option<&str>,
        alias: Option<&str>,
    ) -> DatabaseCursor<'connection, Row> {
        let caller = std::panic::Location::caller();
        let stream = self.lazy_by_key(chunk_size, query_chunk_key(column, alias, true));
        Box::pin(crate::database::events::stream_with_query_caller(
            caller, stream,
        ))
    }

    fn lazy_by_key(
        mut self,
        chunk_size: u64,
        mut key: ChunkKey,
    ) -> DatabaseCursor<'connection, Row> {
        key.lazy = true;
        Box::pin(async_stream::try_stream! {
            let mut rows = flatten_batches(self.chunk_id_pages(chunk_size, key), |rows| rows);
            while let Some(row) = rows.try_next().await? {
                yield row;
            }
        })
    }

    /// Maps every row while fetching inputs in offset batches.
    #[track_caller]
    pub fn chunk_map<T, Fut>(
        mut self,
        callback: impl FnMut(Row) -> Fut,
        count: u64,
    ) -> impl Future<Output = DatabaseResult<Collection<T>>>
    where
        Fut: Future<Output = DatabaseResult<T>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let rows = flatten_batches(self.chunk_pages(count, false), |rows| rows);
            map_chunk_rows(rows, callback).await
        })
    }

    /// Visits rows in offset batches, with an index local to each batch.
    #[track_caller]
    pub fn each<Fut>(
        mut self,
        callback: impl FnMut(Row, i64) -> Fut,
        count: u64,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let batches = self.chunk_pages(count, false).map_ok(index_rows);
            visit_batches(batches, |_, key| Ok(key), callback).await
        })
    }

    /// Visits rows in ascending key order, with indices spanning all batches.
    #[track_caller]
    pub fn each_by_id<Fut>(
        mut self,
        callback: impl FnMut(Row, i64) -> Fut,
        count: u64,
        column: Option<&str>,
        alias: Option<&str>,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let key = query_chunk_key(column, alias, false);
            let batches = self.chunk_id_pages(count, key).map_ok(index_rows);
            visit_batches(
                batches,
                |batch, key| chunk_index(batch, count, key),
                callback,
            )
            .await
        })
    }

    /// Processes successive batches ordered by a unique, projected key.
    #[track_caller]
    pub fn chunk_by_id_with<Fut>(
        self,
        count: u64,
        callback: impl FnMut(Vec<Row>, u64) -> Fut,
        column: Option<&str>,
        alias: Option<&str>,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        self.ordered_chunk_by_id(count, callback, column, alias, false)
    }

    #[track_caller]
    pub fn chunk_by_id_desc<Fut>(
        self,
        count: u64,
        callback: impl FnMut(Vec<Row>, u64) -> Fut,
        column: Option<&str>,
        alias: Option<&str>,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        self.ordered_chunk_by_id(count, callback, column, alias, true)
    }

    #[track_caller]
    pub fn ordered_chunk_by_id<Fut>(
        mut self,
        count: u64,
        mut callback: impl FnMut(Vec<Row>, u64) -> Fut,
        column: Option<&str>,
        alias: Option<&str>,
        descending: bool,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let key = query_chunk_key(column, alias, descending);
            let mut batches = self.chunk_id_pages(count, key);
            let mut page = 1;
            while let Some(rows) = batches.try_next().await? {
                if !callback(rows, page).await? {
                    return Ok(false);
                }
                page += 1;
            }
            Ok(true)
        })
    }

    pub(in crate::database) fn chunk_id_pages(
        &mut self,
        count: u64,
        key: ChunkKey,
    ) -> DatabaseCursor<'_, Vec<Row>> {
        let alias = key.alias.clone();
        self.chunk_id_pages_with(count, key, move |rows| {
            let length = rows.len();
            let last_id = rows.last().and_then(|last| last.get(&alias)).cloned();
            std::future::ready(Ok((rows, length, last_id)))
        })
    }

    pub(in crate::database) fn chunk_id_pages_with<'a, T, Fut>(
        &'a mut self,
        count: u64,
        mut key: ChunkKey,
        mut map: impl FnMut(Vec<Row>) -> Fut + Send + 'a,
    ) -> DatabaseCursor<'a, T>
    where
        T: Send + 'a,
        Fut: Future<Output = DatabaseResult<(T, usize, Option<Value>)>> + Send + 'a,
    {
        Box::pin(async_stream::try_stream! {
            if count == 0 {
                Err(DatabaseError::InvalidQuery("chunk size must be positive"))?;
            }
            if !self.unions.is_empty() {
                Err(DatabaseError::InvalidQuery("chunkById requires a single query source; wrap the union in a subquery"))?;
            }

            self.prepare_execution()?;
            if key.qualify_source {
                key.column = self.qualify_source_column(&key.column);
            }
            let (direction, operator) = if key.descending { ("desc", "<") } else { ("asc", ">") };
            let unqualified = key.column.rsplit('.').next().expect("column has one component");
            self.orders.retain(|order| {
                !matches!(order, OrderClause::Column { column: Column::Identifier(column), .. }
                    if column == &key.column || (key.qualify_source && column == unqualified))
            });
            self.orders.push(Order::column(Column::Identifier(key.column.clone()), direction, false).0);
            let predicates = std::mem::take(&mut self.predicates);
            let base = if predicates.is_empty() {
                Conditions::default()
            } else {
                Conditions::default().where_nested(|_| predicates)
            };
            let mut remaining = self.limit.unwrap_or(u64::MAX);
            self.predicates = base.clone().where_not_null(&key.column);
            while remaining != 0 {
                let size = count.min(remaining);
                self.limit = Some(size);
                let (sql, bindings) = self.compile(None)?;
                let rows = self.execute(&sql, &bindings).await?;
                let rows = self.apply_after_query_callbacks(rows)?;
                let (batch, length, last_id) = map(rows).await?;
                let length = length as u64;
                if length == 0 {
                    break;
                }
                yield batch;
                if key.lazy && length < count {
                    break;
                }
                // The callback can stop before the missing-key check, including on the last page.
                let last_id = last_id.filter(|value| !matches!(value, Value::Null)).ok_or_else(|| {
                    DatabaseError::InvalidQuery(if key.lazy {
                        "lazyById key is missing from the result"
                    } else {
                        "chunkById key is missing from the result"
                    })
                })?;
                if !key.lazy && length != count {
                    break;
                }
                remaining = remaining.saturating_sub(length);
                self.offset = None;
                self.predicates = base.clone().r#where(&key.column, operator, last_id);
            }
        })
    }
}

enum NativePageKey {
    Name(String),
    Position(usize),
}

pub(super) fn projection_matches(source: &str, qualified: &str, output: &str) -> bool {
    source == qualified
        || source == output
        || source
            .strip_suffix(qualified)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

pub(super) fn named_projection(column: &Column) -> Option<(&str, &str)> {
    match column {
        Column::Identifier(column) => {
            if let Some(alias) = super::writes::table_alias(column) {
                Some((&column[..column.len() - alias.len() - 4], alias))
            } else {
                Some((column, column.rsplit('.').next().unwrap_or(column)))
            }
        }
        Column::Computed(operation) => match operation.0.as_ref() {
            ColumnOperation::Alias { name, operand } => Some((
                named_projection(operand).map_or("", |(source, _)| source),
                name,
            )),
            _ => None,
        },
        Column::Raw(_) => None,
    }
}

async fn page_wildcard_columns(
    probe: &Builder<'static>,
    qualifier: &str,
    tx: Option<&super::Transaction>,
) -> DatabaseResult<Vec<String>> {
    let names = probe
        .clone_connection_query()?
        .select([format!("{qualifier}.*")])
        .into_read_query(tx)
        .column_names()
        .await?;
    Ok(names
        .into_iter()
        .map(|name| format!("{qualifier}.{name}"))
        .collect())
}

fn query_chunk_key(column: Option<&str>, alias: Option<&str>, descending: bool) -> ChunkKey {
    let column = column.unwrap_or("id");
    ChunkKey {
        column: column.into(),
        qualify_source: false,
        alias: alias.unwrap_or(column).into(),
        descending,
        lazy: false,
    }
}

fn index_rows(rows: Vec<Row>) -> impl Iterator<Item = (i64, Row)> {
    (0..).zip(rows)
}

pub(in crate::database) async fn visit_batches<B, T, K, I, Fut>(
    mut batches: impl Stream<Item = DatabaseResult<B>> + Unpin,
    mut index: impl FnMut(u64, K) -> DatabaseResult<I>,
    mut callback: impl FnMut(T, I) -> Fut,
) -> DatabaseResult<bool>
where
    B: IntoIterator<Item = (K, T)>,
    Fut: Future<Output = DatabaseResult<bool>>,
{
    let mut batch = 0;
    while let Some(rows) = batches.try_next().await? {
        for (key, item) in rows {
            if !callback(item, index(batch, key)?).await? {
                return Ok(false);
            }
        }
        batch += 1;
    }
    Ok(true)
}

pub(in crate::database) fn chunk_index(batch: u64, count: u64, key: i64) -> DatabaseResult<i64> {
    let overflow = || DatabaseError::InvalidQuery("eachById index overflow");
    let base = i128::from(batch)
        .checked_mul(i128::from(count))
        .ok_or_else(overflow)?;
    let index = base.checked_add(i128::from(key)).ok_or_else(overflow)?;
    i64::try_from(index).map_err(|_| overflow())
}

pub(in crate::database) fn collection_chunk_index(
    batch: u64,
    count: u64,
    key: ArrayKey,
) -> DatabaseResult<i64> {
    let key = match key {
        ArrayKey::Integer(value) => value,
        ArrayKey::String(value) => value.trim().parse::<i64>().map_err(|_| {
            DatabaseError::InvalidQuery("eachById requires integer collection keys")
        })?,
    };
    chunk_index(batch, count, key)
}

pub(in crate::database) fn flatten_batches<'a, B, I>(
    mut batches: DatabaseCursor<'a, B>,
    mut items: impl FnMut(B) -> I + Send + 'a,
) -> DatabaseCursor<'a, I::Item>
where
    I: IntoIterator,
    B: Send + 'a,
    I::IntoIter: Send + 'a,
    I::Item: Send + 'a,
{
    Box::pin(async_stream::try_stream! {
        while let Some(batch) = batches.try_next().await? {
            for item in items(batch) {
                yield item;
            }
        }
    })
}

pub(in crate::database) async fn map_chunk_rows<T, U, Fut>(
    mut rows: DatabaseCursor<'_, T>,
    mut callback: impl FnMut(T) -> Fut,
) -> DatabaseResult<Collection<U>>
where
    Fut: Future<Output = DatabaseResult<U>>,
{
    let mut output = Collection::default();
    while let Some(row) = rows.try_next().await? {
        output
            .push(callback(row).await?)
            .map_err(|_| DatabaseError::InvalidQuery("chunkMap index overflow"))?;
    }
    Ok(output)
}
