use futures_util::{Stream, TryStreamExt as _};

use crate::{
    database::{DatabaseCursor, DatabaseError, DatabaseResult, Row, Value},
    support::{ArrayKey, Collection},
};

use super::{Builder, Column, Conditions, OrderClause};

pub(in crate::database) struct ChunkKey {
    pub column: String,
    pub qualify_source: bool,
    pub alias: String,
    pub descending: bool,
    pub lazy: bool,
}

impl<'connection> Builder<'connection> {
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
    pub fn lazy_by_id(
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
    pub fn chunk_by_id<Fut>(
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
                !matches!(order, OrderClause::Column(Column::Identifier(column), _)
                    if column == &key.column || (key.qualify_source && column == unqualified))
            });
            self.orders.push(OrderClause::Column(Column::Identifier(key.column.clone()), direction.into()));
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
