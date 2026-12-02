use std::{any::TypeId, collections::HashMap, future::Future, io, pin::Pin};

use super::{BindingResolutionError, Container};

pub struct __ServiceRegistration {
    pub crate_name: &'static str,
    pub name: &'static str,
    pub keys: fn() -> Vec<TypeId>,
    pub register: for<'a> fn(
        &'a Container,
    ) -> Pin<
        Box<dyn Future<Output = Result<(), BindingResolutionError>> + Send + 'a>,
    >,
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
