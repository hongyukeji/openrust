use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
    time::Duration,
};

use futures_util::TryStreamExt as _;

use crate::{
    Result,
    cache::Cache,
    contracts::{config::Repository, container::Container as _, foundation::Application as _},
    database::{
        Connection, DatabaseFuture, DatabaseResult, Db, Transaction, Value,
        eloquent::{
            Builder, Changes,
            concerns::{ModelEvent, ModelEventListener, ModelEventResponse},
        },
    },
    foundation::Application,
    support::facades::{application_scope, current_container},
};

use super::{__Declared, __Registration, __Schema, Index, Searchable, engine, lookup_key, queued};

const CHUNK: usize = 500;

pub(super) type Import = fn(
    Option<Arc<dyn engine::ErasedEngine>>,
    Arc<dyn Repository>,
    bool,
) -> DatabaseFuture<'static, Result<u64>>;

pub(super) fn import<M: Searchable + __Declared>(
    engine: Option<Arc<dyn engine::ErasedEngine>>,
    config: Arc<dyn Repository>,
    fresh: bool,
) -> DatabaseFuture<'static, Result<u64>> {
    Box::pin(async move {
        ensure_embeddings_supported::<M>()?;
        let Some(engine) = engine else {
            return Ok(0);
        };
        let index = Index::of::<M>();
        if fresh {
            engine.flush(&index).await?;
        }
        let queued = queued::enabled(config.as_ref());
        let query = M::indexed(M::query()?).use_write_pdo();
        let mut pages = query
            .lazy_by_id_column(CHUNK as u64, None, None)
            .try_chunks(CHUNK);
        let mut rows = 0;
        while let Some(models) = pages.try_next().await.map_err(|error| error.1)? {
            rows += models.len() as u64;
            if queued {
                let connection = models[0].get_connection()?;
                let keys = models
                    .iter()
                    .map(M::__update_key)
                    .collect::<DatabaseResult<Vec<_>>>()?;
                queued::dispatch::<M>(config.as_ref(), &index, &connection, &keys, false).await?;
            } else {
                let documents = models.iter().map(M::__document).collect::<Vec<_>>();
                engine.upsert(&index, &documents).await?;
            }
        }
        Ok(rows)
    })
}

tokio::task_local! {
    static MUTED: ();
}

/// 暂停当前异步作用域内的模型自动索引同步。
pub async fn without_syncing<T>(callback: impl AsyncFnOnce() -> Result<T>) -> Result<T> {
    MUTED.scope((), callback()).await
}

/// 按当前模型主键或查询重新读取记录，并同步其搜索文档。
pub async fn sync<M: Searchable + __Declared>(rows: impl IntoSync<M>) -> Result<()> {
    let rows = rows.__keys().await?;
    let Some(container) = rows.first().and_then(|row| {
        Connection::model_container(Some(&row.connection)).or_else(current_container)
    }) else {
        return Ok(());
    };
    application_scope(container.clone(), sync_selected::<M>(container, rows)).await
}

async fn sync_selected<M: Searchable + __Declared>(
    container: std::sync::Arc<crate::container::Container>,
    rows: Vec<SyncKey>,
) -> Result<()> {
    let config = container.make::<dyn Repository>()?;
    let (driver, _) = engine::configured(config.as_ref());
    if driver == "discard" {
        return Ok(());
    }
    ensure_embeddings_supported::<M>()?;
    if driver == "database" {
        return Ok(());
    }
    let index = Index::of::<M>();
    let mut groups = BTreeMap::new();
    for row in rows {
        let name = row.connection.get_name().to_owned();
        let (_, keys) = groups
            .entry(name)
            .or_insert_with(|| (row.connection, Vec::new()));
        keys.push(row.key);
    }
    for (connection, keys) in groups.values() {
        for chunk in keys.chunks(CHUNK) {
            if queued::enabled(config.as_ref()) {
                queued::dispatch::<M>(config.as_ref(), &index, connection, chunk, false).await?;
            } else if let Some(engine) = engine::current(container.clone()).await? {
                write::<M>(engine.as_ref(), &index, connection, chunk.to_vec()).await?;
            }
        }
    }
    Ok(())
}

/// 可以提交给 `search::sync` 的模型、模型列表或 Eloquent 查询。
pub trait IntoSync<M: Searchable + __Declared> {
    #[doc(hidden)]
    fn __keys(self) -> DatabaseFuture<'static, Result<Vec<SyncKey>>>;
}

#[doc(hidden)]
pub struct SyncKey {
    key: Value,
    connection: Connection,
}

fn keys<'a, M: Searchable>(
    models: impl IntoIterator<Item = &'a M>,
) -> DatabaseFuture<'static, Result<Vec<SyncKey>>> {
    let selected = models
        .into_iter()
        .map(|model| {
            Ok(SyncKey {
                key: model.__update_key()?,
                connection: model.get_connection()?,
            })
        })
        .collect();
    Box::pin(async move { selected })
}

impl<M: Searchable + __Declared> IntoSync<M> for M {
    fn __keys(self) -> DatabaseFuture<'static, Result<Vec<SyncKey>>> {
        keys([&self])
    }
}

impl<M: Searchable + __Declared> IntoSync<M> for &M {
    fn __keys(self) -> DatabaseFuture<'static, Result<Vec<SyncKey>>> {
        keys([self])
    }
}

impl<M: Searchable + __Declared> IntoSync<M> for Vec<M> {
    fn __keys(self) -> DatabaseFuture<'static, Result<Vec<SyncKey>>> {
        keys(&self)
    }
}

impl<M: Searchable + __Declared> IntoSync<M> for &[M] {
    fn __keys(self) -> DatabaseFuture<'static, Result<Vec<SyncKey>>> {
        keys(self)
    }
}

impl<M: Searchable + __Declared> IntoSync<M> for &Vec<M> {
    fn __keys(self) -> DatabaseFuture<'static, Result<Vec<SyncKey>>> {
        keys(self)
    }
}

impl<M: Searchable + __Declared, Mode: 'static> IntoSync<M> for Builder<'static, M, Mode> {
    fn __keys(self) -> DatabaseFuture<'static, Result<Vec<SyncKey>>> {
        Box::pin(async move {
            let key = self.qualify_column(M::__primary_key());
            let query = self.to_base()?;
            let connection = query.get_connection()?;
            Ok(query
                .pluck_values(&key)
                .await?
                .into_iter()
                .map(|key| SyncKey {
                    key,
                    connection: connection.clone(),
                })
                .collect())
        })
    }
}

pub(crate) fn listen(application: &Application) -> Result<()> {
    let config = application.configuration_repository()?;
    let runtime = application.container().make::<engine::Runtime>()?;
    runtime.validate(config.as_ref())?;
    let (driver, _) = engine::configured(config.as_ref());
    if !matches!(driver.as_str(), "database" | "discard") {
        application
            .container()
            .make::<crate::queue::QueueManager>()?
            .register(queued::NAME, std::sync::Arc::new(queued::Worker))?;
        for registration in inventory::iter::<__Registration> {
            (registration.listen)(application)?;
        }
    }
    Ok(())
}

const EVENTS: [ModelEvent; 4] = [
    ModelEvent::Created,
    ModelEvent::Updated,
    ModelEvent::Deleted,
    ModelEvent::Restored,
];

pub(super) fn listen_to<M: Searchable + __Declared>(
    application: &Application,
) -> DatabaseResult<()> {
    application
        .container()
        .make::<crate::database::eloquent::ModelEvents>()?
        .listen_to::<M>(&EVENTS, Listener);
    Ok(())
}

struct Listener;

fn selected_keys<M: Searchable>(event: ModelEvent, model: &M) -> DatabaseResult<Vec<Value>> {
    if MUTED.try_with(|()| ()).is_ok() {
        return Ok(Vec::new());
    }
    let key = model.__update_key()?;
    if event != ModelEvent::Updated {
        return Ok(vec![key]);
    }
    let changed = model.state().get_changes();
    let changes = Changes::columns_only(
        M::__declared_columns()
            .iter()
            .copied()
            .filter(|name| changed.contains_key(*name))
            .collect(),
    );
    if !model.needs_reindex(&changes) {
        return Ok(Vec::new());
    }
    if changes.columns().any(|column| column == M::__primary_key())
        && let Some(old) = model.state().get_original().get(M::__primary_key())
        && old != &key
    {
        return Ok(vec![old.clone(), key]);
    }
    Ok(vec![key])
}

fn observed_keys<M: Searchable + __Declared>(event: ModelEvent, model: &M) -> Vec<Value> {
    selected_keys(event, model).unwrap_or_else(|error| {
        report_sync_error::<M>(error.into());
        Vec::new()
    })
}

impl<M: Searchable + __Declared> ModelEventListener<M> for Listener {
    fn handle<'a>(
        &'a self,
        event: ModelEvent,
        model: &'a mut M,
        connection: &'a Connection,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            let keys = observed_keys(event, model);
            if !keys.is_empty() {
                let target = connection.clone();
                Db::after_commit_on(Some(connection), move || async move {
                    sync_written::<M>(target, keys).await;
                    Ok(())
                })
                .await?;
            }
            Ok(ModelEventResponse::Continue)
        })
    }

    fn handle_in_transaction<'a>(
        &'a self,
        event: ModelEvent,
        model: &'a mut M,
        transaction: &'a mut Transaction,
    ) -> DatabaseFuture<'a, DatabaseResult<ModelEventResponse>> {
        Box::pin(async move {
            let keys = observed_keys(event, model);
            if !keys.is_empty() {
                let connection = transaction.query_connection().clone();
                transaction.after_commit(move || {
                    Box::pin(async move {
                        sync_written::<M>(connection, keys).await;
                        Ok(())
                    })
                })?;
            }
            Ok(ModelEventResponse::Continue)
        })
    }
}

async fn sync_written<M: Searchable + __Declared>(connection: Connection, keys: Vec<Value>) {
    if keys.is_empty() {
        return;
    }
    let Some(container) = Connection::model_container(Some(&connection)) else {
        return;
    };
    let run = application_scope(container.clone(), async {
        ensure_embeddings_supported::<M>()?;
        let config = container.make::<dyn Repository>()?;
        let index = Index::of::<M>();
        if queued::enabled(config.as_ref()) {
            for key in keys {
                queued::dispatch::<M>(config.as_ref(), &index, &connection, &[key], true).await?;
            }
            return Ok(());
        }
        let Some(engine) = engine::current(container).await? else {
            return Ok(());
        };
        for key in keys {
            write_one::<M>(engine.as_ref(), &index, &connection, key, true).await?;
        }
        Ok::<(), crate::Error>(())
    })
    .await;
    if let Err(error) = run {
        report_sync_error::<M>(error);
    }
}

pub(super) fn sync_queued<M: Searchable + __Declared>(
    connection: Connection,
    keys: Vec<serde_json::Value>,
) -> DatabaseFuture<'static, Result<bool>> {
    Box::pin(async move {
        let Some(container) = current_container() else {
            return Err(crate::fail("搜索队列任务缺少应用作用域"));
        };
        ensure_embeddings_supported::<M>()?;
        let Some(engine) = engine::current(container).await? else {
            return Ok(true);
        };
        let index = Index::of::<M>();
        let schema = __Schema::of::<M>();
        let mut keys = keys
            .into_iter()
            .map(|key| lookup_key(schema, key))
            .collect::<DatabaseResult<Vec<_>>>()?;
        if keys.len() == 1 {
            return write_one::<M>(engine.as_ref(), &index, &connection, keys.remove(0), false)
                .await;
        }
        write::<M>(engine.as_ref(), &index, &connection, keys).await?;
        Ok(true)
    })
}

async fn write_one<M: Searchable + __Declared>(
    engine: &dyn engine::ErasedEngine,
    index: &Index,
    connection: &Connection,
    key: Value,
    wait: bool,
) -> Result<bool> {
    let id = M::__key_json(key.clone())?;
    let lock = Cache::lock(
        &format!("search:{}:{id}", index.name),
        Some(Duration::from_secs(60)),
    )?;
    let work = || async { Ok(write::<M>(engine, index, connection, vec![key]).await) };
    if wait {
        lock.block_with(Duration::from_secs(10), work).await??;
        return Ok(true);
    }
    match lock.get_with(work).await? {
        Some(result) => result.map(|()| true),
        None => Ok(false),
    }
}

fn report_sync_error<M: __Declared>(error: crate::Error) {
    crate::report(error.context(format!("模型 `{}` 已保存，但搜索索引同步失败", M::__NAME)));
}

fn ensure_embeddings_supported<M: __Declared>() -> Result<()> {
    if M::__DIMENSIONS.is_some() {
        return Err(crate::fail(format!(
            "模型 `{}` 的搜索向量同步尚未接入",
            M::__NAME
        )));
    }
    Ok(())
}

async fn write<M: Searchable + __Declared>(
    engine: &dyn engine::ErasedEngine,
    index: &Index,
    connection: &Connection,
    keys: Vec<Value>,
) -> Result<()> {
    let mut query = M::indexed(M::query_on(connection)).use_write_pdo();
    let column = query.qualify_column(M::__primary_key());
    query.where_in(&column, keys.clone());
    let documents = query
        .get()
        .await?
        .into_iter()
        .map(|model| model.__document())
        .collect::<Vec<_>>();
    let present = documents
        .iter()
        .map(|document| document.key.to_string())
        .collect::<HashSet<_>>();
    let mut seen = HashSet::new();
    let mut missing = Vec::new();
    for key in keys {
        let key = M::__key_json(key)?;
        let identity = key.to_string();
        if !present.contains(&identity) && seen.insert(identity) {
            missing.push(key);
        }
    }
    if !documents.is_empty() {
        engine.upsert(index, &documents).await?;
    }
    if !missing.is_empty() {
        engine.delete(index, &missing).await?;
    }
    Ok(())
}
