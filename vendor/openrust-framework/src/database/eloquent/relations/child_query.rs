use std::sync::Arc;

use crate::{
    database::{
        Connection, DatabaseFuture, DatabaseResult, Transaction,
        eloquent::{Builder, ChildQuery, EagerLoads},
        query,
    },
    http::{HttpError, HttpFuture},
    routing::BindingContext,
};

use super::{ExistenceRelation, NestedRelation, PushContext, Relation, RelationCountQuery};

macro_rules! delegate_bound_relation {
    ($bound:ident) => {
        impl<D: NestedRelation> Relation for $bound<D> {
            type Parent = D::Parent;
            type Output = D::Output;

            fn is_empty_collection(output: &Self::Output) -> bool {
                D::is_empty_collection(output)
            }

            fn serialize(output: &Self::Output) -> DatabaseResult<Option<serde_json::Value>> {
                D::serialize(output)
            }

            fn queueable_relations(output: &Self::Output) -> Vec<String> {
                D::queueable_relations(output)
            }

            fn attach_autoload(outputs: &mut [Self::Output]) {
                D::attach_autoload(outputs);
            }

            fn autoload_output(output: &Self::Output) -> Option<Self::Output> {
                D::autoload_output(output)
            }

            fn push_loaded<'a>(
                output: &'a Self::Output,
                context: &'a mut PushContext,
            ) -> DatabaseFuture<'a, (Option<Self::Output>, DatabaseResult<bool>)> {
                D::push_loaded(output, context)
            }

            fn match_results<'a>(
                &'a self,
                parents: &'a [&'a Self::Parent],
            ) -> DatabaseFuture<'a, DatabaseResult<Vec<Self::Output>>> {
                self.descriptor().match_results(parents)
            }

            fn match_results_in_transaction<'a>(
                &'a self,
                parents: &'a [&'a Self::Parent],
                transaction: &'a mut Transaction,
            ) -> DatabaseFuture<'a, DatabaseResult<Vec<Self::Output>>> {
                self.descriptor()
                    .match_results_in_transaction(parents, transaction)
            }
        }

        impl<D: NestedRelation + ExistenceRelation> ExistenceRelation for $bound<D> {
            fn get_relation_existence_query(
                &self,
                connection: &Connection,
                parent_table: &str,
            ) -> DatabaseResult<query::Builder<'static>> {
                self.descriptor()
                    .get_relation_existence_query(connection, parent_table)
            }
        }
    };
}

pub(super) use delegate_bound_relation;

delegate_bound_relation!(ChildQuery);

impl<D: NestedRelation + Clone> NestedRelation for ChildQuery<D> {
    type Related = D::Related;
    const __LIMIT_BOUND_UPDATE_TO_ONE: bool = D::__LIMIT_BOUND_UPDATE_TO_ONE;

    fn aggregate_source(&self, parents: &[&Self::Parent]) -> DatabaseResult<RelationCountQuery> {
        self.descriptor().aggregate_source(parents)
    }

    fn resolve_route_child<'a>(
        &'a self,
        parent: &'a Self::Parent,
        binding: BindingContext<'a>,
    ) -> HttpFuture<'a, Result<Option<Self::Related>, HttpError>> {
        self.descriptor().resolve_route_child(parent, binding)
    }

    fn with_nested(self, nested: EagerLoads<Self::Related>) -> Self {
        let descriptor = self.descriptor().clone().with_nested(nested);
        self.replace_child_descriptor(descriptor)
    }

    fn with_eager_query(self, query: Arc<Builder<'static, Self::Related>>) -> DatabaseResult<Self> {
        let descriptor = self.descriptor().clone().with_eager_query(query)?;
        Ok(self.replace_child_descriptor(descriptor))
    }

    fn with_path_columns(self, columns: Vec<String>) -> DatabaseResult<Self> {
        let descriptor = self.descriptor().clone().with_path_columns(columns)?;
        Ok(self.replace_child_descriptor(descriptor))
    }

    fn with_path_constraint(
        self,
        constrain: impl Fn(query::Conditions, &str) -> query::Conditions + Send + Sync + 'static,
    ) -> DatabaseResult<Self> {
        let descriptor = self.descriptor().clone().with_path_constraint(constrain)?;
        Ok(self.replace_child_descriptor(descriptor))
    }
}
