//! Model persistence, queries, relationships, and attribute lifecycle.

mod builder;
pub mod casts;
mod collection;
mod column;
mod column_aggregate;
pub mod concerns;
mod detached_autoload;
mod dynamic_relations;
mod eager;
mod exists;
pub mod factories;
mod fields;
mod fill;
mod hooks;
mod join_row;
mod mass_prunable;
mod metadata;
mod model;
mod model_fields;
mod model_list;
mod model_write;
mod morph_eager;
mod morph_field;
mod morph_type;
mod named_relations;
mod observer;
mod persistence;
mod prunable;
mod pruning;
mod queueable;
mod related_batch;
mod relation_count;
pub mod relations;
mod repository;
mod route_binding;
mod scope;
mod serialization;
mod soft_deletes;
mod soft_deleting_scope;
mod strictness;
mod touches;
mod unique_ids;

use std::collections::BTreeMap;

use crate::database::Value;

mod searchable;

pub use crate::model_fields;
pub use builder::{Builder, ChildQuery, DeclaredBuilder, Key, RelationBuilder};
pub use collection::{
    BorrowedRelatedModel, Collection, CollectionModel, MorphCollectionModel, RelatedCollectionModel,
};
pub(crate) use collection::{load_morph_aggregates, load_morph_relation};
#[doc(hidden)]
pub use column::{
    __Date, __Text, __Time, __Timestamp, __Vector, BoundColumnValue, ColumnExpression, ColumnInput,
    IntoColumnValue, JsonColumnType,
};
pub use column::{
    Column, Columns, DeclaredProjection, IntoColumnList, IntoColumnOperand, OrderColumn,
};
pub use column_aggregate::{Numeric, Ordered, QueryTable};
pub(crate) use concerns::has_events::ModelEvents;
pub use concerns::has_events::without_events;
pub use concerns::{
    ModelState,
    has_relationships::EagerLoads,
    queries_relationships::{RelationAggregate, RelationAggregateQuery},
};
pub use dynamic_relations::DynamicRelation;
pub(crate) use dynamic_relations::RelationResolvers;
pub use eager::{Eager, IntoAggregate, IntoCount, IntoEager, Relation};
pub use exists::{IntoHas, MorphOf, MorphRelation};
#[doc(hidden)]
pub use fields::FieldModel as __FieldModel;
pub(crate) use fields::FieldModel;
#[doc(hidden)]
pub use fields::ModelDescription as __ModelDescription;
#[doc(hidden)]
pub use fill::{__FillReplicaColumn, __ReplicaColumn, FilledValue};
pub use fill::{Assignments, Fill, FillRef, FillValue, Replica, update_filled};
pub use hooks::{Change, Changes, Created, Deleted, Draft, Hooks, Updated};
#[doc(hidden)]
pub use inventory as __inventory;
#[doc(hidden)]
pub use join_row::__decode_join_column;
pub use join_row::{
    JoinColumn, JoinMorphColumns, JoinMorphField, JoinRow, JoinValues, Joined, MorphKey,
};
pub use metadata::ModelMetadata;
pub(crate) use model::model_identity;
pub use model::{Model, ModelKeyType};
pub use model_fields::{
    __HiddenColumn, __TrackHiddenColumn, __copy_declared_without_relations,
    __declared_column_changes, __model_column, BelongsTo, BelongsToMany, HasMany, HasManyThrough,
    HasOne, HasOneThrough, MorphMany, MorphOne, MorphToMany, MorphedByMany,
};
pub use model_list::ModelList;
#[doc(hidden)]
pub use model_write::IntoFactoryDefinition;
#[doc(hidden)]
pub use model_write::{
    __create_many, __first_or_create, __insert_rows, __update_or_create, __upsert_rows,
    CreateBuilder, CreateChildren, CreateFields, CreateModel, CreateParent, CreateTarget,
    Decrement, Increment, IntoChildCreates, MassUpdateBuilder, MassUpdateModel, MorphParent,
    MorphParentField, Null, ParentInput, UpdateBuilder, Updates,
};
pub use model_write::{
    CreateMany, FindOrCreate, FoundOrCreated, IntoCreate, IntoMorph, IntoMorphParent, IntoParent,
    IntoRow, UpdateValue,
};
pub use morph_eager::MorphEager;
#[doc(hidden)]
pub use morph_field::{AcceptsMorphTarget, MorphMethod, MorphPair, RegisteredMorphTargets};
pub use morph_field::{MorphQuery, MorphTo};
#[doc(hidden)]
pub use morph_type::{__distinct_morphs, __find_morph, MorphModel, Variant};
pub use morph_type::{Morph, MorphType};
pub use named_relations::{MissingRelation, NamedRelations};
pub use observer::Observer;
pub use persistence::{
    __BindDeclaredKey, __CompareDeclaredKey, __DeclaredKey, __delete_declared, __destroy,
    __fresh_declared, __refresh_declared, __same_declared_connection, __update_declared_values,
    __update_declared_version,
};
#[doc(hidden)]
pub(crate) use persistence::{UpdateGuard, save_guarded_update};
pub use queueable::{ModelCollectionIdentifier, ModelIdentifier, QueueablePivot};
pub use related_batch::{RelatedBatch, RelatedCollection, RelatedModels};
pub use relation_count::{CountOperand, RelationCount, RelationCountSource};
pub use relations::ManyToMany;
pub use repository::{EloquentRepository, Repository};
pub use scope::{NamedScope, Scope};
pub use serialization::VisibilityCondition;
pub use soft_deleting_scope::SoftDeletingScope;
pub(crate) use strictness::ModelPolicies;
pub use touches::Touches;
pub use unique_ids::UniqueId;
#[doc(hidden)]
pub use unique_ids::{__KeyGenerator, __KeyType, __ResolveKeyGenerator};

/// The raw attributes of a model, keyed by column name.
pub type Attributes = BTreeMap<String, Value>;

pub use mass_prunable::MassPrunable;
pub use prunable::Prunable;
pub use pruning::{ModelPruner, ModelPruners};
pub use searchable::{SearchBuilder, SearchColumn, Searchable};
