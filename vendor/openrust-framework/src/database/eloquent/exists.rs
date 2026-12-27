use std::{marker::PhantomData, sync::Arc};

use crate::database::{
    Connection, DatabaseResult,
    query::{self, Conditions},
};

use super::{
    Builder, IntoEager, Model, MorphEager, NamedRelations,
    eager::relation_from,
    morph_field::{AcceptsMorphTarget, MorphMethod, RegisteredMorphTargets},
    named_relations::Descriptor,
    relations::{ExistenceRelation, MorphTarget, MorphTo, NestedRelation},
};

/// 接受属于此模型的关系方法，用于存在性查询。
#[diagnostic::on_unimplemented(
    message = "`{Self}` 不是模型 `{M}` 的关系方法",
    note = "请传入由该模型注册的方法，例如 `Author::posts`"
)]
pub trait IntoHas<M: Model> {
    type Related;

    #[doc(hidden)]
    fn __exists(self, condition: Option<Conditions>) -> Conditions;

    #[doc(hidden)]
    fn __missing(self, condition: Option<Conditions>) -> Conditions
    where
        Self: Sized,
    {
        !self.__exists(condition)
    }
}

pub trait HasMethod<M: Model> {
    type Related;

    fn exists(descriptor: Arc<Descriptor>, condition: Option<Conditions>) -> Conditions;
}

impl<M, R> HasMethod<M> for R
where
    M: Model,
    R: NestedRelation<Parent = M> + ExistenceRelation,
{
    type Related = R::Related;

    fn exists(descriptor: Arc<Descriptor>, condition: Option<Conditions>) -> Conditions {
        Conditions::deferred_relation(move |connection, parent| {
            let mut related =
                related_query::<R>(descriptor.as_ref(), connection, parent, condition.as_ref())?
                    .reorder()
                    .select([query::Expression::new("1")]);
            connection
                .table(parent)
                .exists_conditions(&mut related, false, false)
        })
    }
}

pub(super) fn related_query<R: NestedRelation + ExistenceRelation>(
    descriptor: &Descriptor,
    connection: &Connection,
    parent: &str,
    condition: Option<&Conditions>,
) -> DatabaseResult<query::Builder<'static>> {
    let mut relation = relation_from::<R>(descriptor);
    if let Some(condition) = condition.cloned() {
        relation = relation.with_path_constraint(move |_, qualifier| {
            let mut scoped = condition.clone();
            scoped.qualify_relation_columns(Some(R::Related::metadata().table), qualifier);
            scoped
        })?;
    }
    relation.get_relation_existence_query(connection, parent)
}

impl<M: Model> HasMethod<M> for MorphTo<M> {
    type Related = MorphTarget;

    fn exists(descriptor: Arc<Descriptor>, _: Option<Conditions>) -> Conditions {
        Conditions::deferred_relation(move |connection, parent| {
            let relation = relation_from::<Self>(&*descriptor);
            let kind = format!("{parent}.{}", relation.type_column());
            let predicate = relation.filter_path(
                connection,
                &connection.table(parent),
                "",
                (">=", 1),
                None,
                None,
            )?;
            // 多态类型为空时没有关联模型。让取反也能匹配这一情况。
            Ok(Conditions::default().where_nested(|scope| scope.where_not_null(&kind) & predicate))
        })
    }
}

impl<M: Model, E: super::Morph> HasMethod<M> for super::MorphQuery<M, E> {
    type Related = E;

    fn exists(descriptor: Arc<Descriptor>, condition: Option<Conditions>) -> Conditions {
        <MorphTo<M> as HasMethod<M>>::exists(descriptor, condition)
    }
}

impl<M, R, F> IntoHas<M> for F
where
    M: Model,
    R: HasMethod<M>,
    F: Fn(&M) -> R + Copy + Send + Sync + 'static,
{
    type Related = R::Related;

    fn __exists(self, condition: Option<Conditions>) -> Conditions {
        let (_, descriptor) = NamedRelations::<M>::method_descriptor::<F>();
        R::exists(descriptor, condition)
    }
}

/// 已通过 `NamedRelations::morph_to_method` 注册的反向多态关系方法。
pub trait MorphRelation<M: Model, Targets = RegisteredMorphTargets>:
    Copy + Send + Sync + 'static
{
    /// 为指定目标模型追加预加载关系。
    fn morph_with<N: Model>(self, relations: impl IntoEager<N>) -> MorphEager<M, Targets>
    where
        Targets: AcceptsMorphTarget<N>;

    /// 为指定目标模型配置查询。回调在声明时执行一次。
    fn query<N: Model>(
        self,
        clauses: impl FnOnce(Builder<'static, N>) -> Builder<'static, N>,
    ) -> MorphEager<M, Targets>
    where
        Targets: AcceptsMorphTarget<N>;

    /// 将关系限定到目标模型 `N`。
    fn of<N: Model>(self) -> MorphOf<M, N>
    where
        Targets: AcceptsMorphTarget<N>;

    /// 匹配引用此模型的记录，使用注册的类型别名及目标键。
    fn is<N: Model>(self, model: &N) -> Conditions
    where
        Targets: AcceptsMorphTarget<N>;

    /// 匹配引用任何已注册类型的现存记录的父模型。
    fn exists(self) -> Conditions;
}

impl<M, F, R> MorphRelation<M, R::Targets> for F
where
    M: Model,
    R: MorphMethod<M> + HasMethod<M>,
    F: Fn(&M) -> R + Copy + Send + Sync + 'static,
{
    fn morph_with<N: Model>(self, relations: impl IntoEager<N>) -> MorphEager<M, R::Targets>
    where
        R::Targets: AcceptsMorphTarget<N>,
    {
        MorphEager::for_method::<F>().morph_with(relations)
    }

    fn query<N: Model>(
        self,
        clauses: impl FnOnce(Builder<'static, N>) -> Builder<'static, N>,
    ) -> MorphEager<M, R::Targets>
    where
        R::Targets: AcceptsMorphTarget<N>,
    {
        MorphEager::for_method::<F>().query(clauses)
    }

    fn of<N: Model>(self) -> MorphOf<M, N>
    where
        R::Targets: AcceptsMorphTarget<N>,
    {
        MorphOf {
            descriptor: || NamedRelations::<M>::method_descriptor::<F>().1,
            types: PhantomData,
        }
    }

    #[track_caller]
    fn is<N: Model>(self, model: &N) -> Conditions
    where
        R::Targets: AcceptsMorphTarget<N>,
    {
        let (_, descriptor) = NamedRelations::<M>::method_descriptor::<F>();
        let attributes = model.state().get_attributes().clone();
        Conditions::deferred_relation(move |_, parent| {
            let relation = relation_from::<MorphTo<M>>(&*descriptor);
            relation.typed_identity_condition::<N>(parent, &attributes)
        })
    }

    #[track_caller]
    fn exists(self) -> Conditions {
        self.__exists(None)
    }
}

/// 指定了目标模型类型的反向多态关系。
#[must_use]
pub struct MorphOf<M, N> {
    descriptor: fn() -> Arc<Descriptor>,
    types: PhantomData<fn() -> (M, N)>,
}

impl<M, N> Copy for MorphOf<M, N> {}

impl<M, N> Clone for MorphOf<M, N> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<M: Model, N: Model> MorphOf<M, N> {
    /// 匹配类型为 `N` 且目标记录存在的父模型。
    pub fn exists(self) -> Conditions {
        self.__exists(None)
    }

    /// 匹配类型为 `N` 且目标记录满足条件的父模型。
    pub fn exists_where(self, condition: impl Into<Conditions>) -> Conditions {
        self.__exists(Some(condition.into()))
    }

    fn condition(self, condition: Option<Conditions>, missing: bool) -> Conditions {
        let descriptor = (self.descriptor)();
        Conditions::deferred_relation(move |connection, parent| {
            let relation = relation_from::<MorphTo<M>>(&*descriptor);
            relation.typed_existence_condition::<N>(connection, parent, condition.as_ref(), missing)
        })
    }
}

impl<M: Model, N: Model> IntoHas<M> for MorphOf<M, N> {
    type Related = N;

    fn __exists(self, condition: Option<Conditions>) -> Conditions {
        self.condition(condition, false)
    }

    fn __missing(self, condition: Option<Conditions>) -> Conditions {
        self.condition(condition, true)
    }
}
