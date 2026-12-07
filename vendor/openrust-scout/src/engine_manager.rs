use crate::{
    Error, Result, ScoutFuture, Searchable,
    engines::{CollectionEngine, DatabaseEngine, Engine, NullEngine},
};
use openrust::{contracts::config::Repository, foundation::Application};
use std::{
    any::{Any, TypeId},
    collections::{BTreeMap, HashMap, HashSet},
    sync::{Arc, RwLock},
};
type EngineKey = (TypeId, String);
type Engines = HashMap<EngineKey, Arc<dyn Any + Send + Sync>>;

tokio::task_local! {
    pub(crate) static RESOLVING_ENGINE: Arc<EngineManager>;
}

#[derive(Clone)]
pub(crate) struct Registration {
    pub import: Arc<dyn Fn(Option<u64>) -> ScoutFuture<'static, u64> + Send + Sync>,
    pub flush: Arc<dyn Fn() -> ScoutFuture<'static, ()> + Send + Sync>,
}
pub struct EngineManager {
    pub(crate) config: Arc<dyn Repository>,
    pub(crate) queue: Arc<openrust::queue::QueueManager>,
    engines: RwLock<Engines>,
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
        if let Some(engine) = self
            .engines
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(TypeId::of::<M>(), name.clone()))
        {
            return Ok(engine
                .downcast_ref::<Arc<dyn Engine<M>>>()
                .expect("engine indexed by model type")
                .clone());
        }
        match name.as_str() {
            "collection" => Ok(Arc::new(CollectionEngine)),
            "database" => Ok(Arc::new(DatabaseEngine)),
            "null" => Ok(Arc::new(NullEngine)),
            _ => Err(Error::InvalidConfiguration(format!(
                "Driver [{name}] not supported."
            ))),
        }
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
    pub(crate) fn engine_for<M: Searchable>(
        self: &Arc<Self>,
        model: &M,
    ) -> Result<Arc<dyn Engine<M>>> {
        RESOLVING_ENGINE.sync_scope(self.clone(), || model.searchable_using())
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
            self.engine_for(first)?.delete(models).await?;
        } else {
            let models = M::make_searchable_using(models.to_vec()).await?;
            if let Some(first) = models.first() {
                self.engine_for(first)?.update(&models).await?;
            }
        }
        Ok(())
    }
}
