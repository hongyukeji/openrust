use std::{any::TypeId, marker::PhantomData};

use futures_util::future::BoxFuture;

use crate::{
    container::ParameterValue,
    database::{
        eloquent::{Model, relations::BelongsTo},
        query::Conditions,
    },
    http::HttpError,
    str::Str as _,
};

use super::{
    __Parameter,
    bound::{RouteModel, RouteModelLookup},
    params::parameter_error,
};

pub type __RouteScopeFuture<'a> = BoxFuture<'a, Result<Option<ParameterValue>, HttpError>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum __RouteScopeSide {
    Parent,
    Child,
}

pub struct __RouteScope {
    pub child: fn() -> TypeId,
    pub parent: fn() -> TypeId,
    pub parent_parameter: fn() -> Option<&'static str>,
    pub side: __RouteScopeSide,
    pub field: &'static str,
    pub name: &'static str,
    pub filtered: bool,
    pub find: for<'a> fn(&'a RouteModelLookup, &'a str, Conditions) -> __RouteScopeFuture<'a>,
}

inventory::collect!(__RouteScope);

pub async fn __find_declared_route_model<M: Model + RouteModel>(
    condition: Conditions,
    parameter: &__Parameter,
    parents: &[__Parameter],
    lookup: &RouteModelLookup,
) -> Result<Option<M>, HttpError> {
    if let Some(parent) = parents.last()
        && let Some(scope) = relationship(TypeId::of::<M>(), parameter, parent)?
    {
        return match (scope.find)(lookup, &parent.name, condition).await? {
            Some(record) => Ok(Some((*record.downcast::<M>()?).clone())),
            None => Ok(None),
        };
    }
    Ok(M::query()?.filter(condition).first().await?)
}

fn relationship(
    child: TypeId,
    parameter: &__Parameter,
    parent: &__Parameter,
) -> Result<Option<&'static __RouteScope>, HttpError> {
    use __RouteScopeSide::{Child, Parent};

    let scopes: Vec<_> = inventory::iter::<__RouteScope>
        .into_iter()
        .filter_map(|scope| {
            ((scope.child)() == child)
                .then(|| (scope.parent_parameter)())
                .flatten()
                .map(|name| (scope, name))
        })
        .collect();
    let aliased_parents: Vec<_> = scopes
        .iter()
        .filter(|(scope, _)| scope.side == Child && scope.field == parent.name)
        .map(|(scope, _)| (scope.parent)())
        .collect();
    let between: Vec<_> = scopes
        .into_iter()
        .filter(|(scope, name)| *name == parent.name || aliased_parents.contains(&(scope.parent)()))
        .map(|(scope, _)| scope)
        .collect();

    let plural = parameter.name.plural();
    let named = |side, field: &str| {
        between
            .iter()
            .copied()
            .find(|scope| scope.side == side && scope.field == field)
    };
    let unique = |side| {
        let scopes: Vec<_> = between
            .iter()
            .copied()
            .filter(|scope| scope.side == side)
            .collect();
        if let [scope] = scopes.as_slice() {
            return Some(*scope);
        }
        let mut unfiltered = scopes.into_iter().filter(|scope| !scope.filtered);
        unfiltered.next().filter(|_| unfiltered.next().is_none())
    };
    let selected = named(Parent, &plural)
        .or_else(|| named(Child, &parent.name))
        .or_else(|| unique(Parent))
        .or_else(|| unique(Child));
    if selected.is_none() && !between.is_empty() {
        let mut names: Vec<_> = between.iter().map(|scope| scope.name).collect();
        names.sort_unstable();
        return Err(parameter_error(format!(
            "无法确定路由参数 `{{{}}}` 通过哪个关系属于 `{{{}}}`：{}。可以将父模型关系命名为 `{plural}`，将子模型关系命名为 `{}`，或调用 `without_scoped_bindings()`。",
            parameter.name,
            parent.name,
            names.join("、"),
            parent.name,
        )));
    }
    Ok(selected)
}

pub struct __RouteParent<M>(PhantomData<fn() -> M>);

impl<M> __RouteParent<M> {
    pub const PROBE: Self = Self(PhantomData);
}

// 在关联目标同时实现 RouteModel 时注册可用的父模型解析器。
pub trait __RouteParentLookup<M> {
    fn parameter(self) -> Option<&'static str>;

    fn load<'a>(
        self,
        lookup: &'a RouteModelLookup,
        name: &'a str,
    ) -> BoxFuture<'a, Result<M, HttpError>>;
}

impl<M: RouteModel> __RouteParentLookup<M> for &&__RouteParent<M> {
    fn parameter(self) -> Option<&'static str> {
        Some(M::PARAMETER)
    }

    fn load<'a>(
        self,
        lookup: &'a RouteModelLookup,
        name: &'a str,
    ) -> BoxFuture<'a, Result<M, HttpError>> {
        Box::pin(lookup.find(name))
    }
}

impl<M: Model> __RouteParentLookup<M> for &__RouteParent<M> {
    fn parameter(self) -> Option<&'static str> {
        None
    }

    fn load<'a>(
        self,
        _: &'a RouteModelLookup,
        name: &'a str,
    ) -> BoxFuture<'a, Result<M, HttpError>> {
        let error = parameter_error(format!("路由参数 `{name}` 的父模型未实现 RouteModel"));
        Box::pin(async move { Err(error) })
    }
}

pub async fn __scope_belongs_to<M: Model, P: Model>(
    relation: BelongsTo<M, P>,
    parent: P,
    condition: Conditions,
    filtered: bool,
) -> Result<Option<ParameterValue>, HttpError> {
    let query = M::query()?.where_belongs_to(&relation, &[parent])?;
    let query = if filtered {
        query.where_has(&relation)?
    } else {
        query
    };
    Ok(query
        .filter(condition)
        .first()
        .await?
        .map(ParameterValue::new))
}
