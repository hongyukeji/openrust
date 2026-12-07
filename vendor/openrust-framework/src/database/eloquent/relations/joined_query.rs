use std::{fmt, marker::PhantomData, sync::Arc};

use futures_util::TryStreamExt as _;

use crate::{
    database::{
        Connection, DatabaseCursor, DatabaseError, DatabaseResult, Value, events::with_query_caller,
    },
    pagination::{OffsetPage, Paginate, Paginator, SimplePaginator},
};

use super::super::{DeclaredBuilder, JoinRow, Joined, Model, join_row::read_join_row};

type HydratePivot<R> = dyn Fn(&mut R, &Connection) -> DatabaseResult<()> + Send + Sync;

struct JoinedSource<R: Model> {
    query: DeclaredBuilder<R>,
    columns: Arc<[String]>,
    hydrate: Arc<HydratePivot<R>>,
    accessor: &'static str,
}

/// 查询一个父模型的关联记录及其类型化中间表行。
#[must_use]
pub struct JoinedQuery<R: Model, J: JoinRow> {
    source: Result<JoinedSource<R>, Arc<DatabaseError>>,
    row: PhantomData<fn() -> J>,
}

impl<R: Model, J: JoinRow> Clone for JoinedQuery<R, J> {
    fn clone(&self) -> Self {
        let source = self.source.as_ref().map_err(Arc::clone).and_then(|source| {
            Ok(JoinedSource {
                query: source.query.snapshot_connection_query().map_err(Arc::new)?,
                columns: source.columns.clone(),
                hydrate: source.hydrate.clone(),
                accessor: source.accessor,
            })
        });
        Self {
            source,
            row: PhantomData,
        }
    }
}

impl<R: Model, J: JoinRow> fmt::Debug for JoinedQuery<R, J> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("JoinedQuery")
            .field("model", &R::metadata().table)
            .field("join_table", &J::TABLE)
            .finish_non_exhaustive()
    }
}

impl<R: Model, J: JoinRow> JoinedQuery<R, J> {
    pub(super) fn new(
        query: DeclaredBuilder<R>,
        columns: Arc<[String]>,
        hydrate: impl Fn(&mut R, &Connection) -> DatabaseResult<()> + Send + Sync + 'static,
        accessor: &'static str,
    ) -> Self {
        Self {
            source: Ok(JoinedSource {
                query,
                columns,
                hydrate: Arc::new(hydrate),
                accessor,
            }),
            row: PhantomData,
        }
    }

    pub(super) fn invalid(error: DatabaseError) -> Self {
        Self {
            source: Err(Arc::new(error)),
            row: PhantomData,
        }
    }

    /// 添加模型或中间表的筛选、排序、预加载及分页条件。
    pub fn query(mut self, clauses: impl FnOnce(DeclaredBuilder<R>) -> DeclaredBuilder<R>) -> Self {
        self.source = self.source.map(|mut source| {
            source.query = clauses(source.query);
            source
        });
        self
    }

    fn ready(&self) -> DatabaseResult<JoinedSource<R>> {
        let original = self
            .source
            .as_ref()
            .map_err(|error| DatabaseError::RelationQuery(error.clone()))?;
        let query = original.query.clone_query()?.map_relation_query(|query| {
            let query = if query.has_columns() {
                query
            } else {
                query.select([original.query.qualify_column("*")])
            };
            query.add_select(original.columns.iter().map(String::as_str))
        });
        Ok(JoinedSource {
            query,
            columns: original.columns.clone(),
            hydrate: original.hydrate.clone(),
            accessor: original.accessor,
        })
    }

    #[track_caller]
    pub fn get(
        &self,
    ) -> impl Future<Output = DatabaseResult<Vec<Joined<R, J>>>> + Send + use<R, J> {
        self.read(None, false)
    }

    #[track_caller]
    fn read(
        &self,
        key: Option<Value>,
        first_only: bool,
    ) -> impl Future<Output = DatabaseResult<Vec<Joined<R, J>>>> + Send + use<R, J> {
        let source = self.ready();
        with_query_caller(std::panic::Location::caller(), async move {
            let JoinedSource {
                mut query,
                hydrate,
                accessor,
                ..
            } = source?;
            if let Some(key) = key {
                let column = query.qualify_column(R::metadata().primary_key);
                query = query.require_relation_value(&column, key);
            }
            let query = if first_only { query.limit(1) } else { query };
            let models = query
                .get_hydrated(|models, connection| {
                    models
                        .iter_mut()
                        .try_for_each(|model| hydrate(model, connection))
                })
                .await?;
            models
                .into_iter()
                .map(|model| decode_join(model, accessor))
                .collect()
        })
    }

    #[track_caller]
    pub fn first(
        &self,
    ) -> impl Future<Output = DatabaseResult<Option<Joined<R, J>>>> + Send + use<R, J> {
        let rows = self.read(None, true);
        async move { Ok(rows.await?.into_iter().next()) }
    }

    #[track_caller]
    pub fn first_or_fail(
        &self,
    ) -> impl Future<Output = DatabaseResult<Joined<R, J>>> + Send + use<R, J> {
        let row = self.first();
        async move {
            row.await?
                .ok_or(DatabaseError::ModelNotFound(R::metadata().table))
        }
    }

    #[track_caller]
    pub fn find<K: TryInto<Value>>(
        &self,
        key: K,
    ) -> impl Future<Output = DatabaseResult<Option<Joined<R, J>>>> + Send + use<R, J, K>
    where
        K::Error: Into<DatabaseError>,
    {
        let rows: DatabaseResult<_> = key
            .try_into()
            .map(|key| self.read(Some(key), true))
            .map_err(Into::into);
        async move { Ok(rows?.await?.into_iter().next()) }
    }

    #[track_caller]
    pub fn find_or_fail<K: TryInto<Value>>(
        &self,
        key: K,
    ) -> impl Future<Output = DatabaseResult<Joined<R, J>>> + Send + use<R, J, K>
    where
        K::Error: Into<DatabaseError>,
    {
        let row = self.find(key);
        async move {
            row.await?
                .ok_or(DatabaseError::ModelNotFound(R::metadata().table))
        }
    }

    #[track_caller]
    pub fn paginate(&self, per_page: u64) -> Paginate<Paginator<Joined<R, J>>> {
        let source = self.ready();
        let caller = std::panic::Location::caller();
        Paginate::new("page", move |links, requested| {
            Box::pin(with_query_caller(caller, async move {
                let JoinedSource {
                    query,
                    hydrate,
                    accessor,
                    ..
                } = source?;
                let page = OffsetPage::new(requested.as_deref(), per_page);
                query
                    .paginate_selected(page, links, |models, connection| {
                        models
                            .iter_mut()
                            .try_for_each(|model| hydrate(model, connection))
                    })
                    .await?
                    .try_map(|model| decode_join(model, accessor))
            }))
        })
    }

    #[track_caller]
    pub fn simple_paginate(&self, per_page: u64) -> Paginate<SimplePaginator<Joined<R, J>>> {
        let source = self.ready();
        let caller = std::panic::Location::caller();
        Paginate::new("page", move |links, requested| {
            Box::pin(with_query_caller(caller, async move {
                let JoinedSource {
                    query,
                    hydrate,
                    accessor,
                    ..
                } = source?;
                let page = OffsetPage::new(requested.as_deref(), per_page);
                query
                    .simple_paginate_selected(page, links, |models, connection| {
                        models
                            .iter_mut()
                            .try_for_each(|model| hydrate(model, connection))
                    })
                    .await?
                    .try_map(|model| decode_join(model, accessor))
            }))
        })
    }

    #[track_caller]
    pub fn cursor(&self) -> DatabaseCursor<'static, Joined<R, J>> {
        let source = self.ready();
        Box::pin(crate::database::events::stream_with_query_caller(
            std::panic::Location::caller(),
            async_stream::try_stream! {
                let JoinedSource { query, hydrate, accessor, .. } = source?;
                if query.get_eager_loads().has_loads() {
                    Err(DatabaseError::InvalidQuery("中间表游标不支持预加载，请使用 get 或 paginate"))?;
                }
                let mut rows = query.cursor_hydrated(move |model, connection| hydrate(model, connection));
                while let Some(model) = rows.try_next().await? {
                    yield decode_join(model, accessor)?;
                }
            },
        ))
    }
}

fn decode_join<R: Model, J: JoinRow>(mut model: R, accessor: &str) -> DatabaseResult<Joined<R, J>> {
    let join = read_join_row(&model, accessor)?;
    model.unset_relation(accessor);
    Ok(Joined { model, join })
}
