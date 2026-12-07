use crate::{Result, Scope};
use serde_json::Value;
use std::{collections::BTreeMap, future::Future, pin::Pin, sync::Arc};

pub type FeatureFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;
pub type Resolver = Arc<dyn Fn(Scope) -> FeatureFuture<'static, Value> + Send + Sync>;
pub(crate) type Definitions = Arc<std::sync::RwLock<indexmap::IndexMap<String, Resolver>>>;
pub type FeatureScopes = indexmap::IndexMap<String, Vec<Scope>>;
pub type FeatureValues = indexmap::IndexMap<String, Vec<Value>>;

#[derive(Clone)]
pub struct FeatureValue {
    pub feature: String,
    pub scope: Scope,
    pub value: Value,
}

/// The pinned Pennant driver contract, expressed as owned async operations.
pub trait Driver: Send + Sync {
    fn define(&self, feature: &str, resolver: Resolver) -> Result<()>;
    fn defined(&self) -> Result<Vec<String>>;
    fn stored(&self) -> FeatureFuture<'_, Vec<String>> {
        Box::pin(async { Err(crate::Error::Unsupported("listing stored features")) })
    }
    fn defined_features_for_scope(&self, _scope: &Scope) -> Result<Option<Vec<String>>> {
        Ok(None)
    }
    fn supports_set_all(&self) -> bool {
        false
    }
    fn get<'a>(&'a self, feature: &'a str, scope: &'a Scope) -> FeatureFuture<'a, Value>;
    #[doc(hidden)]
    fn typed_values<'a>(
        &'a self,
        _features: &'a [&'a str],
        _scopes: &'a [Scope],
    ) -> FeatureFuture<'a, openrust::feature::__StoredValues> {
        Box::pin(async { Err(crate::Error::Unsupported("reading typed feature values")) })
    }
    #[doc(hidden)]
    fn save_resolved<'a>(
        &'a self,
        _feature: &'a str,
        _scope: &'a Scope,
        _valid: fn(&Value) -> bool,
        _value: Value,
        _replace: bool,
    ) -> FeatureFuture<'a, Value> {
        Box::pin(async { Err(crate::Error::Unsupported("storing typed feature values")) })
    }
    fn get_all<'a>(&'a self, features: &'a FeatureScopes) -> FeatureFuture<'a, FeatureValues>;
    fn set<'a>(&'a self, feature: &'a str, scope: &'a Scope, value: Value)
    -> FeatureFuture<'a, ()>;
    fn set_all<'a>(&'a self, features: &'a [FeatureValue]) -> FeatureFuture<'a, ()> {
        Box::pin(async move {
            for feature in features {
                self.set(&feature.feature, &feature.scope, feature.value.clone())
                    .await?;
            }
            Ok(())
        })
    }
    fn set_for_all_scopes<'a>(&'a self, feature: &'a str, value: Value) -> FeatureFuture<'a, ()>;
    fn delete<'a>(&'a self, feature: &'a str, scope: &'a Scope) -> FeatureFuture<'a, ()>;
    fn purge<'a>(&'a self, features: Option<&'a [String]>) -> FeatureFuture<'a, ()>;
    fn flush_cache(&self) -> Result<()> {
        Ok(())
    }
}

/// A compiled feature class. The factory passed to `define_class` may resolve dependencies
/// from the application's container; it is invoked only when a value or hook is needed.
pub trait FeatureDefinition: Send + Sync + 'static {
    fn name() -> &'static str {
        std::any::type_name::<Self>()
    }
    fn accepts_null_scope() -> bool {
        true
    }
    fn is_valid_for_scope(scope: &Scope) -> bool {
        Self::accepts_null_scope() || scope != &Scope::Null
    }
    fn before_accepts_null_scope() -> bool {
        true
    }
    fn before<'a>(&'a self, _scope: &'a Scope) -> FeatureFuture<'a, Option<Value>> {
        Box::pin(async { Ok(None) })
    }
    fn resolve<'a>(&'a self, scope: &'a Scope) -> FeatureFuture<'a, Value>;
}
pub(crate) type BeforeHook =
    Arc<dyn Fn(Scope) -> FeatureFuture<'static, Option<Value>> + Send + Sync>;
#[derive(Default)]
pub(crate) struct FeatureClasses {
    pub implementations: std::sync::RwLock<indexmap::IndexMap<String, FeatureImplementation>>,
    pub names: std::sync::RwLock<BTreeMap<String, String>>,
    pub before: std::sync::RwLock<BTreeMap<String, BeforeHook>>,
    pub factories: std::sync::RwLock<BTreeMap<String, Arc<dyn std::any::Any + Send + Sync>>>,
    pub valid: std::sync::RwLock<BTreeMap<String, ScopeValidator>>,
}

/// Rust replacement for PHP's runtime `FeatureScopeable` conversion.
pub trait FeatureScopeable {
    fn to_feature_identifier(&self, driver: &str) -> Scope;
}

pub(crate) type ScopeValidator = Arc<dyn Fn(&Scope) -> bool + Send + Sync>;

pub(crate) struct ClassFactory<F: FeatureDefinition>(
    pub Arc<dyn Fn() -> FeatureFuture<'static, Arc<F>> + Send + Sync>,
);

/// Rust representation of Pennant's heterogeneous feature implementation map.
#[derive(Clone)]
pub enum FeatureImplementation {
    Resolver(Resolver),
    Value(Value),
    Lottery(openrust::support::Lottery),
    Class(&'static str),
}
