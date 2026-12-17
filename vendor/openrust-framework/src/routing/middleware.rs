mod substitute_bindings;
mod throttle_requests;
mod throttle_requests_with_redis;
mod validate_signature;

pub use substitute_bindings::SubstituteBindings;
pub use throttle_requests::ThrottleRequests;
pub use throttle_requests_with_redis::ThrottleRequestsWithRedis;
pub use validate_signature::ValidateSignature;

use std::{
    any::TypeId,
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};

use crate::contracts::http::Middleware;
use crate::foundation::configuration::MiddlewareGroup;

use super::RoutingError;

/// A concrete middleware instance or a reference to a registered group or alias.
#[derive(Clone)]
pub enum MiddlewareEntry {
    Instance(Arc<dyn Middleware>),
    Named(String),
}

impl MiddlewareEntry {
    /// Registers a concrete middleware with its post-response hook.
    pub fn terminable<M: crate::contracts::http::TerminableMiddleware>(middleware: Arc<M>) -> Self {
        Self::Instance(crate::foundation::http::terminable(middleware))
    }

    pub fn named(name: impl Into<String>) -> Self {
        Self::Named(name.into())
    }
}

impl From<String> for MiddlewareEntry {
    fn from(name: String) -> Self {
        Self::named(name)
    }
}

impl From<&str> for MiddlewareEntry {
    fn from(name: &str) -> Self {
        Self::named(name)
    }
}

impl<M: Middleware> From<M> for MiddlewareEntry {
    fn from(middleware: M) -> Self {
        Self::Instance(Arc::new(middleware))
    }
}

impl<M: Middleware + 'static> From<Arc<M>> for MiddlewareEntry {
    fn from(middleware: Arc<M>) -> Self {
        Self::Instance(middleware)
    }
}

impl From<Arc<dyn Middleware>> for MiddlewareEntry {
    fn from(middleware: Arc<dyn Middleware>) -> Self {
        Self::Instance(middleware)
    }
}

/// 可按顺序附加到路由的中间件值。
pub trait IntoMiddleware {
    fn into_group(self) -> MiddlewareGroup;
}

impl<T: Into<MiddlewareEntry>> IntoMiddleware for T {
    fn into_group(self) -> MiddlewareGroup {
        MiddlewareGroup::from_entry(self.into())
    }
}

impl IntoMiddleware for MiddlewareGroup {
    fn into_group(self) -> MiddlewareGroup {
        self
    }
}

macro_rules! tuple_middleware {
    ($($kind:ident: $value:ident),+ $(,)?) => {
        impl<$($kind: IntoMiddleware),+> IntoMiddleware for ($($kind,)+) {
            fn into_group(self) -> MiddlewareGroup {
                let ($($value,)+) = self;
                MiddlewareGroup::new()$(.with($value))+
            }
        }
    };
}

tuple_middleware!(A: first);
tuple_middleware!(A: first, B: second);
tuple_middleware!(A: first, B: second, C: third);
tuple_middleware!(A: first, B: second, C: third, D: fourth);
tuple_middleware!(A: first, B: second, C: third, D: fourth, E: fifth);
tuple_middleware!(A: first, B: second, C: third, D: fourth, E: fifth, F: sixth);

pub(crate) type MiddlewareStack = Vec<Arc<dyn Middleware>>;

#[derive(Clone)]
pub(super) struct MatchedRouteDomain(pub String);

#[derive(Default)]
pub(crate) struct MiddlewareRegistry {
    pub(crate) groups: HashMap<String, Vec<MiddlewareEntry>>,
    pub(crate) aliases: HashMap<String, Arc<dyn Middleware>>,
    pub(crate) priority: Vec<TypeId>,
    pub(crate) throttle_with_redis: bool,
    parameterized_aliases: Mutex<HashMap<String, Arc<dyn Middleware>>>,
}

impl Clone for MiddlewareRegistry {
    fn clone(&self) -> Self {
        Self {
            groups: self.groups.clone(),
            aliases: self.aliases.clone(),
            priority: self.priority.clone(),
            throttle_with_redis: self.throttle_with_redis,
            parameterized_aliases: Mutex::default(),
        }
    }
}

impl MiddlewareRegistry {
    pub(crate) fn entry_middleware(&self, entry: &MiddlewareEntry) -> Option<Arc<dyn Middleware>> {
        match entry {
            MiddlewareEntry::Instance(middleware) => Some(middleware.clone()),
            MiddlewareEntry::Named(name) if !self.groups.contains_key(name) => self.alias(name),
            MiddlewareEntry::Named(_) => None,
        }
    }
    pub(crate) fn expand_selected(
        &self,
        entries: &[MiddlewareEntry],
    ) -> Result<MiddlewareStack, RoutingError> {
        let mut resolved = HashMap::new();
        let mut visiting = HashSet::new();
        for entry in entries {
            if let MiddlewareEntry::Named(name) = entry
                && self.groups.contains_key(name)
            {
                self.resolve_group(name, &mut visiting, &mut resolved)?;
            }
        }
        self.expand(entries, &resolved)
    }

    pub(crate) fn resolve_groups(&self) -> Result<HashMap<String, MiddlewareStack>, RoutingError> {
        let mut resolved = HashMap::new();
        let mut visiting = HashSet::new();
        for name in self.groups.keys() {
            self.resolve_group(name, &mut visiting, &mut resolved)?;
        }
        Ok(resolved)
    }

    fn resolve_group<'a>(
        &'a self,
        name: &'a str,
        visiting: &mut HashSet<&'a str>,
        resolved: &mut HashMap<String, MiddlewareStack>,
    ) -> Result<(), RoutingError> {
        if resolved.contains_key(name) {
            return Ok(());
        }
        if !visiting.insert(name) {
            return Err(RoutingError::MiddlewareGroupCycle {
                name: name.to_owned(),
            });
        }
        let entries = &self.groups[name];
        for entry in entries {
            if let MiddlewareEntry::Named(child) = entry
                && self.groups.contains_key(child)
            {
                self.resolve_group(child, visiting, resolved)?;
            }
        }
        resolved.insert(name.to_owned(), self.expand(entries, resolved)?);
        visiting.remove(name);
        Ok(())
    }

    fn alias(&self, name: &str) -> Option<Arc<dyn Middleware>> {
        if let Some(alias) = self.aliases.get(name) {
            return Some(alias.clone());
        }
        if name == "signed" {
            return Some(Arc::new(ValidateSignature::absolute()));
        }
        let (alias, parameters) = if matches!(name, "throttle" | "cache.headers") {
            (name, "")
        } else {
            let (alias, parameters) = name.split_once(':')?;
            if parameters.is_empty() {
                return None;
            }
            (alias, parameters)
        };
        let mut aliases = self
            .parameterized_aliases
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(middleware) = aliases.get(name) {
            return Some(middleware.clone());
        }
        let middleware: Arc<dyn Middleware> = match alias {
            "throttle" if self.throttle_with_redis => {
                Arc::new(ThrottleRequestsWithRedis::new(parameters))
            }
            "throttle" => Arc::new(ThrottleRequests::new(parameters)),
            "cache.headers" => {
                Arc::new(crate::http::middleware::SetCacheHeaders::parse(parameters)?)
            }
            "auth" => Arc::new(crate::auth::middleware::Authenticate::new(
                parameters.split(','),
            )),
            "guest" => Arc::new(
                crate::auth::middleware::RedirectIfAuthenticated::new(parameters.split(','), "/")
                    .ok()?,
            ),
            "auth.basic" => Arc::new(crate::auth::middleware::AuthenticateWithBasicAuth::parse(
                parameters,
            )?),
            #[cfg(feature = "sanctum")]
            "abilities" => Arc::new(crate::sanctum::CheckAbilities::new(parameters.split(','))),
            #[cfg(feature = "sanctum")]
            "ability" => Arc::new(crate::sanctum::CheckForAnyAbility::new(
                parameters.split(','),
            )),
            #[cfg(feature = "sanctum")]
            "scopes" => Arc::new(crate::sanctum::CheckScopes::new(parameters.split(','))),
            #[cfg(feature = "sanctum")]
            "scope" => Arc::new(crate::sanctum::CheckForAnyScope::new(parameters.split(','))),
            "password.confirm" => {
                Arc::new(crate::auth::middleware::RequirePassword::parse(parameters)?)
            }
            "can" => Arc::new(crate::auth::middleware::Authorize::parse(parameters)?),
            "signed" => Arc::new(ValidateSignature::parse(parameters)?),
            "verified" => Arc::new(crate::auth::middleware::EnsureEmailIsVerified::redirect_to(
                parameters,
            )),
            _ => return None,
        };
        aliases.insert(name.into(), middleware.clone());
        Some(middleware)
    }

    pub(crate) fn expand<'a>(
        &self,
        entries: impl IntoIterator<Item = &'a MiddlewareEntry>,
        groups: &HashMap<String, MiddlewareStack>,
    ) -> Result<MiddlewareStack, RoutingError> {
        let mut stack = Vec::new();
        for entry in entries {
            match entry {
                MiddlewareEntry::Instance(instance) => stack.push(instance.clone()),
                MiddlewareEntry::Named(name) => {
                    if let Some(group) = groups.get(name) {
                        stack.extend(group.iter().cloned());
                    } else if let Some(instance) = self.alias(name) {
                        stack.push(instance);
                    } else {
                        return Err(RoutingError::UnknownMiddleware { name: name.clone() });
                    }
                }
            }
        }
        Ok(stack)
    }

    pub(super) fn describe_stack(&self, stack: &MiddlewareStack) -> Vec<String> {
        let parameters: HashMap<_, _> = self
            .parameterized_aliases
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter_map(|(alias, instance)| {
                let (_, parameters) = alias.split_once(':')?;
                Some((middleware_identity(instance), parameters.to_owned()))
            })
            .collect();
        stack
            .iter()
            .map(|instance| {
                let kind = instance.middleware_type_name();
                parameters.get(&middleware_identity(instance)).map_or_else(
                    || kind.to_owned(),
                    |parameters| format!("{kind}:{parameters}"),
                )
            })
            .collect()
    }

    pub(crate) fn resolve_stack<'a>(
        &self,
        entries: impl IntoIterator<Item = &'a MiddlewareEntry>,
        excluded: &[String],
        excluded_types: &[TypeId],
        groups: &HashMap<String, MiddlewareStack>,
    ) -> Result<MiddlewareStack, RoutingError> {
        let mut stack = self.expand(entries, groups)?;
        if !excluded.is_empty() {
            let mut instances = HashSet::new();
            for name in excluded {
                if let Some(group) = groups.get(name) {
                    instances.extend(group.iter().map(middleware_identity));
                } else if let Some(alias) = self.alias(name) {
                    instances.insert(middleware_identity(&alias));
                }
            }
            stack.retain(|item| !instances.contains(&middleware_identity(item)));
        }
        if !excluded_types.is_empty() {
            stack.retain(|item| {
                !excluded_types
                    .iter()
                    .any(|id| item.matches_middleware_type(*id))
            });
        }
        sort_by_priority(&mut stack, &self.priority);
        let mut seen = HashSet::new();
        stack.retain(|instance| seen.insert(middleware_identity(instance)));
        Ok(stack)
    }
}

fn middleware_identity(middleware: &Arc<dyn Middleware>) -> *const () {
    middleware.terminable().map_or_else(
        || Arc::as_ptr(middleware).cast(),
        |terminable| std::ptr::from_ref(terminable).cast(),
    )
}

fn sort_by_priority(stack: &mut [Arc<dyn Middleware>], priority: &[TypeId]) {
    loop {
        let mut previous = None;
        let inversion = stack.iter().enumerate().find_map(|(index, middleware)| {
            let id = middleware.middleware_type_id();
            let rank = priority
                .iter()
                .position(|candidate| *candidate == id)
                .or_else(|| {
                    let fallback = middleware.priority_fallback()?;
                    priority.iter().position(|candidate| *candidate == fallback)
                })?;
            let preceding = previous.replace((index, rank));
            preceding
                .filter(|&(_, prior_rank)| prior_rank > rank)
                .map(|(from, _)| from..=index)
        });
        let Some(inversion) = inversion else {
            return;
        };
        // Move the earlier-priority item just before the preceding ranked item.
        // Intervening unranked middleware keeps its relative order.
        stack[inversion].rotate_right(1);
    }
}
