use std::sync::Arc;

use openrust::feature::{__Store, __StoreFuture, __StoredValues, ScopeKey};
use serde_json::Value;

use crate::{Driver, FeatureManager, Scope, drivers::ArrayDriver};

pub(crate) enum TypedStore {
    Legacy {
        manager: Arc<FeatureManager>,
        memory: Arc<ArrayDriver>,
    },
    Memory(Arc<ArrayDriver>),
    Configured(Arc<dyn Driver>),
}

impl TypedStore {
    fn driver(&self) -> openrust::Result<Arc<dyn Driver>> {
        match self {
            Self::Memory(driver) => Ok(driver.clone()),
            Self::Configured(driver) => Ok(driver.clone()),
            Self::Legacy { manager, memory } => {
                let store = manager.store(None)?;
                if manager.is_array_store(store.store_name()) {
                    return Ok(memory.clone());
                }
                Ok(store.get_driver())
            }
        }
    }
}

impl __Store for TypedStore {
    fn get_many<'a>(
        &'a self,
        names: &'a [&'a str],
        scopes: &'a [ScopeKey],
    ) -> __StoreFuture<'a, __StoredValues> {
        Box::pin(async move {
            let scopes = scopes
                .iter()
                .map(|key| Scope::Custom(key.as_str().into()))
                .collect::<Vec<_>>();
            Ok(self.driver()?.typed_values(names, &scopes).await?)
        })
    }

    fn save_resolved<'a>(
        &'a self,
        name: &'a str,
        scope: &'a ScopeKey,
        valid: fn(&Value) -> bool,
        value: Value,
        replace: bool,
    ) -> __StoreFuture<'a, Value> {
        Box::pin(async move {
            Ok(self
                .driver()?
                .save_resolved(
                    name,
                    &Scope::Custom(scope.as_str().into()),
                    valid,
                    value,
                    replace,
                )
                .await?)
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

    fn write_everyone<'a>(&'a self, name: &'a str, value: Option<Value>) -> __StoreFuture<'a, ()> {
        Box::pin(async move {
            let driver = self.driver()?;
            if let Some(value) = value {
                driver.set_for_all_scopes(name, value).await?;
            } else {
                driver.purge(Some(&[name.to_owned()])).await?;
            }
            Ok(())
        })
    }

    fn defined_for<'a>(&'a self, scope: &'a ScopeKey) -> __StoreFuture<'a, Vec<String>> {
        Box::pin(async move {
            Ok(self
                .driver()?
                .defined_features_for_scope(&Scope::Custom(scope.as_str().into()))?
                .unwrap_or_default())
        })
    }

    fn stored_names(&self) -> __StoreFuture<'_, Vec<String>> {
        Box::pin(async move { Ok(self.driver()?.stored().await?) })
    }

    fn purge<'a>(&'a self, names: &'a [&'a str]) -> __StoreFuture<'a, ()> {
        Box::pin(async move {
            let names = names
                .iter()
                .map(|name| (*name).to_owned())
                .collect::<Vec<_>>();
            Ok(self.driver()?.purge(Some(&names)).await?)
        })
    }

    fn is_process_local(&self) -> openrust::Result<bool> {
        Ok(match self {
            Self::Memory(_) => true,
            Self::Configured(_) => false,
            Self::Legacy { manager, .. } => manager.is_array_store(&manager.get_default_driver()?),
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
