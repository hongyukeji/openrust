use std::{
    any::{Any, TypeId},
    collections::HashMap,
    sync::Arc,
};

use crate::{
    container::ParameterValue,
    contracts::routing::{Handler, UrlRoutable},
    http::{HttpError, HttpFuture, RequestParts},
};

pub(crate) type RouteModels = HashMap<String, ParameterValue>;
type Resolve = Arc<
    dyn for<'a> Fn(BindingContext<'a>) -> HttpFuture<'a, Result<Option<ParameterValue>, HttpError>>
        + Send
        + Sync,
>;
type ResolveRelated =
    for<'a> fn(
        &'a ParameterValue,
        TypeId,
        BindingContext<'a>,
    ) -> HttpFuture<'a, Result<Option<Box<dyn Any + Send + Sync>>, HttpError>>;

#[derive(Clone)]
pub(crate) struct Resolver {
    resolve: Resolve,
    related: Option<ResolveRelated>,
}

impl Resolver {
    pub(crate) fn resolve<'a>(
        &self,
        binding: BindingContext<'a>,
    ) -> HttpFuture<'a, Result<Option<ParameterValue>, HttpError>> {
        (self.resolve)(binding)
    }
}

/// The request metadata and lookup key available to a model resolver.
pub struct BindingContext<'a> {
    pub(crate) name: &'a str,
    pub(crate) parent_resolver: Option<&'a Resolver>,
    pub(crate) request: &'a RequestParts,
    pub(crate) value: &'a str,
    pub(crate) field: Option<&'a str>,
    pub(crate) parent: Option<&'a str>,
    pub(crate) with_trashed: bool,
    pub(crate) models: &'a RouteModels,
}

impl<'a> BindingContext<'a> {
    pub fn request(&self) -> &'a RequestParts {
        self.request
    }

    pub fn value(&self) -> &'a str {
        self.value
    }

    pub fn field(&self) -> Option<&'a str> {
        self.field
    }

    pub fn allows_trashed_bindings(&self) -> bool {
        self.with_trashed
    }

    pub fn parent<T: Any>(&self) -> Option<&'a T> {
        self.models.get(self.parent?)?.downcast_ref()
    }

    pub(crate) async fn resolve_parent_relation<T: Send + Sync + 'static>(
        self,
    ) -> Result<Option<T>, HttpError> {
        let (parent, resolve) = self
            .parent
            .and_then(|name| self.models.get(name))
            .zip(self.parent_resolver.and_then(|resolver| resolver.related))
            .ok_or(crate::database::DatabaseError::InvalidQuery(
                "scoped route binding relation",
            ))?;
        resolve(parent, TypeId::of::<T>(), self)
            .await?
            .map(|model| {
                model.downcast::<T>().map(|model| *model).map_err(|_| {
                    crate::database::DatabaseError::InvalidQuery("scoped route binding child type")
                        .into()
                })
            })
            .transpose()
    }
}

#[derive(Clone)]
pub(crate) struct Binding {
    pub(crate) name: String,
    pub(crate) field: Option<String>,
    pub(crate) parent: Option<String>,
    pub(crate) with_trashed: bool,
    pub(crate) resolver: Resolver,
}

#[derive(Clone, Default)]
pub(crate) struct BindingPlan {
    pub(crate) bindings: Vec<Binding>,
    pub(crate) missing: Option<Arc<dyn Handler>>,
}

pub(super) fn resolver<T, F>(resolve: F) -> Resolver
where
    T: Any + Send + Sync,
    F: for<'a> Fn(BindingContext<'a>) -> HttpFuture<'a, Result<Option<T>, HttpError>>
        + Send
        + Sync
        + 'static,
{
    let resolve: Resolve = Arc::new(move |binding| {
        let lookup = resolve(binding);
        Box::pin(async move { Ok(lookup.await?.map(ParameterValue::new)) })
    });
    Resolver {
        resolve,
        related: None,
    }
}

pub(crate) fn model<T: UrlRoutable>() -> Resolver {
    let mut resolver = resolver(|mut binding| {
        binding.field = binding.field.or_else(|| Some(T::get_route_key_name()));
        if binding.parent.is_some() {
            T::resolve_child_route_binding(binding)
        } else {
            T::resolve_route_binding(binding)
        }
    });
    resolver.related = Some(|parent, child, binding| {
        Box::pin(async move {
            let parent = parent.downcast_ref::<T>().ok_or_else(|| {
                HttpError::from(crate::database::DatabaseError::InvalidQuery(
                    "scoped route binding parent type",
                ))
            })?;
            parent.resolve_related_route_binding(child, binding).await
        })
    });
    resolver
}
