use std::{any::TypeId, collections::HashMap, future::Future, io, ops::Deref, sync::Arc};

use futures_util::future::BoxFuture;

use super::{BindingResolutionError, Container};
use crate::contracts::container::Container as _;

/// 由服务工厂或结构体字段持有的共享依赖。
#[derive(Debug)]
pub struct Inject<T: ?Sized>(Arc<T>);

impl<T: ?Sized> Deref for Inject<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: ?Sized> Clone for Inject<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: ?Sized> From<Arc<T>> for Inject<T> {
    fn from(service: Arc<T>) -> Self {
        Self(service)
    }
}

impl<T: ?Sized> From<Inject<T>> for Arc<T> {
    fn from(service: Inject<T>) -> Self {
        service.0
    }
}

pub trait __ServiceDependency: Sized {
    fn available(_container: &Container) -> bool {
        true
    }
    fn resolve(
        container: &Container,
    ) -> impl Future<Output = Result<Self, BindingResolutionError>> + Send;
}

impl<T: ?Sized + Send + Sync + 'static> __ServiceDependency for Arc<T> {
    fn available(container: &Container) -> bool {
        container.bound::<T>()
    }
    async fn resolve(container: &Container) -> Result<Self, BindingResolutionError> {
        container.make_async().await
    }
}

impl<T: ?Sized + Send + Sync + 'static> __ServiceDependency for Inject<T> {
    fn available(container: &Container) -> bool {
        container.bound::<T>()
    }
    async fn resolve(container: &Container) -> Result<Self, BindingResolutionError> {
        container.make_async().await.map(Self)
    }
}

pub struct __ServiceRegistration {
    pub crate_name: &'static str,
    pub name: &'static str,
    pub keys: fn() -> Vec<TypeId>,
    pub register: fn(&Container) -> BoxFuture<'_, Result<(), BindingResolutionError>>,
}

inventory::collect!(__ServiceRegistration);

pub(crate) async fn discover_services(
    container: &Container,
    crates: &[&str],
) -> crate::support::ProviderResult {
    let mut found: Vec<_> = inventory::iter::<__ServiceRegistration>
        .into_iter()
        .filter(|entry| crates.contains(&entry.crate_name))
        .collect();
    found.sort_unstable_by_key(|entry| (entry.crate_name, entry.name));
    let mut declared = HashMap::new();
    for entry in &found {
        for key in (entry.keys)() {
            if let Some(previous) = declared.insert((entry.crate_name, key), entry.name) {
                return Err(io::Error::other(format!(
                    "服务工厂 {previous} 和 {} 注册了相同类型",
                    entry.name
                ))
                .into());
            }
        }
    }
    for entry in found {
        (entry.register)(container).await?;
    }
    Ok(())
}
