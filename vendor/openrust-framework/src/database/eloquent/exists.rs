use std::sync::Arc;

use crate::database::query::{self, Conditions};

use super::{
    Model, NamedRelations,
    eager::relation_from,
    named_relations::Descriptor,
    relations::{ExistenceRelation, MorphTarget, MorphTo, NestedRelation, Relation},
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
}

pub trait HasMethod<M: Model>: Relation<Parent = M> {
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
            let mut relation = relation_from::<R>(&*descriptor);
            if let Some(condition) = condition.clone() {
                relation = relation.with_path_constraint(move |_, qualifier| {
                    let mut scoped = condition.clone();
                    scoped.qualify_relation_columns(Some(R::Related::metadata().table), qualifier);
                    scoped
                })?;
            }
            let mut related = relation
                .get_relation_existence_query(connection, parent)?
                .reorder()
                .select([query::Expression::new("1")]);
            connection
                .table(parent)
                .exists_conditions(&mut related, false, false)
        })
    }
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
