use super::CloudManager;
use crate::{
    contracts::{config::Repository, container::Container as _},
    foundation::Application,
    http::HttpFuture,
    queue::QueueManager,
    support::{ProviderResult, ServiceProvider},
};
use std::sync::Arc;
pub struct CloudServiceProvider;
impl ServiceProvider for CloudServiceProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let owner = Arc::downgrade(&app.container_handle());
            app.container_handle()
                .singleton::<CloudManager, _>(move |_| {
                    Ok(Arc::new(CloudManager::new(owner.clone())))
                })?;
            app.container_handle()
                .scoped::<super::telemetry::Execution, _>(|_| Ok(Arc::default()))?;
            app.container_handle()
                .scoped::<super::failed_job_provider::Loaded, _>(|_| Ok(Arc::default()))?;
            Ok(())
        })
    }
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let owner = app.container_handle();
            if !owner.make::<CloudManager>()?.hosted()? {
                return Ok(());
            }
            let env = owner.make::<crate::config::Environment>()?;
            let repository = owner.get::<dyn Repository>("config")?;
            let configured = repository.get("queue.connections.cloud");
            let configured_events = configured.as_ref().and_then(|queue| queue.get("events"));
            let address = env
                .get("MANAGED_CLOUD_LOG_SOCKET")
                .or_else(|| configured_events.and_then(serde_json::Value::as_str))
                .unwrap_or("unix:///tmp/cloud-init.sock")
                .to_owned();
            owner.instance(Arc::new(super::Events::new(address)))?;

            if let Some(config) = env.get("MANAGED_CLOUD_QUEUES_CONFIG") {
                let mut value: serde_json::Value = serde_json::from_str(config)?;
                let fields = value
                    .as_object_mut()
                    .ok_or(crate::queue::QueueError::InvalidConfiguration)?;
                fields.entry("driver").or_insert_with(|| "cloud".into());
                if let Some(settings) = &configured {
                    for key in ["agent", "events"] {
                        if let Some(field) = settings.get(key) {
                            fields.entry(key).or_insert_with(|| field.clone());
                        }
                    }
                }
                let connection = value
                    .get_mut("connection")
                    .and_then(serde_json::Value::as_object_mut)
                    .ok_or(crate::queue::QueueError::InvalidConfiguration)?;
                // 保留平台的队列清单和轮换凭据，不用缓存中的旧密钥覆盖运行时凭据。
                if let Some(overflow) = configured
                    .as_ref()
                    .and_then(|queue| queue.pointer("/connection/overflow"))
                    .filter(|value| !value.is_null())
                {
                    connection
                        .entry("overflow")
                        .or_insert_with(|| overflow.clone());
                }
                if connection
                    .get("after_commit")
                    .is_none_or(serde_json::Value::is_null)
                {
                    connection.insert(
                        "after_commit".into(),
                        environment_value(&env, "CLOUD_QUEUE_AFTER_COMMIT", false.into()),
                    );
                }
                if connection
                    .get("overflow")
                    .is_none_or(serde_json::Value::is_null)
                {
                    connection.insert("overflow".into(),serde_json::json!({
                    "enabled":environment_value(&env,"CLOUD_QUEUE_OVERFLOW_ENABLED",false.into()),
                    "store":environment_value(&env,"CLOUD_QUEUE_OVERFLOW_STORE",serde_json::Value::Null),
                    "always":environment_value(&env,"CLOUD_QUEUE_OVERFLOW_ALWAYS",false.into()),
                    "delete_after_processing":environment_value(&env,"CLOUD_QUEUE_OVERFLOW_DELETE_AFTER_PROCESSING",true.into()),
                }));
                }
                repository.set("queue.connections.cloud", value)?;
            }
            if !owner.make::<CloudManager>()?.uses_managed_queues()? {
                return Ok(());
            }
            {
                use crate::contracts::events::Dispatcher as _;
                owner.make::<crate::events::Dispatcher>()?.listen(
                    crate::queue::events::WorkerStopping::NAME,
                    Arc::new(super::worker::StopListener(Arc::downgrade(&owner))),
                    crate::events::Delivery::Sync,
                )?;
            }
            {
                let weak = Arc::downgrade(&owner);
                owner.extend::<dyn crate::queue::failed::FailedJobProviderInterface, _>(
                    "queue.failer",
                    move |parent, owner| {
                        Ok(Arc::new(super::FailedJobProvider::from_parent(
                            parent,
                            weak.clone(),
                            owner.make::<super::Events>()?,
                        )))
                    },
                )?;
            }
            owner.extend::<dyn crate::contracts::database::LostConnectionDetector, _>(
                crate::container::ServiceKey::typed::<
                    dyn crate::contracts::database::LostConnectionDetector,
                >(),
                |detector, _| Ok(Arc::new(super::AgentAwareLostConnectionDetector(detector))),
            )?;
            owner
                .make::<QueueManager>()?
                .extend("cloud", |owner, name, raw| {
                    Ok(owner.make::<QueueManager>()?.make_cloud(name, raw)?
                        as Arc<dyn crate::contracts::queue::Queue>)
                });
            Ok(())
        })
    }
}

fn environment_value(
    env: &crate::config::Environment,
    key: &str,
    default: serde_json::Value,
) -> serde_json::Value {
    let Some(raw) = env.get(key) else {
        return default;
    };
    match raw.to_ascii_lowercase().as_str() {
        "true" | "(true)" => true.into(),
        "false" | "(false)" => false.into(),
        "null" | "(null)" => serde_json::Value::Null,
        "empty" | "(empty)" => "".into(),
        _ => raw.into(),
    }
}
