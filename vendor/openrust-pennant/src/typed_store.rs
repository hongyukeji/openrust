use std::sync::Arc;

use openrust::feature::{__Store, __StoreFuture, ScopeKey};
use serde_json::Value;

use crate::{Driver, FeatureManager, Scope, drivers::ArrayDriver};

pub(crate) struct TypedStore {
    pub(crate) manager: Arc<FeatureManager>,
    pub(crate) memory: Arc<ArrayDriver>,
}

impl TypedStore {
    fn driver(&self) -> openrust::Result<Arc<dyn Driver>> {
        let store = self.manager.store(None)?;
        if self.manager.is_array_store(store.store_name()) {
            return Ok(self.memory.clone());
        }
        Ok(store.get_driver())
    }
}

impl __Store for TypedStore {
    fn resolve<'a>(
        &'a self,
        name: &'a str,
        scope: &'a ScopeKey,
        valid: fn(&Value) -> bool,
        value: __StoreFuture<'a, Value>,
    ) -> __StoreFuture<'a, Value> {
        Box::pin(async move {
            self.driver()?
                .resolve_typed(name, &Scope::Custom(scope.as_str().into()), valid, value)
                .await
        })
    }

    fn write<'a>(
        &'a self,
        name: &'a str,
        scope: &'a ScopeKey,
        value: Option<Value>,
    ) -> __StoreFuture<'a, ()> {
        Box::pin(async move {
            let driver = self.driver()?;
            let scope = Scope::Custom(scope.as_str().into());
            if let Some(value) = value {
                driver.set(name, &scope, value).await?;
            } else {
                driver.delete(name, &scope).await?;
            }
            Ok(())
        })
    }
}

pub(crate) fn ensure_unique_flags() -> openrust::Result<()> {
    let mut flags = std::collections::BTreeMap::new();
    for registration in openrust::feature::__inventory::iter::<openrust::feature::__Registration> {
        if let Some(previous) = flags.insert(registration.name, registration.crate_name) {
            return Err(openrust::fail(format!(
                "特性名称 {} 重复，声明来自 {} 和 {}",
                registration.name, previous, registration.crate_name
            )));
        }
    }
    Ok(())
}
