use crate::{
    Error, Result, ScoutFuture, Searchable,
    engines::{
        AlgoliaEngine, CollectionEngine, DatabaseEngine, Engine, MeilisearchEngine, NullEngine,
        TurbopufferEngine, TypesenseEngine,
    },
};
use openrust::{contracts::config::Repository, foundation::Application};
use std::{
    any::{Any, TypeId},
    collections::{BTreeMap, HashMap, HashSet},
    sync::{Arc, RwLock},
};
type EngineKey = (TypeId, String);
type Engines = HashMap<EngineKey, Arc<dyn Any + Send + Sync>>;
type ManageIndex =
    for<'a> fn(&'a EngineManager, &'a str, &'a str, IndexOperation<'a>) -> ScoutFuture<'a, bool>;

tokio::task_local! {
    pub(crate) static RESOLVING_ENGINE: Arc<EngineManager>;
}

#[derive(Clone)]
pub(crate) struct Registration {
    pub import: Arc<dyn Fn(Option<u64>) -> ScoutFuture<'static, u64> + Send + Sync>,
    pub flush: Arc<dyn Fn() -> ScoutFuture<'static, ()> + Send + Sync>,
    pub index_target: fn(&Arc<EngineManager>) -> Result<(String, bool)>,
    pub manage_index: ManageIndex,
}

pub(crate) enum IndexOperation<'a> {
    Create {
        primary_key: Option<&'a str>,
        model: Option<(&'a str, bool)>,
    },
    Delete,
}

pub(crate) fn has_no_index(driver: &str) -> bool {
    matches!(driver, "collection" | "database" | "null")
}

pub struct EngineManager {
    pub(crate) config: Arc<dyn Repository>,
    pub(crate) queue: Arc<openrust::queue::QueueManager>,
    engines: RwLock<Engines>,
    index_engines: RwLock<HashMap<String, ManageIndex>>,
    algolia: RwLock<Option<(serde_json::Value, bool, AlgoliaEngine)>>,
    typesense: RwLock<Option<(serde_json::Value, bool, TypesenseEngine)>>,
    disabled: RwLock<HashSet<TypeId>>,
    registered: RwLock<HashSet<TypeId>>,
    pub(crate) models: RwLock<BTreeMap<String, Registration>>,
}
impl EngineManager {
    pub fn new(config: Arc<dyn Repository>, queue: Arc<openrust::queue::QueueManager>) -> Self {
        Self {
            config,
            queue,
            engines: RwLock::default(),
            index_engines: RwLock::default(),
            algolia: RwLock::default(),
            typesense: RwLock::default(),
            disabled: RwLock::default(),
            registered: RwLock::default(),
            models: RwLock::default(),
        }
    }
    pub(crate) fn boolean(&self, key: &str) -> bool {
        self.config
            .get(&format!("scout.{key}"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }
    pub(crate) fn prefix(&self) -> String {
        self.config
            .get("scout.prefix")
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_default()
    }
    pub(crate) fn qualify_index(&self, name: &str) -> String {
        let prefix = self.prefix();
        if name.starts_with(&prefix) {
            name.to_owned()
        } else {
            format!("{prefix}{name}")
        }
    }
    pub fn get_default_driver(&self) -> String {
        self.config
            .get("scout.driver")
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or("collection".into())
    }
    pub fn engine<M: Searchable>(&self, name: Option<&str>) -> Result<Arc<dyn Engine<M>>> {
        let name = name
            .map(str::to_owned)
            .unwrap_or_else(|| self.get_default_driver());
        if let Some(engine) = self.custom_engine::<M>(&name) {
            return Ok(engine);
        }
        match name.as_str() {
            "collection" => Ok(Arc::new(CollectionEngine)),
            "database" => Ok(Arc::new(DatabaseEngine)),
            "null" => Ok(Arc::new(NullEngine)),
            "algolia" => Ok(Arc::new(self.algolia()?)),
            "meilisearch" => Ok(Arc::new(self.meilisearch()?)),
            "typesense" => Ok(Arc::new(self.typesense()?)),
            "turbopuffer" => Ok(Arc::new(self.turbopuffer()?)),
            _ => Err(Error::InvalidConfiguration(format!(
                "Driver [{name}] not supported."
            ))),
        }
    }
    pub(crate) fn algolia(&self) -> Result<AlgoliaEngine> {
        let settings = self.config.get("scout.algolia").unwrap_or_default();
        let soft_delete = self.boolean("soft_delete");
        let mut cached = self
            .algolia
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((previous, soft, engine)) = cached.as_ref()
            && *previous == settings
            && *soft == soft_delete
        {
            return Ok(engine.clone());
        }
        let engine = AlgoliaEngine::configured(&settings, soft_delete)?;
        *cached = Some((settings, soft_delete, engine.clone()));
        Ok(engine)
    }
    pub(crate) fn meilisearch(&self) -> Result<MeilisearchEngine> {
        MeilisearchEngine::configured(self.config.clone(), self.boolean("soft_delete"))
    }
    fn turbopuffer(&self) -> Result<TurbopufferEngine> {
        TurbopufferEngine::configured(self.config.clone(), self.boolean("soft_delete"))
    }
    fn typesense(&self) -> Result<TypesenseEngine> {
        let settings = self
            .config
            .get("scout.typesense.client-settings")
            .unwrap_or_default();
        let soft_delete = self.boolean("soft_delete");
        let mut cached = self
            .typesense
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((previous, soft, engine)) = cached.as_ref()
            && *previous == settings
            && *soft == soft_delete
        {
            return Ok(engine.clone());
        }
        let engine = TypesenseEngine::configured(self.config.clone(), &settings, soft_delete)?;
        *cached = Some((settings, soft_delete, engine.clone()));
        Ok(engine)
    }
    fn custom_engine<M: Searchable>(&self, name: &str) -> Option<Arc<dyn Engine<M>>> {
        self.engines
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(TypeId::of::<M>(), name.to_owned()))
            .map(|engine| {
                engine
                    .downcast_ref::<Arc<dyn Engine<M>>>()
                    .expect("engine indexed by model type")
                    .clone()
            })
    }
    pub fn extend<M: Searchable>(
        &self,
        name: impl Into<String>,
        engine: Arc<dyn Engine<M>>,
    ) -> &Self {
        self.engines
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert((TypeId::of::<M>(), name.into()), Arc::new(engine));
        self
    }
    /// 将驱动的无模型索引操作交给已为 `M` 注册的引擎。
    pub fn manage_indexes_using<M: Searchable>(&self, driver: impl Into<String>) -> &Self {
        self.index_engines
            .write()
            .unwrap_or_else(|error| error.into_inner())
            .insert(driver.into(), manage_index::<M>);
        self
    }
    pub(crate) fn index_engine(&self, driver: &str) -> Option<ManageIndex> {
        let custom = self
            .index_engines
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .get(driver)
            .copied();
        custom.or(match driver {
            "algolia" => Some(manage_algolia_index),
            "meilisearch" => Some(manage_meilisearch_index),
            "typesense" => Some(manage_typesense_index),
            "turbopuffer" => Some(manage_turbopuffer_index),
            _ => None,
        })
    }
    pub(crate) fn engine_for<M: Searchable>(
        self: &Arc<Self>,
        model: &M,
    ) -> Result<Arc<dyn Engine<M>>> {
        self.in_context(|| model.searchable_using())
    }
    pub(crate) fn in_context<T>(self: &Arc<Self>, callback: impl FnOnce() -> T) -> T {
        RESOLVING_ENGINE.sync_scope(self.clone(), callback)
    }
    pub fn disable_syncing_for<M: Searchable>(&self) {
        self.disabled
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(TypeId::of::<M>());
    }
    pub fn enable_syncing_for<M: Searchable>(&self) {
        self.disabled
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&TypeId::of::<M>());
    }
    pub fn syncing_disabled_for<M: Searchable>(&self) -> bool {
        self.disabled
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&TypeId::of::<M>())
            || crate::model_observer::suppressed::<M>(self)
    }
    pub async fn register<M: Searchable>(
        self: &Arc<Self>,
        app: &Application,
        name: &str,
    ) -> Result<()> {
        if self
            .models
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(name)
        {
            return Err(Error::InvalidConfiguration(format!(
                "Scout model [{name}] is already registered"
            )));
        }
        let mut registered = self.registered.write().unwrap_or_else(|e| e.into_inner());
        if registered.contains(&TypeId::of::<M>()) {
            return Err(Error::InvalidConfiguration(
                "Scout model type is already registered".into(),
            ));
        }
        self.queue.register(
            &crate::jobs::job_name::<M>(false),
            Arc::new(crate::jobs::MakeSearchable::<M>::new(self.clone())),
        )?;
        self.queue.register(
            &crate::jobs::job_name::<M>(true),
            Arc::new(crate::jobs::RemoveFromSearch::<M>::new(self.clone())),
        )?;
        if self.boolean("after_commit") {
            M::observe_after_commit(app, crate::ModelObserver::new(self.clone()))?;
        } else {
            M::observe(app, crate::ModelObserver::new(self.clone()))?;
        }
        let manager = self.clone();
        let flush = self.clone();
        self.models
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                name.into(),
                Registration {
                    import: Arc::new(move |chunk| {
                        let manager = manager.clone();
                        Box::pin(async move { crate::importer::import::<M>(&manager, chunk).await })
                    }),
                    flush: Arc::new(move || {
                        let manager = flush.clone();
                        Box::pin(async move {
                            let model = M::from_state(Default::default());
                            manager.engine_for(&model)?.flush(&model).await
                        })
                    }),
                    index_target: |manager| {
                        manager.in_context(|| {
                            let model = M::from_state(Default::default());
                            Ok((
                                model.indexable_as()?,
                                model.get_deleted_at_column().is_some(),
                            ))
                        })
                    },
                    manage_index: manage_index::<M>,
                },
            );
        registered.insert(TypeId::of::<M>());
        Ok(())
    }
    pub(crate) async fn sync<M: Searchable>(
        self: &Arc<Self>,
        models: &[M],
        delete: bool,
        force_sync: bool,
    ) -> Result<()> {
        let Some(first) = models.first() else {
            return Ok(());
        };
        let queued = self
            .config
            .get("scout.queue")
            .is_some_and(|v| v.as_bool().unwrap_or_else(|| v.is_object()));
        if queued && !force_sync {
            let keys = models
                .iter()
                .map(|m| {
                    m.get_scout_key()
                        .ok_or_else(|| {
                            Error::InvalidConfiguration(
                                "Searchable models require a Scout key".into(),
                            )
                        })
                        .and_then(crate::jobs::key_to_json)
                })
                .collect::<Result<Vec<_>>>()?;
            let payload = openrust::queue::Payload::new(
                crate::jobs::job_name::<M>(delete),
                serde_json::json!({"keys":keys,"connection":first.get_connection_name()}),
            )?;
            let connection = first.sync_with_search_using(self);
            let queue = first.sync_with_search_using_queue(self);
            self.queue
                .dispatch(
                    payload,
                    openrust::queue::DispatchOptions {
                        queue,
                        connection,
                        ..Default::default()
                    },
                    None,
                )
                .await?;
        } else if delete {
            RESOLVING_ENGINE
                .scope(self.clone(), self.engine_for(first)?.delete(models))
                .await?;
        } else {
            let models = M::make_searchable_using(models.to_vec()).await?;
            if let Some(first) = models.first() {
                RESOLVING_ENGINE
                    .scope(self.clone(), self.engine_for(first)?.update(&models))
                    .await?;
            }
        }
        Ok(())
    }
}

fn manage_index<'a, M: Searchable>(
    manager: &'a EngineManager,
    driver: &'a str,
    name: &'a str,
    operation: IndexOperation<'a>,
) -> ScoutFuture<'a, bool> {
    Box::pin(async move {
        let Some(engine) = manager.custom_engine::<M>(driver) else {
            match driver {
                "algolia" => {
                    return manage_algolia_index(manager, driver, name, operation).await;
                }
                "meilisearch" => {
                    return manage_meilisearch_index(manager, driver, name, operation).await;
                }
                "typesense" => {
                    return manage_typesense_index(manager, driver, name, operation).await;
                }
                "turbopuffer" => {
                    return manage_turbopuffer_index(manager, driver, name, operation).await;
                }
                _ => {}
            }
            return if has_no_index(driver) {
                Ok(false)
            } else {
                Err(Error::InvalidConfiguration(format!(
                    "Driver [{driver}] not supported."
                )))
            };
        };
        match operation {
            IndexOperation::Create { primary_key, .. } => {
                let options = match primary_key {
                    Some(key) => serde_json::json!({"primaryKey": key}),
                    None => serde_json::json!({}),
                };
                engine.create_index(name, &options).await
            }
            IndexOperation::Delete => engine.delete_index(name).await,
        }?;
        Ok(true)
    })
}

fn manage_algolia_index<'a>(
    manager: &'a EngineManager,
    _: &'a str,
    name: &'a str,
    operation: IndexOperation<'a>,
) -> ScoutFuture<'a, bool> {
    Box::pin(async move {
        match operation {
            IndexOperation::Create { .. } => Ok(false),
            IndexOperation::Delete => {
                manager.algolia()?.drop_index(name).await?;
                Ok(true)
            }
        }
    })
}

fn manage_typesense_index<'a>(
    manager: &'a EngineManager,
    _: &'a str,
    name: &'a str,
    operation: IndexOperation<'a>,
) -> ScoutFuture<'a, bool> {
    Box::pin(async move {
        match operation {
            IndexOperation::Create { .. } => Ok(false),
            IndexOperation::Delete => {
                manager.typesense()?.drop_collection(name).await?;
                Ok(true)
            }
        }
    })
}

fn manage_turbopuffer_index<'a>(
    manager: &'a EngineManager,
    _: &'a str,
    name: &'a str,
    operation: IndexOperation<'a>,
) -> ScoutFuture<'a, bool> {
    Box::pin(async move {
        match operation {
            IndexOperation::Create { .. } => Ok(false),
            IndexOperation::Delete => {
                manager.turbopuffer()?.drop_namespace(name).await?;
                Ok(true)
            }
        }
    })
}

fn manage_meilisearch_index<'a>(
    manager: &'a EngineManager,
    _: &'a str,
    name: &'a str,
    operation: IndexOperation<'a>,
) -> ScoutFuture<'a, bool> {
    Box::pin(async move {
        let engine = manager.meilisearch()?;
        match operation {
            IndexOperation::Create { primary_key, model } => {
                let configured = manager.config.get("scout.meilisearch.index-settings");
                let settings = configured
                    .as_ref()
                    .and_then(|settings| {
                        settings
                            .get(name)
                            .filter(|value| !value.is_null())
                            .or_else(|| model.and_then(|(alias, _)| settings.get(alias)))
                    })
                    .cloned();
                engine
                    .sync_index(
                        name,
                        primary_key,
                        settings,
                        model.is_some_and(|(_, soft_deletes)| soft_deletes),
                    )
                    .await?;
            }
            IndexOperation::Delete => engine.drop_index(name).await?,
        }
        Ok(true)
    })
}
