//! Eloquent model factories for seeders and tests.

use std::{
    any::{Any, TypeId, type_name},
    collections::BTreeMap,
    panic::Location,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use tokio::sync::OnceCell;

use crate::{
    contracts::container::Container as _,
    database::{
        Connection, DatabaseError, DatabaseFuture, DatabaseManager, DatabaseResult, Db,
        Transaction, Value, events::with_query_caller,
    },
    support::{Str, calendar, facades::Config},
};

use super::{
    Attributes, Collection, CreateBuilder, CreateMany, Model, casts,
    collection::{without_relationship_autoloading, without_relationship_autoloading_sync},
    model_write::CreateAttributes,
    persistence,
    relations::{BelongsToMany, Relation},
    soft_deletes,
};

type Definition = dyn Fn(Option<&Connection>, &std::sync::OnceLock<Arc<Faker>>) -> DatabaseResult<Attributes>
    + Send
    + Sync;
type FactoryParentModel = dyn Any + Send + Sync;
type State = dyn Fn(&Attributes, Option<&Connection>, Option<&FactoryParentModel>) -> DatabaseResult<Attributes>
    + Send
    + Sync;
type AsyncCreateCallback<M> =
    dyn Fn(&M) -> DatabaseFuture<'static, DatabaseResult<()>> + Send + Sync;
type MutCreateCallback<M> =
    dyn Fn(&mut M, Option<&FactoryParentModel>) -> DatabaseResult<()> + Send + Sync;

enum CreateCallback<M> {
    Async(Box<AsyncCreateCallback<M>>),
    Mut(Box<MutCreateCallback<M>>),
}

#[derive(Clone, Copy)]
pub(super) enum FactoryBuild {
    Make,
    Create,
    Insert,
}

const INSERT_RELATED: DatabaseError = DatabaseError::InvalidQuery(
    "工厂 insert 无法写入关联记录，请关联或回收已有父模型，或改用 create",
);

#[derive(Clone, Copy)]
struct RelationContext<'a> {
    attributes: Option<&'a (Attributes, Attributes)>,
    parent: &'a FactoryParentModel,
}

impl<'a> RelationContext<'a> {
    fn parent_only(parent: &'a FactoryParentModel) -> Self {
        Self {
            attributes: None,
            parent,
        }
    }
}
type Callback<M> = dyn Fn(&mut M) -> DatabaseResult<()> + Send + Sync;
type PivotResolver<M> = dyn Fn(&M) -> DatabaseResult<Attributes> + Send + Sync;
pub(super) type Relationship<M> = dyn for<'a> Fn(
        &'a Connection,
        &'a mut M,
        &'a [RecycledModel],
    ) -> DatabaseFuture<'a, DatabaseResult<()>>
    + Send
    + Sync;

mod faker;
mod faker_address;
mod faker_file;
mod faker_image;
mod faker_institutions;
mod faker_miscellaneous;
mod faker_payment;
mod faker_provider;
mod faker_ranges;
mod faker_rng;
mod regex_pattern;
mod relationships;
mod typed;
mod typed_parent;

pub use faker::{BooleanChance, Coordinates, CreditCardDetails, Faker, Unique, UniqueFaker, fake};
pub use faker_image::ImageOptions;
pub use faker_provider::{FakerExtension, FakerProvider};
pub use faker_ranges::FakeInteger;

pub use join_children::{FactoryChildInput, FactoryChildOperation};
pub use relationships::{FactoryChild, FactoryParent};
#[doc(hidden)]
pub use typed::{TypedFactory, TypedFactoryBatch};
#[doc(hidden)]
pub use typed_children::{IntoTypedChildren, TypedChildren};
#[doc(hidden)]
pub use typed_parent::{
    FactoryBuildScope, FactoryParentRelation, IntoFactoryParent, SharedFactoryParent,
};
mod join_children;
mod typed_children;

type Parent<M> = dyn Fn(&M) -> DatabaseResult<PreparedParent<M>> + Send + Sync;
type ParentResolver<M> = dyn for<'a> Fn(
        &'a Connection,
        &'a mut M,
        &'a [RecycledModel],
        FactoryBuild,
    ) -> DatabaseFuture<'a, DatabaseResult<()>>
    + Send
    + Sync;
struct PreparedParent<M> {
    foreign_key: Option<String>,
    morph_type: Option<(String, Value)>,
    resolve: Box<ParentResolver<M>>,
}

pub(super) struct FactoryAttributes<M> {
    pub(super) model: M,
    pub(super) definition: EvaluatedFactoryRow<M>,
}

pub(super) struct EvaluatedFactoryRow<M> {
    values: Attributes,
    parents: Vec<PreparedParent<M>>,
}

impl<M> Default for EvaluatedFactoryRow<M> {
    fn default() -> Self {
        Self {
            values: Attributes::new(),
            parents: Vec::new(),
        }
    }
}

type SharedModel = Arc<dyn Any + Send + Sync>;
struct ResolvedParents<R> {
    owners: Mutex<Vec<ResolvedParent<R>>>,
}

struct ResolvedParent<R> {
    child_source: Connection,
    owner_source: Connection,
    scope: Option<Weak<()>>,
    model: Arc<OnceCell<Arc<R>>>,
}

impl<R> ResolvedParents<R> {
    fn new() -> Self {
        Self {
            owners: Mutex::new(Vec::new()),
        }
    }

    fn for_connection(&self, child: &Connection, owner: &Connection) -> Arc<OnceCell<Arc<R>>> {
        let scope = NESTED_FACTORY
            .try_with(|scope| Arc::downgrade(&scope.identity))
            .ok();
        let mut owners = self.owners.lock().unwrap();
        owners.retain(|cached| {
            cached
                .scope
                .as_ref()
                .is_none_or(|identity| identity.strong_count() != 0)
        });
        if let Some(cached) = owners.iter().find(|cached| {
            cached.child_source.same_query_source(child)
                && cached.owner_source.same_query_source(owner)
                && match (&scope, &cached.scope) {
                    (Some(scope), Some(cached)) => scope.ptr_eq(cached),
                    (None, None) => true,
                    _ => false,
                }
        }) {
            return Arc::clone(&cached.model);
        }
        let model = Arc::new(OnceCell::new());
        owners.push(ResolvedParent {
            child_source: child.clone(),
            owner_source: owner.clone(),
            scope,
            model: Arc::clone(&model),
        });
        model
    }
}

type DeferredAttributeResolver = dyn for<'a> Fn(
        &'a Attributes,
        &'a Connection,
        &'a [RecycledModel],
        FactoryBuild,
    ) -> DatabaseFuture<'a, DatabaseResult<Value>>
    + Send
    + Sync;

struct DeferredAttribute {
    name: String,
    model: Option<TypeId>,
    resolve: Box<DeferredAttributeResolver>,
}

/// Identifies a factory-valued parent attribute to exclude from expansion.
pub enum FactoryParentSelector {
    Attribute(String),
    Model(TypeId),
}

impl FactoryParentSelector {
    pub fn attribute(name: impl Into<String>) -> Self {
        Self::Attribute(name.into())
    }

    pub fn model<R: Model>() -> Self {
        Self::Model(TypeId::of::<R>())
    }
}

#[derive(Clone)]
pub(super) struct RecycledModel {
    connection: Connection,
    model: SharedModel,
}

/// 可供工厂复用的单个模型或同类型模型列表。
#[diagnostic::on_unimplemented(message = "`{Self}` 不是可复用的模型或模型列表")]
pub trait IntoModels<M: Model> {
    #[doc(hidden)]
    fn __models(self) -> Vec<M>;
}

impl<M: Model> IntoModels<M> for M {
    fn __models(self) -> Vec<M> {
        vec![self]
    }
}

impl<M: Model> IntoModels<M> for &M {
    fn __models(self) -> Vec<M> {
        vec![M::from_state(self.state().clone())]
    }
}

impl<M: Model> IntoModels<M> for Vec<M> {
    fn __models(self) -> Vec<M> {
        self
    }
}

impl<M: Model> IntoModels<M> for &[M] {
    fn __models(self) -> Vec<M> {
        self.iter()
            .map(|model| M::from_state(model.state().clone()))
            .collect()
    }
}

impl<M: Model> IntoModels<M> for &Vec<M> {
    fn __models(self) -> Vec<M> {
        self.as_slice().__models()
    }
}

impl<M: Model> IntoModels<M> for Vec<&M> {
    fn __models(self) -> Vec<M> {
        self.as_slice().__models()
    }
}

impl<M: Model> IntoModels<M> for &[&M] {
    fn __models(self) -> Vec<M> {
        self.iter()
            .map(|model| M::from_state(model.state().clone()))
            .collect()
    }
}

impl<M: Model, const N: usize> IntoModels<M> for [M; N] {
    fn __models(self) -> Vec<M> {
        self.into()
    }
}

impl<M: Model, const N: usize> IntoModels<M> for &[M; N] {
    fn __models(self) -> Vec<M> {
        self.as_slice().__models()
    }
}

impl<M: Model, const N: usize> IntoModels<M> for [&M; N] {
    fn __models(self) -> Vec<M> {
        self.as_slice().__models()
    }
}

fn recycled_owner<'a, R: Model>(
    pool: &'a [RecycledModel],
    connection: Option<&Connection>,
) -> Option<&'a RecycledModel> {
    let candidates: Vec<_> = pool
        .iter()
        .filter(|entry| {
            entry.model.is::<R>()
                && connection.is_none_or(|source| entry.connection.same_query_source(source))
        })
        .collect();
    fastrand::choice(candidates)
}

/// A named factory definition with a compile-time model binding.
pub trait FactoryDefinition: Sized + 'static {
    type Model: Model;

    fn definition() -> Attributes;

    /// Configures the fresh factory after its initial state is registered.
    fn configure(factory: Factory<Self::Model>) -> Factory<Self::Model> {
        factory
    }

    fn factory() -> Factory<Self::Model> {
        Self::new(Attributes::new())
    }

    /// Builds a factory with an initial state, then applies its configuration.
    #[allow(
        clippy::new_ret_no_self,
        reason = "A named definition returns its typed factory builder"
    )]
    fn new(attributes: Attributes) -> Factory<Self::Model> {
        if attributes.is_empty() {
            Self::configure(Factory::new(Self::definition))
        } else {
            Self::new_with_state(move |_| attributes.clone())
        }
    }

    /// Builds a factory with a computed initial state before configuration.
    fn new_with_state(
        state: impl Fn(&Attributes) -> Attributes + Send + Sync + 'static,
    ) -> Factory<Self::Model> {
        Self::configure(Factory::new(Self::definition).state(state))
    }

    /// Builds a configured factory for the given number of models.
    fn times(count: usize) -> FactoryBatch<Self::Model> {
        Self::factory().count(count)
    }
}

/// Associates a model with the factory definition chosen by its application.
pub trait HasFactory: Model {
    fn factory() -> Factory<Self>;
}

/// A child factory with either a single result or an explicit batch size.
pub enum FactoryChildren<R: Model> {
    Uncounted(Factory<R>),
    Counted(FactoryBatch<R>),
}

impl<R: Model> From<Factory<R>> for FactoryChildren<R> {
    fn from(factory: Factory<R>) -> Self {
        Self::Uncounted(factory)
    }
}

impl<R: Model> From<FactoryBatch<R>> for FactoryChildren<R> {
    fn from(factory: FactoryBatch<R>) -> Self {
        Self::Counted(factory)
    }
}

impl<R: Model> FactoryChildren<R> {
    fn factory(&self) -> &Factory<R> {
        match self {
            Self::Uncounted(factory) => factory,
            Self::Counted(batch) => &batch.factory,
        }
    }

    async fn make(
        &self,
        connection: &Connection,
        pool: &[RecycledModel],
        context: Option<RelationContext<'_>>,
    ) -> DatabaseResult<Vec<R>> {
        match self {
            Self::Uncounted(factory) => Ok(vec![
                factory
                    .make_one_prepared(
                        connection,
                        pool,
                        &std::sync::OnceLock::new(),
                        context,
                        FactoryBuild::Make,
                        |_| Attributes::new(),
                    )
                    .await?,
            ]),
            Self::Counted(batch) => Ok(batch
                .make_with_pool(connection, pool, context)
                .await?
                .into_iter()
                .collect()),
        }
    }
}

#[track_caller]
pub(super) fn factory_child_method<P: Model, R: Model, D: FactoryChild<P, R>>(
    relation: D,
    children: FactoryChildren<R>,
) -> FactoryChildOperation<P> {
    let relation = Arc::new(relation);
    factory_child_operation(move |_| Ok(relation.clone()), children)
}

#[track_caller]
fn factory_child_operation<P: Model, R: Model, D: FactoryChild<P, R>>(
    relation: impl Fn(&P) -> DatabaseResult<Arc<D>> + Send + Sync + 'static,
    children: FactoryChildren<R>,
) -> FactoryChildOperation<P> {
    let count = match &children {
        FactoryChildren::Uncounted(_) => 1,
        FactoryChildren::Counted(batch) => batch.count.load(Ordering::Relaxed),
    };
    assert!(
        !D::__requires_transaction() || !D::__holds_one() || count == 1,
        "单条关系的工厂应生成一条记录，实际设置了 {count} 条"
    );
    let transactional = D::__requires_transaction() || children.factory().requires_callback_scope();
    let operation = Arc::new((relation, children));
    let work: Box<Relationship<P>> = Box::new(move |connection, parent, inherited| {
        let operation = operation.clone();
        Box::pin(async move {
            let (relation, children) = &*operation;
            let relation = relation(parent)?.__prepare(parent)?;
            let factory = children.factory();
            let connection = factory.resolve_related_connection(connection)?;
            let pool = factory.recycle_pool(inherited);
            let context = Some(RelationContext {
                attributes: Some(&relation.attributes),
                parent,
            });
            let mut models = children.make(&connection, &pool, context).await?;
            let callbacks_per_row = factory.has_async_callbacks();
            for child in &mut models {
                if !(relation.save)(parent, child).await? {
                    return Err(DatabaseError::InvalidQuery(
                        "factory child creation cancelled",
                    ));
                }
                factory.create_children(&connection, child, &pool).await?;
                if callbacks_per_row {
                    factory
                        .run_after_creating(std::slice::from_mut(child), Some(parent))
                        .await?;
                }
            }
            if !callbacks_per_row {
                factory
                    .run_after_creating(&mut models, Some(parent))
                    .await?;
            }
            (relation.hold)(parent, models);
            Ok(())
        })
    });
    FactoryChildOperation {
        work,
        transactional,
    }
}

/// Selects generated or already persisted models for a factory attachment.
pub enum FactoryAttachment<R: Model> {
    Generated(Box<FactoryBatch<R>>),
    Uncounted(Box<Factory<R>>),
    Existing(Vec<R>),
}

impl<R: Model> From<Factory<R>> for FactoryAttachment<R> {
    fn from(factory: Factory<R>) -> Self {
        Self::Uncounted(Box::new(factory))
    }
}

impl<R: Model> From<FactoryBatch<R>> for FactoryAttachment<R> {
    fn from(factory: FactoryBatch<R>) -> Self {
        Self::Generated(Box::new(factory))
    }
}

impl<R: Model> From<R> for FactoryAttachment<R> {
    fn from(model: R) -> Self {
        Self::Existing(vec![model])
    }
}

impl<R: Model> From<Vec<R>> for FactoryAttachment<R> {
    fn from(models: Vec<R>) -> Self {
        Self::Existing(models)
    }
}

impl<R: Model> From<Collection<R>> for FactoryAttachment<R> {
    fn from(models: Collection<R>) -> Self {
        Self::Existing(models.into_iter().collect())
    }
}

/// Supplies pivot attributes to each model created by an attached factory.
pub enum FactoryPivot<M: Model> {
    Shared(Attributes),
    Sequence(Vec<Attributes>),
    Resolve(Box<PivotResolver<M>>),
}

impl<M: Model> FactoryPivot<M> {
    pub fn resolve(
        callback: impl Fn(&M) -> DatabaseResult<Attributes> + Send + Sync + 'static,
    ) -> Self {
        Self::Resolve(Box::new(callback))
    }
}

impl<M: Model> From<Attributes> for FactoryPivot<M> {
    fn from(attributes: Attributes) -> Self {
        Self::Shared(attributes)
    }
}

impl<M: Model> From<Vec<Attributes>> for FactoryPivot<M> {
    fn from(attributes: Vec<Attributes>) -> Self {
        Self::Sequence(attributes)
    }
}

/// The position and length seen by an entry in a factory sequence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FactorySequencePosition {
    pub index: usize,
    pub count: usize,
}

type SequenceResolver = dyn Fn(FactorySequencePosition, &Attributes, Option<&FactoryParentModel>) -> Attributes
    + Send
    + Sync;

/// An attribute map or a contextual callback in a factory sequence.
pub struct FactorySequence(SequenceEntry);

enum SequenceEntry {
    Attributes(Attributes),
    Resolve(Box<SequenceResolver>),
}

impl FactorySequence {
    /// Creates an entry that can read the sequence, current attributes and typed parent.
    pub fn resolve<P: Model>(
        callback: impl Fn(FactorySequencePosition, &Attributes, Option<&P>) -> Attributes
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self(SequenceEntry::Resolve(Box::new(
            move |position, attributes, parent| {
                callback(
                    position,
                    attributes,
                    parent.and_then(|parent| parent.downcast_ref::<P>()),
                )
            },
        )))
    }
}

impl From<Attributes> for FactorySequence {
    fn from(attributes: Attributes) -> Self {
        Self(SequenceEntry::Attributes(attributes))
    }
}

/// Selects the records to create with an Eloquent factory.
#[derive(Default)]
pub enum FactoryRecords {
    #[default]
    Default,
    Count(usize),
    Attributes(Vec<Attributes>),
}

impl FactoryRecords {
    fn into_attributes(self, default_count: usize) -> impl Iterator<Item = Attributes> {
        let (count, attributes) = match self {
            Self::Default => (default_count, Vec::new()),
            Self::Count(count) => (count, Vec::new()),
            Self::Attributes(attributes) => (0, attributes),
        };
        attributes
            .into_iter()
            .chain(std::iter::repeat_with(Attributes::new).take(count))
    }
}

// Both factory variants use the same builder transformations.
macro_rules! conditional_states {
    () => {
        /// Transforms this factory when the condition is true.
        #[must_use]
        pub fn when(self, condition: bool, transform: impl FnOnce(Self) -> Self) -> Self {
            self.when_else(condition, transform, core::convert::identity)
        }

        /// Transforms this factory when the condition is false.
        #[must_use]
        pub fn unless(self, condition: bool, transform: impl FnOnce(Self) -> Self) -> Self {
            self.when(!condition, transform)
        }

        /// Applies either the transformation or the fallback.
        #[must_use]
        pub fn when_else(
            self,
            condition: bool,
            transform: impl FnOnce(Self) -> Self,
            fallback: impl FnOnce(Self) -> Self,
        ) -> Self {
            if condition {
                transform(self)
            } else {
                fallback(self)
            }
        }

        /// Applies the transformation on false and the fallback on true.
        #[must_use]
        pub fn unless_else(
            self,
            condition: bool,
            transform: impl FnOnce(Self) -> Self,
            fallback: impl FnOnce(Self) -> Self,
        ) -> Self {
            self.when_else(!condition, transform, fallback)
        }
    };
}

static EXPAND_RELATIONSHIPS_BY_DEFAULT: AtomicBool = AtomicBool::new(true);

tokio::task_local! {
    static NESTED_FACTORY: NestedFactory;
}

pub(super) type RecycledModels = Arc<[RecycledModel]>;

pub(super) fn current_recycled_models() -> RecycledModels {
    NESTED_FACTORY
        .try_with(|scope| scope.recycled.clone())
        .unwrap_or_default()
}

struct NestedFactory {
    source: Connection,
    recycled: RecycledModels,
    identity: Arc<()>,
}

pub(super) async fn with_nested_transaction<'a, T: Send + 'static>(
    transaction: &'a mut Transaction,
    recycled: RecycledModels,
    work: impl FnOnce(&'a mut Transaction) -> DatabaseFuture<'a, DatabaseResult<T>> + Send,
) -> DatabaseResult<T> {
    let identity = NESTED_FACTORY
        .try_with(|scope| scope.identity.clone())
        .unwrap_or_default();
    let scope = NestedFactory {
        source: transaction.get_connection().clone(),
        recycled,
        identity,
    };
    transaction
        .scope_work(|transaction| Box::pin(NESTED_FACTORY.scope(scope, work(transaction))))
        .await
}

/// A model definition with ordered attribute states and relationship callbacks.
pub struct Factory<M: Model> {
    definition: Box<Definition>,
    connection: Option<String>,
    states: Vec<Box<State>>,
    recycled: Vec<RecycledModel>,
    parents: Vec<Box<Parent<M>>>,
    deferred_attributes: Vec<DeferredAttribute>,
    expand_relationships: bool,
    excluded_parents: Vec<FactoryParentSelector>,
    children: Vec<Box<Relationship<M>>>,
    transactional_relations: bool,
    after_making: Vec<Box<Callback<M>>>,
    after_creating: Vec<CreateCallback<M>>,
}

/// 工厂关系可关联一个现有模型，或通过工厂为整批记录生成所属模型。
pub enum FactoryOwner<M: Model> {
    Existing(M),
    Generated(Arc<Factory<M>>),
}

impl<M: Model> From<M> for FactoryOwner<M> {
    fn from(model: M) -> Self {
        Self::Existing(model)
    }
}

impl<M: Model> From<&M> for FactoryOwner<M> {
    fn from(model: &M) -> Self {
        Self::Existing(M::from_state(model.state().clone()))
    }
}

impl<M: Model> From<Factory<M>> for FactoryOwner<M> {
    fn from(factory: Factory<M>) -> Self {
        Self::Generated(Arc::new(factory))
    }
}

impl<M: Model> Factory<M> {
    conditional_states!();

    pub fn new(definition: impl Fn() -> Attributes + Send + Sync + 'static) -> Self {
        Self::from_definition(move |_, _| Ok(definition()))
    }

    /// Defines model attributes using the application's configured Faker locale.
    pub fn with_faker(definition: impl Fn(&Faker) -> Attributes + Send + Sync + 'static) -> Self {
        Self::try_with_faker(move |faker| Ok(definition(faker)))
    }

    /// Defines model attributes with a generator that can return an error.
    pub fn try_with_faker(
        definition: impl Fn(&Faker) -> DatabaseResult<Attributes> + Send + Sync + 'static,
    ) -> Self {
        Self::from_definition(move |connection, faker| {
            if faker.get().is_none() {
                let _ = faker.set(Faker::for_factory(connection)?);
            }
            definition(faker.get().expect("factory generator initialized"))
        })
    }

    fn from_definition(
        definition: impl Fn(
            Option<&Connection>,
            &std::sync::OnceLock<Arc<Faker>>,
        ) -> DatabaseResult<Attributes>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self {
            definition: Box::new(definition),
            connection: None,
            states: Vec::new(),
            recycled: Vec::new(),
            parents: Vec::new(),
            deferred_attributes: Vec::new(),
            expand_relationships: EXPAND_RELATIONSHIPS_BY_DEFAULT.load(Ordering::Relaxed),
            excluded_parents: Vec::new(),
            children: Vec::new(),
            transactional_relations: false,
            after_making: Vec::new(),
            after_creating: Vec::new(),
        }
    }

    /// Selects the connection used by operations without an explicit connection argument.
    #[must_use]
    pub fn connection(mut self, name: Option<&str>) -> Self {
        self.connection = name.map(str::to_owned);
        self
    }

    /// Builds the factory explicitly bound to this model by the application.
    pub fn factory_for_model() -> Self
    where
        M: HasFactory,
    {
        M::factory()
    }

    /// The Rust type name of the model bound to this factory.
    pub fn model_name(&self) -> &'static str {
        type_name::<M>()
    }

    /// Constructs an unsaved model from caller attributes using normal mass assignment.
    pub fn new_model(&self, attributes: Attributes) -> DatabaseResult<M> {
        M::new_instance(attributes)
    }

    pub fn get_connection_name(&self) -> Option<&str> {
        self.connection.as_deref()
    }

    fn resolve_connection(&self) -> DatabaseResult<Connection> {
        Db::connection(self.get_connection_name().or(M::metadata().connection))
    }

    pub(super) fn resolve_create_connection(
        &self,
        inherited: Option<&Connection>,
    ) -> DatabaseResult<Connection> {
        match inherited {
            Some(connection) => self.resolve_related_connection(connection),
            None => self.resolve_connection(),
        }
    }

    fn resolve_related_connection(&self, inherited: &Connection) -> DatabaseResult<Connection> {
        let name = self.get_connection_name().or(M::metadata().connection);
        let connection = match name.filter(|name| *name != inherited.get_name()) {
            Some(name) => match Connection::model_container(Some(inherited)) {
                Some(container) => container
                    .get::<DatabaseManager>("db")?
                    .connection(Some(name))?,
                None => Db::connection(Some(name))?,
            },
            None => inherited.clone(),
        };
        if NESTED_FACTORY
            .try_with(|scope| !scope.source.same_query_source(&connection))
            .unwrap_or(false)
        {
            return Err(DatabaseError::InvalidQuery(
                "嵌套工厂必须使用所属事务的连接",
            ));
        }
        Ok(connection)
    }

    pub(in crate::database::eloquent) async fn create_as_owner(
        self,
        transaction: &mut Transaction,
    ) -> DatabaseResult<M> {
        let connection = self.resolve_related_connection(transaction.get_connection())?;
        if !transaction.belongs_to(&connection) {
            return Err(DatabaseError::InvalidQuery(
                "嵌套工厂必须使用所属事务的连接",
            ));
        }
        // 让工厂状态、关系写入和生命周期回调在已有写连接上运行。
        let pool = self.nested_recycle_pool();
        let owner = with_nested_transaction(transaction, pool.clone(), |_| {
            Box::pin(async move {
                self.resolve_owner_with_pool(&connection, &pool, FactoryBuild::Create)
                    .await
            })
        })
        .await?;
        Ok(Arc::try_unwrap(owner).unwrap_or_else(|owner| M::from_state(owner.state().clone())))
    }

    async fn resolve_owner(
        &self,
        connection: &Connection,
        inherited: &[RecycledModel],
        build: FactoryBuild,
    ) -> DatabaseResult<Arc<M>> {
        let pool = self.recycle_pool(inherited);
        self.resolve_owner_with_pool(connection, &pool, build).await
    }

    async fn resolve_owner_with_pool(
        &self,
        connection: &Connection,
        pool: &[RecycledModel],
        build: FactoryBuild,
    ) -> DatabaseResult<Arc<M>> {
        if let Some(entry) = recycled_owner::<M>(pool, Some(connection)) {
            return Ok(Arc::clone(&entry.model)
                .downcast::<M>()
                .expect("工厂所属模型类型"));
        }
        if matches!(build, FactoryBuild::Insert) {
            return Err(INSERT_RELATED);
        }
        self.create_one_prepared(connection, pool, &std::sync::OnceLock::new(), None, |_| {
            Attributes::new()
        })
        .await
        .map(Arc::new)
    }

    /// Adds a persisted model to the pool used when resolving factory owners.
    #[must_use]
    pub fn recycle<R: Model>(self, models: impl IntoModels<R>) -> Self {
        self.recycle_many(models.__models())
    }

    /// Adds several persisted models of one type to the recycle pool.
    #[must_use]
    pub fn recycle_many<R: Model>(mut self, models: impl IntoIterator<Item = R>) -> Self {
        self.add_recycled(models);
        self
    }

    pub(super) fn add_recycled<R: Model>(&mut self, models: impl IntoIterator<Item = R>) {
        self.recycled.extend(models.into_iter().filter_map(|model| {
            if !model.state().exists() {
                return None;
            }
            Some(RecycledModel {
                connection: model.state().connection.clone()?,
                model: Arc::new(model),
            })
        }));
    }

    /// Selects a recycled model of the requested type without accessing the database.
    pub fn get_random_recycled_model<R: Model>(&self) -> Option<&R> {
        recycled_owner::<R>(&self.recycled, None)?
            .model
            .downcast_ref()
    }

    fn recycle_pool(&self, inherited: &[RecycledModel]) -> Vec<RecycledModel> {
        inherited.iter().chain(&self.recycled).cloned().collect()
    }

    pub(super) fn nested_recycle_pool(&self) -> RecycledModels {
        NESTED_FACTORY
            .try_with(|scope| self.recycle_pool(&scope.recycled))
            .unwrap_or_else(|_| self.recycled.clone())
            .into()
    }

    #[must_use]
    pub fn state(
        mut self,
        state: impl Fn(&Attributes) -> Attributes + Send + Sync + 'static,
    ) -> Self {
        self.states
            .push(Box::new(move |attributes, _, _| Ok(state(attributes))));
        self
    }

    /// Appends a state that can read the enclosing relationship factory's parent.
    #[must_use]
    pub fn state_with_parent<P: Model>(
        mut self,
        state: impl Fn(&Attributes, Option<&P>) -> Attributes + Send + Sync + 'static,
    ) -> Self {
        self.states.push(Box::new(move |attributes, _, parent| {
            Ok(state(
                attributes,
                parent.and_then(|model| model.downcast_ref::<P>()),
            ))
        }));
        self
    }

    /// Runs this transformation before the factory's existing states.
    #[must_use]
    pub fn prepend_state(
        mut self,
        state: impl Fn(&Attributes) -> Attributes + Send + Sync + 'static,
    ) -> Self {
        self.states
            .insert(0, Box::new(move |attributes, _, _| Ok(state(attributes))));
        self
    }

    /// Appends a state that sets one attribute.
    #[must_use]
    pub fn set(self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        let name = name.into();
        let value = value.into();
        self.state(move |_| Attributes::from([(name.clone(), value.clone())]))
    }

    /// Appends the soft-deleted state using the supplied date or the previous local day.
    pub fn trashed(mut self, deleted_at: Option<Value>) -> DatabaseResult<Self> {
        let column = M::metadata()
            .deleted_at
            .ok_or_else(soft_deletes::unsupported)?;
        if let Some(value) = deleted_at.filter(|value| !matches!(value, Value::Null)) {
            return Ok(self.set(column, value));
        }

        let now = jiff::Timestamp::now();
        self.states.push(Box::new(move |_, connection, _| {
            let zone = match connection {
                Some(connection) => connection.model_timezone.clone(),
                None => match Config::get("app.timezone")? {
                    None => jiff::tz::TimeZone::UTC,
                    Some(serde_json::Value::String(zone)) => crate::support::Date::timezone(&zone)
                        .map_err(|_| DatabaseError::InvalidConfiguration("app.timezone"))?,
                    _ => return Err(DatabaseError::InvalidConfiguration("app.timezone")),
                },
            };
            let (_, yesterday) = calendar::date_interval("now", "-1 day", now, zone.clone())
                .map_err(|_| DatabaseError::InvalidQuery("invalid factory deletion timestamp"))?;
            let value = casts::date::format_for_storage(
                yesterday.to_zoned(zone),
                M::metadata().date_format,
            )?;
            Ok(Attributes::from([(column.to_owned(), value)]))
        }));
        Ok(self)
    }

    #[must_use]
    pub fn sequence(self, sequence: impl Fn(usize) -> Attributes + Send + Sync + 'static) -> Self {
        self.sequence_with_state(move |index, _| sequence(index))
    }

    /// Appends a sequence that can read the attributes assembled by earlier states.
    #[must_use]
    pub fn sequence_with_state(
        self,
        sequence: impl Fn(usize, &Attributes) -> Attributes + Send + Sync + 'static,
    ) -> Self {
        self.sequence_with_parent::<M>(move |index, attributes, _| sequence(index, attributes))
    }

    /// Appends a sequence that can read current attributes and a typed parent.
    #[must_use]
    pub fn sequence_with_parent<P: Model>(
        self,
        sequence: impl Fn(usize, &Attributes, Option<&P>) -> Attributes + Send + Sync + 'static,
    ) -> Self {
        let index = AtomicUsize::new(0);
        self.state_with_parent(move |attributes, parent| {
            sequence(index.fetch_add(1, Ordering::Relaxed), attributes, parent)
        })
    }

    /// Cycles through attribute maps and contextual callbacks in declaration order.
    #[must_use]
    pub fn sequence_entries(mut self, entries: Vec<FactorySequence>) -> Self {
        let count = entries.len();
        if count == 0 {
            return self;
        }
        let index = AtomicUsize::new(0);
        self.states.push(Box::new(move |attributes, _, parent| {
            let index = index.fetch_add(1, Ordering::Relaxed);
            Ok(match &entries[index % count].0 {
                SequenceEntry::Attributes(values) => values.clone(),
                SequenceEntry::Resolve(callback) => {
                    callback(FactorySequencePosition { index, count }, attributes, parent)
                }
            })
        }));
        self
    }

    /// Sets the pending batch size to the number of mixed sequence entries.
    pub fn for_each_sequence_entries(self, entries: Vec<FactorySequence>) -> FactoryBatch<M> {
        let count = entries.len();
        self.sequence_entries(entries).count(count)
    }

    /// Sets a sequence of attribute maps and makes the batch as long as the sequence.
    pub fn for_each_sequence(self, states: Vec<Attributes>) -> FactoryBatch<M> {
        self.for_each_sequence_entries(states.into_iter().map(FactorySequence::from).collect())
    }

    /// Cycles through combinations in declaration order without allocating the product.
    pub fn cross_join_sequence(self, sequences: Vec<Vec<Attributes>>) -> DatabaseResult<Self> {
        if sequences.iter().any(Vec::is_empty) {
            return Err(DatabaseError::InvalidQuery(
                "factory cross join sequence is empty",
            ));
        }
        Ok(self.sequence(move |mut index| {
            let selected = sequences.iter().rev().map(|sequence| {
                let state = &sequence[index % sequence.len()];
                index /= sequence.len();
                state
            });
            let mut attributes = Attributes::new();
            for state in selected {
                for (name, value) in state {
                    attributes
                        .entry(name.clone())
                        .or_insert_with(|| value.clone());
                }
            }
            attributes
        }))
    }

    pub fn count(self, count: usize) -> FactoryBatch<M> {
        FactoryBatch {
            factory: self,
            count: AtomicUsize::new(count),
        }
    }

    #[must_use]
    pub fn after_making(
        mut self,
        callback: impl Fn(&mut M) -> DatabaseResult<()> + Send + Sync + 'static,
    ) -> Self {
        self.after_making.push(Box::new(callback));
        self
    }

    /// 在事务提交前，以包含已创建关联的模型执行异步回调。
    ///
    /// 回调拥有模型的副本。回调返回错误时回滚本次工厂写入。
    #[must_use]
    pub fn after_creating<F, Fut>(mut self, callback: F) -> Self
    where
        M: Clone,
        F: Fn(M) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = DatabaseResult<()>> + Send + 'static,
    {
        self.after_creating
            .push(CreateCallback::Async(Box::new(move |model| {
                Box::pin(callback(model.clone()))
            })));
        self
    }

    /// 同步修改工厂返回的模型。修改属性后可由调用方另行保存。
    #[must_use]
    pub fn after_creating_mut(
        mut self,
        callback: impl Fn(&mut M) -> DatabaseResult<()> + Send + Sync + 'static,
    ) -> Self {
        self.after_creating
            .push(CreateCallback::Mut(Box::new(move |model, _| {
                callback(model)
            })));
        self
    }

    /// Registers a creation callback that can read the enclosing relationship factory's parent.
    #[must_use]
    pub fn after_creating_with_parent<P: Model>(
        mut self,
        callback: impl Fn(&mut M, Option<&P>) -> DatabaseResult<()> + Send + Sync + 'static,
    ) -> Self {
        self.after_creating
            .push(CreateCallback::Mut(Box::new(move |model, parent| {
                callback(model, parent.and_then(|model| model.downcast_ref::<P>()))
            })));
        self
    }

    /// Removes the current construction callbacks from this factory.
    #[must_use]
    pub fn without_after_making(mut self) -> Self {
        self.after_making.clear();
        self
    }

    /// Removes the current post-creation callbacks from this factory.
    #[must_use]
    pub fn without_after_creating(mut self) -> Self {
        self.after_creating.clear();
        self
    }

    #[must_use]
    #[track_caller]
    pub fn has<R: Model, I, K>(
        self,
        relation: impl FactoryChildInput<M, R, I, K>,
        children: I,
    ) -> Self {
        self.add_child(relation.__operation(children))
    }

    fn add_child(mut self, operation: FactoryChildOperation<M>) -> Self {
        self.transactional_relations |= operation.transactional;
        self.children.push(operation.work);
        self
    }

    /// Resolves a registered model relationship by name and Rust descriptor type.
    #[must_use]
    pub fn has_named<R: Model, D: Relation<Parent = M> + FactoryChild<M, R>>(
        self,
        name: impl Into<String>,
        children: impl Into<FactoryChildren<R>>,
    ) -> Self {
        let name = name.into();
        self.has_resolved(
            move |model| named_descriptor::<M, D>(model, &name).map(|relation| Arc::new(relation)),
            children.into(),
        )
    }

    /// Infers a child relationship from the related model type.
    #[must_use]
    pub fn has_inferred<R: Model, D: Relation<Parent = M> + FactoryChild<M, R>>(
        self,
        children: impl Into<FactoryChildren<R>>,
    ) -> Self {
        let plural = inferred_relation_name::<R>(2);
        let name = if M::named_relations().contains(&plural) {
            plural
        } else {
            pluralizer::pluralize(&plural, 1, false)
        };
        self.has_named::<R, D>(name, children)
    }

    #[track_caller]
    fn has_resolved<R: Model, D: FactoryChild<M, R>>(
        self,
        relation: impl Fn(&M) -> DatabaseResult<Arc<D>> + Send + Sync + 'static,
        children: FactoryChildren<R>,
    ) -> Self {
        self.add_child(factory_child_operation(relation, children))
    }

    #[must_use]
    pub fn r#for<R: Model>(
        self,
        relation: impl FactoryParent<M, R>,
        owner: impl Into<FactoryOwner<R>>,
    ) -> Self {
        let owner = match owner.into() {
            FactoryOwner::Existing(owner) => return self.for_existing(relation, owner),
            FactoryOwner::Generated(owner) => owner,
        };
        let relation = Arc::new(relation);
        self.for_resolved(move |_| Ok(relation.clone()), owner)
    }

    /// Resolves a registered model relationship by name and Rust descriptor type.
    #[must_use]
    pub fn for_named<R: Model, D: Relation<Parent = M> + FactoryParent<M, R>>(
        self,
        name: impl Into<String>,
        owner: Factory<R>,
    ) -> Self {
        let name = name.into();
        self.for_resolved(
            move |model| named_descriptor::<M, D>(model, &name).map(|relation| Arc::new(relation)),
            Arc::new(owner),
        )
    }

    /// Infers the owner relationship from the owner model type.
    #[must_use]
    pub fn for_inferred<R: Model, D: Relation<Parent = M> + FactoryParent<M, R>>(
        self,
        owner: Factory<R>,
    ) -> Self {
        self.for_named::<R, D>(inferred_relation_name::<R>(1), owner)
    }

    fn for_resolved<R: Model, D: FactoryParent<M, R>>(
        mut self,
        relation: impl Fn(&M) -> DatabaseResult<Arc<D>> + Send + Sync + 'static,
        owner: Arc<Factory<R>>,
    ) -> Self {
        self.transactional_relations |= owner.requires_callback_scope();
        let resolved = Arc::new(ResolvedParents::<R>::new());
        self.parents.push(Box::new(move |model| {
            let relation = relation(model)?.__prepare(model);
            let mut prototype = R::from_state(Default::default());
            prototype.state_mut().connection = model.state().connection.clone();
            let foreign_key = relation.factory_foreign_key().map(str::to_owned);
            let morph_type = relation
                .factory_morph_type(&prototype)?
                .map(|(name, alias)| (name.to_owned(), alias.into()));
            let owner = Arc::clone(&owner);
            let resolved = Arc::clone(&resolved);
            Ok(PreparedParent {
                foreign_key,
                morph_type,
                resolve: Box::new(move |connection, model, inherited, build| {
                    let relation = Arc::clone(&relation);
                    let owner = Arc::clone(&owner);
                    let resolved = Arc::clone(&resolved);
                    Box::pin(async move {
                        let owner_connection = owner.resolve_related_connection(connection)?;
                        let owner = if matches!(build, FactoryBuild::Insert) {
                            owner
                                .resolve_owner(&owner_connection, inherited, build)
                                .await?
                        } else {
                            resolved
                                .for_connection(connection, &owner_connection)
                                .get_or_try_init(|| {
                                    owner.resolve_owner(&owner_connection, inherited, build)
                                })
                                .await?
                                .clone()
                        };
                        relation.associate(model, &owner)
                    })
                }),
            })
        }));
        self
    }

    /// Computes an attribute from the current values after states and overrides.
    #[must_use]
    pub fn attribute(
        mut self,
        name: impl Into<String>,
        resolve: impl Fn(&Attributes) -> DatabaseResult<Value> + Send + Sync + 'static,
    ) -> Self {
        self.set_deferred_attribute(
            name.into(),
            None,
            Box::new(move |values, _, _, _| Box::pin(std::future::ready(resolve(values)))),
        );
        self
    }

    /// Projects an existing model attribute to its primary key.
    #[must_use]
    pub fn model_attribute<R: Model>(self, name: impl Into<String>, model: &R) -> Self {
        let key = model.get_key().cloned().unwrap_or(Value::Null);
        self.attribute(name, move |_| Ok(key.clone()))
    }

    /// Declares a factory-valued foreign key in the model definition.
    #[must_use]
    pub fn parent_attribute<R: Model>(
        mut self,
        name: impl Into<String>,
        owner: Factory<R>,
    ) -> Self {
        self.transactional_relations |= owner.requires_callback_scope();
        let owner = Arc::new(owner);
        self.set_parent_attribute(name.into(), move |_| Arc::clone(&owner))
    }

    /// Computes a factory-valued foreign key from the current attribute values.
    #[must_use]
    pub fn parent_attribute_with<R: Model>(
        self,
        name: impl Into<String>,
        owner: impl Fn(&Attributes) -> Factory<R> + Send + Sync + 'static,
    ) -> Self {
        self.set_parent_attribute(name.into(), move |values| Arc::new(owner(values)))
    }

    fn set_deferred_attribute(
        &mut self,
        name: String,
        model: Option<TypeId>,
        resolve: Box<DeferredAttributeResolver>,
    ) {
        let attribute = DeferredAttribute {
            name,
            model,
            resolve,
        };
        if let Some(existing) = self
            .deferred_attributes
            .iter_mut()
            .find(|existing| existing.name == attribute.name)
        {
            *existing = attribute;
        } else {
            self.deferred_attributes.push(attribute);
        }
    }

    fn set_parent_attribute<R: Model>(
        mut self,
        name: String,
        owner: impl Fn(&Attributes) -> Arc<Factory<R>> + Send + Sync + 'static,
    ) -> Self {
        self.set_deferred_attribute(
            name,
            Some(TypeId::of::<R>()),
            Box::new(move |values, connection, inherited, build| {
                let owner = owner(values);
                Box::pin(async move {
                    let connection = owner.resolve_related_connection(connection)?;
                    let related = owner.resolve_owner(&connection, inherited, build).await?;
                    related
                        .get_key()
                        .filter(|key| !matches!(key, Value::Null))
                        .cloned()
                        .ok_or(DatabaseError::InvalidQuery("factory related primary key"))
                })
            }),
        );
        self
    }

    /// Enables factory-valued parent expansion on newly constructed factories.
    pub fn expand_relationships_by_default() {
        EXPAND_RELATIONSHIPS_BY_DEFAULT.store(true, Ordering::Relaxed);
    }

    /// Disables factory-valued parent expansion on newly constructed factories.
    pub fn dont_expand_relationships_by_default() {
        EXPAND_RELATIONSHIPS_BY_DEFAULT.store(false, Ordering::Relaxed);
    }

    /// Restores the process-wide factory defaults.
    pub fn flush_state() {
        Self::expand_relationships_by_default();
    }

    /// Excludes the selected factory-valued attributes, or all when the list is empty.
    #[must_use]
    pub fn without_parents(mut self, parents: Vec<FactoryParentSelector>) -> Self {
        if parents.is_empty() {
            self.expand_relationships = false;
        } else {
            self.excluded_parents = parents;
        }
        self
    }

    #[must_use]
    pub fn for_existing<R: Model>(self, relation: impl FactoryParent<M, R>, owner: R) -> Self {
        let relation = Arc::new(relation);
        self.for_existing_resolved(move |_| Ok(Arc::clone(&relation)), owner)
    }

    /// Associates an existing model using a registered relationship name and descriptor type.
    #[must_use]
    pub fn for_existing_named<R: Model, D: Relation<Parent = M> + FactoryParent<M, R>>(
        self,
        name: impl Into<String>,
        owner: R,
    ) -> Self {
        let name = name.into();
        self.for_existing_resolved(
            move |model| named_descriptor::<M, D>(model, &name).map(Arc::new),
            owner,
        )
    }

    /// Infers the relationship to an existing owner from its model type.
    #[must_use]
    pub fn for_existing_inferred<R: Model, D: Relation<Parent = M> + FactoryParent<M, R>>(
        self,
        owner: R,
    ) -> Self {
        self.for_existing_named::<R, D>(inferred_relation_name::<R>(1), owner)
    }

    fn for_existing_resolved<R: Model, D: FactoryParent<M, R>>(
        mut self,
        relation: impl Fn(&M) -> DatabaseResult<Arc<D>> + Send + Sync + 'static,
        owner: R,
    ) -> Self {
        let owner = Arc::new(owner);
        self.parents.push(Box::new(move |model| {
            let relation = relation(model)?.__prepare(model);
            let foreign_key = relation.factory_foreign_key().map(str::to_owned);
            let morph_type = relation
                .factory_morph_type(&owner)?
                .map(|(name, alias)| (name.to_owned(), alias.into()));
            let owner = Arc::clone(&owner);
            Ok(PreparedParent {
                foreign_key,
                morph_type,
                resolve: Box::new(move |_, model, _, build| {
                    let relation = Arc::clone(&relation);
                    let owner = Arc::clone(&owner);
                    Box::pin(async move {
                        if matches!(build, FactoryBuild::Insert) && !owner.state().exists() {
                            return Err(INSERT_RELATED);
                        }
                        relation.associate(model, &owner)
                    })
                }),
            })
        }));
        self
    }

    #[must_use]
    pub fn has_attached<R: Model>(
        self,
        relation: impl Into<BelongsToMany<M, R>>,
        models: impl Into<FactoryAttachment<R>>,
        pivot: impl Into<FactoryPivot<M>>,
    ) -> Self {
        let relation = Arc::new(relation.into());
        self.has_attached_resolved(
            move |_| Ok(relation.clone()),
            models.into(),
            pivot.into(),
            None,
        )
    }

    /// Resolves a registered model relationship by name and Rust descriptor type.
    #[must_use]
    pub fn has_attached_named<R: Model, D: Relation<Parent = M> + Into<BelongsToMany<M, R>>>(
        self,
        name: impl Into<String>,
        models: impl Into<FactoryAttachment<R>>,
        pivot: impl Into<FactoryPivot<M>>,
    ) -> Self {
        let name = name.into();
        let resolve_name = name.clone();
        self.has_attached_resolved(
            move |model| {
                named_descriptor::<M, D>(model, &resolve_name)
                    .map(|relation| Arc::new(relation.into()))
            },
            models.into(),
            pivot.into(),
            Some(name),
        )
    }

    /// Infers the plural attachment relationship from the related model type.
    #[must_use]
    pub fn has_attached_inferred<R: Model, D: Relation<Parent = M> + Into<BelongsToMany<M, R>>>(
        self,
        models: impl Into<FactoryAttachment<R>>,
        pivot: impl Into<FactoryPivot<M>>,
    ) -> Self {
        self.has_attached_named::<R, D>(inferred_relation_name::<R>(2), models, pivot)
    }

    fn has_attached_resolved<R: Model>(
        mut self,
        relation: impl Fn(&M) -> DatabaseResult<Arc<BelongsToMany<M, R>>> + Send + Sync + 'static,
        models: FactoryAttachment<R>,
        pivot: FactoryPivot<M>,
        name: Option<String>,
    ) -> Self {
        let models = match models {
            FactoryAttachment::Uncounted(factory) => {
                let count = match &pivot {
                    FactoryPivot::Sequence(states) if !states.is_empty() => states.len(),
                    _ => 1,
                };
                FactoryAttachment::from(factory.count(count))
            }
            models => models,
        };
        if let FactoryAttachment::Generated(factory) = &models {
            self.transactional_relations |= factory.factory.requires_callback_scope();
        }
        let relation = Arc::new((relation, models, pivot, AtomicUsize::new(0), name));
        self.children
            .push(Box::new(move |connection, parent, inherited| {
                let relation = Arc::clone(&relation);
                Box::pin(async move {
                    let (relation, models, pivot, pivot_index, name) = &*relation;
                    let relation = relation(parent)?;
                    let generated;
                    let models: &[R] = match models {
                        FactoryAttachment::Generated(factory) => {
                            let connection =
                                factory.factory.resolve_related_connection(connection)?;
                            let attributes = relation.factory_defaults(&connection)?;
                            generated = factory
                                .create_with_pool(
                                    &connection,
                                    inherited,
                                    Some(RelationContext {
                                        attributes: Some(&attributes),
                                        parent,
                                    }),
                                )
                                .await?;
                            &generated
                        }
                        FactoryAttachment::Uncounted(_) => {
                            unreachable!("attachment count resolved during registration")
                        }
                        FactoryAttachment::Existing(models) => {
                            relation.validate_factory_attachments(parent, models)?;
                            models
                        }
                    };
                    let keys = models
                        .iter()
                        .map(|model| {
                            model
                                .get_attribute(relation.related_key())
                                .filter(|key| !matches!(key, Value::Null))
                                .cloned()
                                .ok_or(DatabaseError::InvalidQuery("factory related primary key"))
                        })
                        .collect::<DatabaseResult<Vec<_>>>()?;
                    if let FactoryPivot::Shared(attributes) = pivot {
                        relation
                            .attach_with(parent, &keys, attributes.clone())
                            .await?;
                    } else {
                        for key in &keys {
                            let attributes = match pivot {
                                FactoryPivot::Shared(_) => unreachable!(),
                                FactoryPivot::Sequence(states) => pivot_index
                                    .fetch_add(1, Ordering::Relaxed)
                                    .checked_rem(states.len())
                                    .map(|offset| states[offset].clone())
                                    .unwrap_or_default(),
                                FactoryPivot::Resolve(resolve) => resolve(parent)?,
                            };
                            relation
                                .attach_with(parent, std::slice::from_ref(key), attributes)
                                .await?;
                        }
                    }
                    if let Some(name) = name
                        && !keys.is_empty()
                        && (parent.relation_loaded(name) || relation.touches_related(parent)?)
                    {
                        parent.load_named(name, relation.as_ref()).await?;
                    }
                    Ok(())
                })
            }));
        self
    }

    pub async fn make(&self) -> DatabaseResult<M> {
        self.make_on(&self.resolve_connection()?).await
    }

    pub async fn make_on(&self, connection: &Connection) -> DatabaseResult<M> {
        self.make_one_on(connection, Attributes::new()).await
    }

    pub async fn make_one(&self, attributes: Attributes) -> DatabaseResult<M> {
        self.make_one_on(&self.resolve_connection()?, attributes)
            .await
    }

    pub async fn make_one_on(
        &self,
        connection: &Connection,
        attributes: Attributes,
    ) -> DatabaseResult<M> {
        self.make_with_state_on(connection, |_| attributes).await
    }

    /// Applies a final state to the accumulated attributes for this operation.
    pub async fn make_with_state(
        &self,
        state: impl FnOnce(&Attributes) -> Attributes + Send,
    ) -> DatabaseResult<M> {
        self.make_with_state_on(&self.resolve_connection()?, state)
            .await
    }

    pub async fn make_with_state_on(
        &self,
        connection: &Connection,
        state: impl FnOnce(&Attributes) -> Attributes + Send,
    ) -> DatabaseResult<M> {
        self.make_one_prepared(
            connection,
            &self.recycled,
            &std::sync::OnceLock::new(),
            None,
            FactoryBuild::Make,
            state,
        )
        .await
    }

    /// Constructs an unsaved model with a parent available to factory states.
    pub async fn make_with_parent<P: Model>(
        &self,
        parent: &P,
        attributes: Attributes,
    ) -> DatabaseResult<M> {
        self.make_with_parent_on(&self.resolve_connection()?, parent, attributes)
            .await
    }

    pub async fn make_with_parent_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        attributes: Attributes,
    ) -> DatabaseResult<M> {
        self.make_with_parent_state_on(connection, parent, |_, _| attributes)
            .await
    }

    /// Builds unsaved models with a final state that can read the parent.
    pub async fn make_with_parent_state<P: Model>(
        &self,
        parent: &P,
        state: impl FnOnce(&Attributes, &P) -> Attributes + Send,
    ) -> DatabaseResult<M> {
        self.make_with_parent_state_on(&self.resolve_connection()?, parent, state)
            .await
    }

    pub async fn make_with_parent_state_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        state: impl FnOnce(&Attributes, &P) -> Attributes + Send,
    ) -> DatabaseResult<M> {
        self.make_one_prepared(
            connection,
            &self.recycled,
            &std::sync::OnceLock::new(),
            Some(RelationContext::parent_only(parent)),
            FactoryBuild::Make,
            |attributes| state(attributes, parent),
        )
        .await
    }

    pub async fn make_many(&self, records: FactoryRecords) -> DatabaseResult<Collection<M>> {
        self.make_many_on(&self.resolve_connection()?, records)
            .await
    }

    pub async fn make_many_on(
        &self,
        connection: &Connection,
        records: FactoryRecords,
    ) -> DatabaseResult<Collection<M>> {
        self.make_many_prepared(connection, records, 1).await
    }

    async fn make_many_prepared(
        &self,
        connection: &Connection,
        records: FactoryRecords,
        default_count: usize,
    ) -> DatabaseResult<Collection<M>> {
        let faker = std::sync::OnceLock::new();
        let mut models = Vec::new();
        for attributes in records.into_attributes(default_count) {
            models.push(
                self.make_one_prepared(
                    connection,
                    &self.recycled,
                    &faker,
                    None,
                    FactoryBuild::Make,
                    |_| attributes,
                )
                .await?,
            );
        }
        Ok(Collection::new(models).without_relationship_autoloading())
    }

    /// Returns a reusable callback that creates the model when awaited.
    #[track_caller]
    pub fn lazy<'a>(
        &'a self,
        attributes: Attributes,
    ) -> impl Fn() -> DatabaseFuture<'a, DatabaseResult<M>> + 'a {
        let caller = Location::caller();
        move || {
            Box::pin(with_query_caller(
                caller,
                self.create_one(attributes.clone()),
            ))
        }
    }

    /// Creates models with a parent available to states and afterCreating callbacks.
    #[track_caller]
    pub fn create_with_parent<P: Model>(
        &self,
        parent: &P,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<M>> {
        self.create_with_parent_state(parent, |_, _| attributes)
    }

    #[track_caller]
    pub fn create_with_parent_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<M>> {
        self.create_with_parent_state_on(connection, parent, |_, _| attributes)
    }

    /// Persists models with a final state that can read the parent.
    #[track_caller]
    pub fn create_with_parent_state<P: Model>(
        &self,
        parent: &P,
        state: impl FnOnce(&Attributes, &P) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(Location::caller(), async move {
            self.create_with_parent_state_on(&self.resolve_connection()?, parent, state)
                .await
        })
    }

    #[track_caller]
    pub fn create_with_parent_state_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        state: impl FnOnce(&Attributes, &P) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(Location::caller(), async move {
            self.create_one_prepared(
                connection,
                &self.recycled,
                &std::sync::OnceLock::new(),
                Some(RelationContext::parent_only(parent)),
                |attributes| state(attributes, parent),
            )
            .await
        })
    }

    /// Creates models with parent context while suppressing Eloquent events.
    #[track_caller]
    pub fn create_quietly_with_parent<P: Model>(
        &self,
        parent: &P,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<M>> {
        M::without_events(self.create_with_parent(parent, attributes))
    }

    #[track_caller]
    pub fn create_quietly_with_parent_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<M>> {
        M::without_events(self.create_with_parent_on(connection, parent, attributes))
    }

    /// Applies a final parent-aware state while suppressing model events.
    #[track_caller]
    pub fn create_quietly_with_parent_state<P: Model>(
        &self,
        parent: &P,
        state: impl FnOnce(&Attributes, &P) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(Location::caller(), async move {
            self.create_quietly_with_parent_state_on(&self.resolve_connection()?, parent, state)
                .await
        })
    }

    #[track_caller]
    pub fn create_quietly_with_parent_state_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        state: impl FnOnce(&Attributes, &P) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        M::without_events(self.create_with_parent_state_on(connection, parent, state))
    }

    /// Returns a reusable callback borrowing the parent until invocation.
    #[track_caller]
    pub fn lazy_with_parent<'a, P: Model>(
        &'a self,
        parent: &'a P,
        attributes: Attributes,
    ) -> impl Fn() -> DatabaseFuture<'a, DatabaseResult<M>> + 'a {
        let caller = Location::caller();
        move || {
            Box::pin(with_query_caller(
                caller,
                self.create_with_parent(parent, attributes.clone()),
            ))
        }
    }

    /// 立即求值工厂定义和状态，返回可继续设置字段的单条创建构建器。
    ///
    /// 关联解析、模型钩子和写入在等待构建器时执行。
    ///
    /// # Panics
    ///
    /// 在应用作用域外调用会触发 panic。
    #[track_caller]
    pub fn create(self) -> M::Create {
        CreateBuilder::from_factory(self).into()
    }

    /// 直接插入一行。需要创建关联或运行创建后回调时使用 `create`。
    #[track_caller]
    pub fn insert(&self, attributes: Attributes) -> impl Future<Output = DatabaseResult<()>> {
        with_query_caller(Location::caller(), async move {
            self.insert_one_prepared(&self.resolve_connection()?, None, attributes)
                .await
        })
    }

    #[track_caller]
    pub fn insert_on(
        &self,
        connection: &Connection,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<()>> {
        with_query_caller(
            Location::caller(),
            self.insert_one_prepared(connection, None, attributes),
        )
    }

    /// Inserts a model constructed with a parent available to factory states.
    #[track_caller]
    pub fn insert_with_parent<P: Model>(
        &self,
        parent: &P,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<()>> {
        with_query_caller(Location::caller(), async move {
            self.insert_one_prepared(
                &self.resolve_connection()?,
                Some(RelationContext::parent_only(parent)),
                attributes,
            )
            .await
        })
    }

    #[track_caller]
    pub fn insert_with_parent_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<()>> {
        with_query_caller(
            Location::caller(),
            self.insert_one_prepared(
                connection,
                Some(RelationContext::parent_only(parent)),
                attributes,
            ),
        )
    }

    async fn insert_one_prepared(
        &self,
        connection: &Connection,
        relation: Option<RelationContext<'_>>,
        attributes: Attributes,
    ) -> DatabaseResult<()> {
        self.validate_insert()?;
        let model = self
            .make_one_prepared(
                connection,
                &self.recycled,
                &std::sync::OnceLock::new(),
                relation,
                FactoryBuild::Insert,
                |_| attributes,
            )
            .await?;
        Self::insert_models(connection, vec![model]).await?;
        Ok(())
    }

    pub(super) fn validate_insert(&self) -> DatabaseResult<()> {
        if !self.after_creating.is_empty() {
            return Err(DatabaseError::InvalidQuery(
                "工厂 insert 无法运行 after_creating 回调，请改用 create",
            ));
        }
        if !self.children.is_empty() {
            return Err(INSERT_RELATED);
        }
        Ok(())
    }

    pub(super) async fn insert_models(
        connection: &Connection,
        models: Vec<M>,
    ) -> DatabaseResult<u64> {
        // 为 SQLite、PostgreSQL 和 MySQL 使用同一个保守的绑定参数上限。
        const PARAMETERS: usize = 30_000;

        let query = M::query_on(connection).without_global_scopes();
        let rows = if M::__declared_columns().is_empty() {
            let projected = models
                .into_iter()
                .map(|mut model| {
                    model.set_hidden(&[]);
                    super::serialization::projected_attributes(&model)
                        .map(|(name, value)| Ok((name.clone(), value?)))
                        .collect::<DatabaseResult<Attributes>>()
                })
                .collect::<DatabaseResult<Vec<_>>>()?;
            query.fill_for_insert(projected).await?
        } else {
            let time = persistence::declared_insert_timestamp::<M>(connection)?;
            let mut rows = Vec::with_capacity(models.len());
            for model in models {
                rows.push(
                    persistence::prepare_declared_model(
                        connection,
                        model,
                        M::__required_create_columns(),
                        time.as_ref(),
                    )
                    .await?,
                );
            }
            rows
        };
        let table = M::metadata().table;
        let mut inserted = 0;
        for run in rows.chunk_by(|left, right| !left.is_empty() && left.keys().eq(right.keys())) {
            let chunk_size = (PARAMETERS / run[0].len().max(1)).max(1);
            for chunk in run.chunks(chunk_size) {
                inserted += connection.table(table).insert_count(chunk).await?;
            }
        }
        Ok(inserted)
    }

    #[track_caller]
    pub fn create_on(&self, connection: &Connection) -> impl Future<Output = DatabaseResult<M>> {
        self.create_one_on(connection, Attributes::new())
    }

    #[track_caller]
    pub fn create_one(&self, attributes: Attributes) -> impl Future<Output = DatabaseResult<M>> {
        self.create_with_state(|_| attributes)
    }

    #[track_caller]
    pub fn create_one_on(
        &self,
        connection: &Connection,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<M>> {
        self.create_with_state_on(connection, |_| attributes)
    }

    /// Applies a final state to the accumulated attributes for this operation.
    #[track_caller]
    pub fn create_with_state(
        &self,
        state: impl FnOnce(&Attributes) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(Location::caller(), async move {
            self.create_with_state_on(&self.resolve_connection()?, state)
                .await
        })
    }

    #[track_caller]
    pub fn create_with_state_on(
        &self,
        connection: &Connection,
        state: impl FnOnce(&Attributes) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(Location::caller(), async move {
            self.create_one_prepared(
                connection,
                &self.recycled,
                &std::sync::OnceLock::new(),
                None,
                state,
            )
            .await
        })
    }

    #[track_caller]
    pub fn create_one_quietly(
        &self,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<M>> {
        M::without_events(self.create_one(attributes))
    }

    #[track_caller]
    pub fn create_one_quietly_on(
        &self,
        connection: &Connection,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<M>> {
        M::without_events(self.create_one_on(connection, attributes))
    }

    #[track_caller]
    pub fn create_many(
        &self,
        records: FactoryRecords,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        with_query_caller(Location::caller(), async move {
            self.create_many_prepared(&self.resolve_connection()?, records, 1)
                .await
        })
    }

    #[track_caller]
    pub fn create_many_on(
        &self,
        connection: &Connection,
        records: FactoryRecords,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        with_query_caller(Location::caller(), async move {
            self.create_many_prepared(connection, records, 1).await
        })
    }

    #[track_caller]
    pub fn create_many_quietly(
        &self,
        records: FactoryRecords,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        M::without_events(self.create_many(records))
    }

    #[track_caller]
    pub fn create_many_quietly_on(
        &self,
        connection: &Connection,
        records: FactoryRecords,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        M::without_events(self.create_many_on(connection, records))
    }

    fn create_many_prepared<'a>(
        &'a self,
        connection: &'a Connection,
        records: FactoryRecords,
        default_count: usize,
    ) -> DatabaseFuture<'a, DatabaseResult<Collection<M>>> {
        self.creating(
            connection,
            true,
            Box::pin(async move {
                let models = self
                    .create_many_unscoped(connection, &self.recycled, records, default_count)
                    .await?;
                Ok(Collection::new(models).without_relationship_autoloading())
            }),
        )
    }

    async fn create_many_unscoped(
        &self,
        connection: &Connection,
        pool: &[RecycledModel],
        records: FactoryRecords,
        default_count: usize,
    ) -> DatabaseResult<Vec<M>> {
        let faker = std::sync::OnceLock::new();
        let attributes = records.into_attributes(default_count);
        let mut models = Vec::with_capacity(attributes.size_hint().0);
        for attributes in attributes {
            models.push(
                self.create_one_unscoped(connection, pool, &faker, None, |_| attributes)
                    .await?,
            );
        }
        Ok(models)
    }

    pub(super) async fn run_counted_create(
        self,
        definitions: Vec<EvaluatedFactoryRow<M>>,
    ) -> DatabaseResult<Vec<M>> {
        let connection = self.resolve_connection()?;
        self.in_creation_transaction(
            &connection,
            Box::pin(async {
                let pool = current_recycled_models();
                let mut models = Vec::with_capacity(definitions.len());
                for definition in definitions {
                    models.push(
                        self.create_evaluated_unscoped(
                            &connection,
                            &pool,
                            FactoryAttributes {
                                model: Self::draft_model(&connection),
                                definition,
                            },
                            CreateAttributes::default(),
                        )
                        .await?,
                    );
                }
                Ok(models)
            }),
        )
        .await
    }

    #[track_caller]
    pub fn create_quietly(&self) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(Location::caller(), async move {
            self.create_quietly_on(&self.resolve_connection()?).await
        })
    }

    #[track_caller]
    pub fn create_quietly_on(
        &self,
        connection: &Connection,
    ) -> impl Future<Output = DatabaseResult<M>> {
        M::without_events(self.create_on(connection))
    }

    /// Applies a final state while suppressing model events.
    #[track_caller]
    pub fn create_quietly_with_state(
        &self,
        state: impl FnOnce(&Attributes) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        M::without_events(self.create_with_state(state))
    }

    #[track_caller]
    pub fn create_quietly_with_state_on(
        &self,
        connection: &Connection,
        state: impl FnOnce(&Attributes) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        M::without_events(self.create_with_state_on(connection, state))
    }

    /// Expands the factory definition and parent keys without applying model casts or callbacks.
    pub async fn raw(&self) -> DatabaseResult<Attributes> {
        self.raw_on(&self.resolve_connection()?).await
    }

    pub async fn raw_on(&self, connection: &Connection) -> DatabaseResult<Attributes> {
        self.raw_with_state_on(connection, |_| Attributes::new())
            .await
    }

    /// Expands raw attributes with a one-time override after the configured states.
    pub async fn raw_with(&self, attributes: Attributes) -> DatabaseResult<Attributes> {
        self.raw_with_on(&self.resolve_connection()?, attributes)
            .await
    }

    pub async fn raw_with_on(
        &self,
        connection: &Connection,
        attributes: Attributes,
    ) -> DatabaseResult<Attributes> {
        self.raw_with_state_on(connection, |_| attributes).await
    }

    /// Computes the last state from the accumulated attributes before expansion.
    pub async fn raw_with_state(
        &self,
        state: impl FnOnce(&Attributes) -> Attributes + Send,
    ) -> DatabaseResult<Attributes> {
        self.raw_with_state_on(&self.resolve_connection()?, state)
            .await
    }

    pub async fn raw_with_state_on(
        &self,
        connection: &Connection,
        state: impl FnOnce(&Attributes) -> Attributes + Send,
    ) -> DatabaseResult<Attributes> {
        self.raw_attributes(connection, &std::sync::OnceLock::new(), None, state)
            .await
    }

    /// Expands raw attributes with a parent available to the configured and final states.
    pub async fn raw_with_parent<P: Model>(
        &self,
        parent: &P,
        state: impl FnOnce(&Attributes, &P) -> Attributes + Send,
    ) -> DatabaseResult<Attributes> {
        self.raw_with_parent_on(&self.resolve_connection()?, parent, state)
            .await
    }

    pub async fn raw_with_parent_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        state: impl FnOnce(&Attributes, &P) -> Attributes + Send,
    ) -> DatabaseResult<Attributes> {
        let context = RelationContext::parent_only(parent);
        self.raw_attributes(
            connection,
            &std::sync::OnceLock::new(),
            Some(context),
            |attributes| state(attributes, parent),
        )
        .await
    }

    async fn raw_attributes(
        &self,
        connection: &Connection,
        faker: &std::sync::OnceLock<Arc<Faker>>,
        context: Option<RelationContext<'_>>,
        state: impl FnOnce(&Attributes) -> Attributes + Send,
    ) -> DatabaseResult<Attributes> {
        let mut pending = self.prepare_attributes(connection, context, faker)?;
        let attributes = state(&pending.definition.values);
        pending.definition.values.extend(attributes);
        self.resolve_attributes(connection, &self.recycled, &mut pending, FactoryBuild::Make)
            .await?;
        let mut expanded = pending.model.state().attributes.clone();
        expanded.extend(pending.definition.values);
        Ok(expanded)
    }

    async fn apply_attributes(
        connection: &Connection,
        mut model: M,
        attributes: Attributes,
    ) -> DatabaseResult<M> {
        // Keep model-specific assignment hooks, including temporary attributes.
        model.state_mut().connection = Some(connection.clone());
        model.force_fill_async(attributes).await?;
        Ok(model)
    }

    fn prepare_attributes(
        &self,
        connection: &Connection,
        relation: Option<RelationContext<'_>>,
        faker: &std::sync::OnceLock<Arc<Faker>>,
    ) -> DatabaseResult<FactoryAttributes<M>> {
        self.prepare_draft(Self::draft_model(connection), connection, relation, faker)
    }

    fn draft_model(connection: &Connection) -> M {
        let mut model = M::from_state(Default::default());
        model.state_mut().connection = Some(connection.clone());
        model
    }

    #[track_caller]
    fn definition_connection(&self) -> Option<Connection> {
        assert!(
            crate::support::facades::current_container().is_some(),
            "模型工厂必须在应用作用域内求值"
        );
        // 求值可以使用应用配置，写入时才要求目标连接存在。
        self.resolve_connection().ok()
    }

    #[track_caller]
    pub(super) fn evaluate_one(&self) -> DatabaseResult<EvaluatedFactoryRow<M>> {
        let connection = self.definition_connection();
        without_relationship_autoloading_sync(|| {
            self.evaluate_definition(connection.as_ref(), &std::sync::OnceLock::new())
        })
    }

    #[track_caller]
    pub(super) fn evaluate_rows(
        &self,
        count: usize,
    ) -> DatabaseResult<Vec<EvaluatedFactoryRow<M>>> {
        if count == 0 {
            return Ok(Vec::new());
        }
        let connection = self.definition_connection();
        without_relationship_autoloading_sync(|| {
            let faker = std::sync::OnceLock::new();
            (0..count)
                .map(|_| self.evaluate_definition(connection.as_ref(), &faker))
                .collect()
        })
    }

    fn evaluate_definition(
        &self,
        connection: Option<&Connection>,
        faker: &std::sync::OnceLock<Arc<Faker>>,
    ) -> DatabaseResult<EvaluatedFactoryRow<M>> {
        let mut model = M::from_state(Default::default());
        model.state_mut().connection = connection.cloned();
        self.prepare_definition(&model, connection, None, faker)
    }

    fn prepare_draft(
        &self,
        model: M,
        connection: &Connection,
        relation: Option<RelationContext<'_>>,
        faker: &std::sync::OnceLock<Arc<Faker>>,
    ) -> DatabaseResult<FactoryAttributes<M>> {
        let definition = self.prepare_definition(&model, Some(connection), relation, faker)?;
        Ok(FactoryAttributes { model, definition })
    }

    fn prepare_definition(
        &self,
        model: &M,
        connection: Option<&Connection>,
        relation: Option<RelationContext<'_>>,
        faker: &std::sync::OnceLock<Arc<Faker>>,
    ) -> DatabaseResult<EvaluatedFactoryRow<M>> {
        let mut attributes = (self.definition)(connection, faker)?;
        let mut parents = Vec::with_capacity(self.parents.len());
        for parent in &self.parents {
            let parent = parent(model)?;
            if let Some(name) = &parent.foreign_key {
                attributes.remove(name);
            }
            if let Some((name, alias)) = &parent.morph_type {
                attributes.insert(name.clone(), alias.clone());
            }
            parents.push(parent);
        }
        if let Some(defaults) = relation.and_then(|context| context.attributes) {
            attributes.extend(defaults.0.clone());
        }
        for state in &self.states {
            let changes = state(
                &attributes,
                connection,
                relation.map(|context| context.parent),
            )?;
            attributes.extend(changes);
        }
        if let Some(defaults) = relation.and_then(|context| context.attributes) {
            attributes.extend(defaults.1.clone());
        }
        Ok(EvaluatedFactoryRow {
            values: attributes,
            parents,
        })
    }

    async fn resolve_attributes(
        &self,
        connection: &Connection,
        pool: &[RecycledModel],
        pending: &mut FactoryAttributes<M>,
        build: FactoryBuild,
    ) -> DatabaseResult<()> {
        let mut last_parent = BTreeMap::new();
        let definition = &mut pending.definition;
        for (index, parent) in definition.parents.iter().enumerate() {
            if let Some(key) = &parent.foreign_key {
                last_parent.insert(key, index);
            }
        }
        for (index, parent) in definition.parents.iter().enumerate() {
            if let Some(key) = &parent.foreign_key
                && (definition.values.contains_key(key) || last_parent[key] != index)
            {
                continue;
            }
            (parent.resolve)(connection, &mut pending.model, pool, build).await?;
        }
        self.expand_deferred_attributes(
            connection,
            &pending.model,
            &mut definition.values,
            pool,
            &last_parent,
            build,
        )
        .await
    }

    async fn expand_deferred_attributes(
        &self,
        connection: &Connection,
        model: &M,
        values: &mut Attributes,
        pool: &[RecycledModel],
        explicit_parents: &BTreeMap<&String, usize>,
        build: FactoryBuild,
    ) -> DatabaseResult<()> {
        if self.deferred_attributes.is_empty() {
            return Ok(());
        }
        let mut resolved = model.state().attributes.clone();
        resolved.extend(values.clone());
        for attribute in &self.deferred_attributes {
            if values.contains_key(&attribute.name)
                || explicit_parents.contains_key(&attribute.name)
            {
                continue;
            }
            let excluded = attribute.model.is_some()
                && (!self.expand_relationships
                    || self.excluded_parents.iter().any(|selector| match selector {
                        FactoryParentSelector::Attribute(name) => *name == attribute.name,
                        FactoryParentSelector::Model(model) => Some(*model) == attribute.model,
                    }));
            let value = if excluded {
                Value::Null
            } else {
                (attribute.resolve)(&resolved, connection, pool, build).await?
            };
            resolved.insert(attribute.name.clone(), value.clone());
            values.insert(attribute.name.clone(), value);
        }
        Ok(())
    }

    async fn make_one_prepared(
        &self,
        connection: &Connection,
        pool: &[RecycledModel],
        faker: &std::sync::OnceLock<Arc<Faker>>,
        context: Option<RelationContext<'_>>,
        build: FactoryBuild,
        state: impl FnOnce(&Attributes) -> Attributes + Send,
    ) -> DatabaseResult<M> {
        without_relationship_autoloading(async {
            let pending = self.prepare_attributes(connection, context, faker)?;
            let attributes = state(&pending.definition.values);
            let mut model = self
                .build_model(
                    connection,
                    pool,
                    pending,
                    CreateAttributes::new(attributes),
                    build,
                )
                .await?;
            if !matches!(build, FactoryBuild::Insert) {
                self.run_callbacks(std::slice::from_mut(&mut model), &self.after_making)?;
            }
            Ok(model)
        })
        .await
    }

    pub(super) async fn build_model(
        &self,
        connection: &Connection,
        pool: &[RecycledModel],
        mut pending: FactoryAttributes<M>,
        attributes: CreateAttributes,
        build: FactoryBuild,
    ) -> DatabaseResult<M> {
        pending.definition.values.extend(attributes.values);
        self.resolve_attributes(connection, pool, &mut pending, build)
            .await?;
        if matches!(build, FactoryBuild::Create) {
            let changes = M::__creating(
                &pending.definition.values,
                &attributes.untyped,
                Some(&pending.model.state().attributes),
            )
            .await?;
            pending.definition.values.extend(changes);
        }
        Self::apply_attributes(connection, pending.model, pending.definition.values).await
    }

    pub(super) async fn make_declared(
        &self,
        connection: &Connection,
        pool: &[RecycledModel],
        pending: FactoryAttributes<M>,
        attributes: CreateAttributes,
    ) -> DatabaseResult<M> {
        without_relationship_autoloading(async {
            let mut model = self
                .build_model(connection, pool, pending, attributes, FactoryBuild::Create)
                .await?;
            self.run_callbacks(std::slice::from_mut(&mut model), &self.after_making)?;
            Ok(model)
        })
        .await
    }

    pub(super) async fn create_declared_children(
        &self,
        connection: &Connection,
        model: &mut M,
        pool: &[RecycledModel],
    ) -> DatabaseResult<()> {
        self.create_children(connection, model, pool).await
    }

    pub(super) async fn after_declared(&self, model: &mut M) -> DatabaseResult<()> {
        self.run_after_creating(std::slice::from_mut(model), None)
            .await
    }

    fn requires_callback_scope(&self) -> bool {
        self.transactional_relations || self.has_async_callbacks()
    }

    fn has_async_callbacks(&self) -> bool {
        self.after_creating
            .iter()
            .any(|callback| matches!(callback, CreateCallback::Async(_)))
    }

    fn creating<'a, T: Send + 'static>(
        &self,
        connection: &'a Connection,
        batch: bool,
        work: DatabaseFuture<'a, DatabaseResult<T>>,
    ) -> DatabaseFuture<'a, DatabaseResult<T>> {
        let declared = !M::__declared_columns().is_empty();
        let atomic_batch = declared && batch;
        let needs_transaction = self.requires_callback_scope()
            || declared
                && (!self.parents.is_empty()
                    || !self.children.is_empty()
                    || !self.after_creating.is_empty()
                    || self
                        .deferred_attributes
                        .iter()
                        .any(|attribute| attribute.model.is_some()));
        if !atomic_batch && (!needs_transaction || NESTED_FACTORY.try_with(|_| ()).is_ok()) {
            return work;
        }
        self.in_creation_transaction(connection, work)
    }

    fn in_creation_transaction<'a, T: Send + 'static>(
        &self,
        connection: &'a Connection,
        work: DatabaseFuture<'a, DatabaseResult<T>>,
    ) -> DatabaseFuture<'a, DatabaseResult<T>> {
        let scope = NestedFactory {
            source: connection.clone(),
            recycled: self.nested_recycle_pool(),
            // 新事务或保存点的所属模型缓存不会沿用已回滚的模型。
            identity: Arc::new(()),
        };
        Box::pin(async move {
            let mut transaction = connection.begin_transaction().await?;
            let result = transaction
                .scope_work(|_| Box::pin(NESTED_FACTORY.scope(scope, work)))
                .await;
            persistence::finish_transaction(&mut transaction, result).await
        })
    }

    fn create_one_prepared<'a>(
        &'a self,
        connection: &'a Connection,
        pool: &'a [RecycledModel],
        faker: &'a std::sync::OnceLock<Arc<Faker>>,
        context: Option<RelationContext<'a>>,
        state: impl FnOnce(&Attributes) -> Attributes + Send + 'a,
    ) -> DatabaseFuture<'a, DatabaseResult<M>> {
        self.creating(
            connection,
            false,
            Box::pin(self.create_one_unscoped(connection, pool, faker, context, state)),
        )
    }

    async fn create_one_unscoped(
        &self,
        connection: &Connection,
        pool: &[RecycledModel],
        faker: &std::sync::OnceLock<Arc<Faker>>,
        context: Option<RelationContext<'_>>,
        state: impl FnOnce(&Attributes) -> Attributes + Send,
    ) -> DatabaseResult<M> {
        let model = self
            .make_one_prepared(
                connection,
                pool,
                faker,
                context,
                FactoryBuild::Create,
                state,
            )
            .await?;
        self.finish_create(
            connection,
            pool,
            model,
            context.map(|context| context.parent),
        )
        .await
    }

    pub(super) async fn create_evaluated(
        &self,
        connection: &Connection,
        model: M,
        definition: EvaluatedFactoryRow<M>,
        attributes: CreateAttributes,
    ) -> DatabaseResult<M> {
        self.creating(
            connection,
            false,
            Box::pin(self.create_evaluated_unscoped(
                connection,
                &self.recycled,
                FactoryAttributes { model, definition },
                attributes,
            )),
        )
        .await
    }

    async fn create_evaluated_unscoped(
        &self,
        connection: &Connection,
        pool: &[RecycledModel],
        pending: FactoryAttributes<M>,
        attributes: CreateAttributes,
    ) -> DatabaseResult<M> {
        let model = self
            .make_declared(connection, pool, pending, attributes)
            .await?;
        self.finish_create(connection, pool, model, None).await
    }

    async fn finish_create(
        &self,
        connection: &Connection,
        pool: &[RecycledModel],
        mut model: M,
        parent: Option<&FactoryParentModel>,
    ) -> DatabaseResult<M> {
        self.store(connection, &mut model, pool).await?;
        self.run_after_creating(std::slice::from_mut(&mut model), parent)
            .await?;
        Ok(model)
    }

    async fn store(
        &self,
        connection: &Connection,
        model: &mut M,
        pool: &[RecycledModel],
    ) -> DatabaseResult<()> {
        let columns = M::__declared_columns();
        if !columns.is_empty() {
            let mut transaction = crate::database::transaction::joined(Some(connection))?;
            persistence::save_declared(
                model,
                columns,
                M::__required_create_columns(),
                transaction.as_mut(),
                true,
            )
            .await?;
        } else if !model.save().await? {
            return Err(DatabaseError::InvalidQuery(
                "factory model creation cancelled",
            ));
        }
        self.create_children(connection, model, pool).await
    }

    fn run_callbacks(
        &self,
        models: &mut [M],
        callbacks: &[Box<Callback<M>>],
    ) -> DatabaseResult<()> {
        for model in models {
            for callback in callbacks {
                callback(model)?;
            }
        }
        Ok(())
    }

    async fn run_after_creating(
        &self,
        models: &mut [M],
        parent: Option<&FactoryParentModel>,
    ) -> DatabaseResult<()> {
        for model in models {
            for callback in &self.after_creating {
                match callback {
                    CreateCallback::Async(callback) => callback(model).await?,
                    CreateCallback::Mut(callback) => callback(model, parent)?,
                }
            }
        }
        Ok(())
    }

    async fn create_children(
        &self,
        connection: &Connection,
        model: &mut M,
        pool: &[RecycledModel],
    ) -> DatabaseResult<()> {
        model.state_mut().relations.remove_empty_collections();
        for child in &self.children {
            child(connection, model, pool).await?;
        }
        Ok(())
    }
}

fn inferred_relation_name<R: Model>(count: isize) -> String {
    let name = type_name::<R>().split('<').next().expect("model type name");
    let basename = name.rsplit("::").next().expect("model type basename");
    if count == 1 {
        Str::camel(basename)
    } else {
        Str::camel(&pluralizer::pluralize(basename, count, false))
    }
}

fn named_descriptor<M: Model, D: Relation<Parent = M>>(model: &M, name: &str) -> DatabaseResult<D> {
    match super::dynamic_relations::RelationResolvers::resolve(model, name)? {
        Some(descriptor) => Ok(descriptor),
        None => M::named_relations().factory_descriptor(name),
    }
}

/// A factory that produces the requested number of models.
pub struct FactoryBatch<M: Model> {
    factory: Factory<M>,
    count: AtomicUsize,
}

impl<M: Model> FactoryBatch<M> {
    conditional_states!();

    fn map_factory(self, transform: impl FnOnce(Factory<M>) -> Factory<M>) -> Self {
        Self {
            factory: transform(self.factory),
            count: self.count,
        }
    }

    /// Replaces the pending batch size.
    #[must_use]
    pub fn count(self, count: usize) -> Self {
        self.factory.count(count)
    }

    #[must_use]
    pub fn sequence(self, sequence: impl Fn(usize) -> Attributes + Send + Sync + 'static) -> Self {
        self.map_factory(|factory| factory.sequence(sequence))
    }

    /// Appends a context-aware sequence without changing the pending count.
    #[must_use]
    pub fn sequence_with_state(
        self,
        sequence: impl Fn(usize, &Attributes) -> Attributes + Send + Sync + 'static,
    ) -> Self {
        self.map_factory(|factory| factory.sequence_with_state(sequence))
    }

    /// Appends a typed parent-aware sequence without changing the pending count.
    #[must_use]
    pub fn sequence_with_parent<P: Model>(
        self,
        sequence: impl Fn(usize, &Attributes, Option<&P>) -> Attributes + Send + Sync + 'static,
    ) -> Self {
        self.map_factory(|factory| factory.sequence_with_parent(sequence))
    }

    /// Appends a mixed sequence without changing the pending count.
    #[must_use]
    pub fn sequence_entries(self, entries: Vec<FactorySequence>) -> Self {
        self.map_factory(|factory| factory.sequence_entries(entries))
    }

    /// Replaces the pending batch size with the number of mixed entries.
    #[must_use]
    pub fn for_each_sequence_entries(self, entries: Vec<FactorySequence>) -> Self {
        self.factory.for_each_sequence_entries(entries)
    }

    /// Sets the pending batch size to the sequence length.
    #[must_use]
    pub fn for_each_sequence(self, states: Vec<Attributes>) -> Self {
        self.factory.for_each_sequence(states)
    }

    pub fn cross_join_sequence(self, sequences: Vec<Vec<Attributes>>) -> DatabaseResult<Self> {
        Ok(Self {
            factory: self.factory.cross_join_sequence(sequences)?,
            count: self.count,
        })
    }

    #[must_use]
    pub fn after_making(
        self,
        callback: impl Fn(&mut M) -> DatabaseResult<()> + Send + Sync + 'static,
    ) -> Self {
        self.map_factory(|factory| factory.after_making(callback))
    }

    /// 在批次事务内逐条等待异步回调。
    #[must_use]
    pub fn after_creating<F, Fut>(self, callback: F) -> Self
    where
        M: Clone,
        F: Fn(M) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = DatabaseResult<()>> + Send + 'static,
    {
        self.map_factory(|factory| factory.after_creating(callback))
    }

    /// 同步修改批次返回的各模型。
    #[must_use]
    pub fn after_creating_mut(
        self,
        callback: impl Fn(&mut M) -> DatabaseResult<()> + Send + Sync + 'static,
    ) -> Self {
        self.map_factory(|factory| factory.after_creating_mut(callback))
    }

    #[must_use]
    pub fn has<R: Model, I, K>(
        self,
        relation: impl FactoryChildInput<M, R, I, K>,
        children: I,
    ) -> Self {
        self.map_factory(|factory| factory.has(relation, children))
    }

    #[must_use]
    pub fn has_named<R: Model, D: Relation<Parent = M> + FactoryChild<M, R>>(
        self,
        name: impl Into<String>,
        children: impl Into<FactoryChildren<R>>,
    ) -> Self {
        self.map_factory(|factory| factory.has_named::<R, D>(name, children))
    }

    #[must_use]
    pub fn r#for<R: Model>(
        self,
        relation: impl FactoryParent<M, R>,
        owner: impl Into<FactoryOwner<R>>,
    ) -> Self {
        self.map_factory(|factory| factory.r#for(relation, owner))
    }

    #[must_use]
    pub fn for_named<R: Model, D: Relation<Parent = M> + FactoryParent<M, R>>(
        self,
        name: impl Into<String>,
        owner: Factory<R>,
    ) -> Self {
        self.map_factory(|factory| factory.for_named::<R, D>(name, owner))
    }

    #[must_use]
    pub fn for_existing<R: Model>(self, relation: impl FactoryParent<M, R>, owner: R) -> Self {
        self.map_factory(|factory| factory.for_existing(relation, owner))
    }

    /// Associates an existing model using a registered relationship name and descriptor type.
    #[must_use]
    pub fn for_existing_named<R: Model, D: Relation<Parent = M> + FactoryParent<M, R>>(
        self,
        name: impl Into<String>,
        owner: R,
    ) -> Self {
        self.map_factory(|factory| factory.for_existing_named::<R, D>(name, owner))
    }

    #[must_use]
    pub fn has_attached<R: Model>(
        self,
        relation: impl Into<BelongsToMany<M, R>>,
        models: impl Into<FactoryAttachment<R>>,
        pivot: impl Into<FactoryPivot<M>>,
    ) -> Self {
        self.map_factory(|factory| factory.has_attached(relation, models, pivot))
    }

    #[must_use]
    pub fn has_attached_named<R: Model, D: Relation<Parent = M> + Into<BelongsToMany<M, R>>>(
        self,
        name: impl Into<String>,
        models: impl Into<FactoryAttachment<R>>,
        pivot: impl Into<FactoryPivot<M>>,
    ) -> Self {
        self.map_factory(|factory| factory.has_attached_named::<R, D>(name, models, pivot))
    }

    /// Infers a child relationship from the related model type.
    #[must_use]
    pub fn has_inferred<R: Model, D: Relation<Parent = M> + FactoryChild<M, R>>(
        self,
        children: impl Into<FactoryChildren<R>>,
    ) -> Self {
        self.map_factory(|factory| factory.has_inferred::<R, D>(children))
    }

    /// Infers the owner relationship from the owner model type.
    #[must_use]
    pub fn for_inferred<R: Model, D: Relation<Parent = M> + FactoryParent<M, R>>(
        self,
        owner: Factory<R>,
    ) -> Self {
        self.map_factory(|factory| factory.for_inferred::<R, D>(owner))
    }

    /// Infers the relationship to an existing owner from its model type.
    #[must_use]
    pub fn for_existing_inferred<R: Model, D: Relation<Parent = M> + FactoryParent<M, R>>(
        self,
        owner: R,
    ) -> Self {
        self.map_factory(|factory| factory.for_existing_inferred::<R, D>(owner))
    }

    /// Infers the plural attachment relationship from the related model type.
    #[must_use]
    pub fn has_attached_inferred<R: Model, D: Relation<Parent = M> + Into<BelongsToMany<M, R>>>(
        self,
        models: impl Into<FactoryAttachment<R>>,
        pivot: impl Into<FactoryPivot<M>>,
    ) -> Self {
        self.map_factory(|factory| factory.has_attached_inferred::<R, D>(models, pivot))
    }

    #[must_use]
    pub fn attribute(
        self,
        name: impl Into<String>,
        resolve: impl Fn(&Attributes) -> DatabaseResult<Value> + Send + Sync + 'static,
    ) -> Self {
        self.map_factory(|factory| factory.attribute(name, resolve))
    }

    #[must_use]
    pub fn model_attribute<R: Model>(self, name: impl Into<String>, model: &R) -> Self {
        self.map_factory(|factory| factory.model_attribute(name, model))
    }

    #[must_use]
    pub fn parent_attribute<R: Model>(self, name: impl Into<String>, owner: Factory<R>) -> Self {
        self.map_factory(|factory| factory.parent_attribute(name, owner))
    }

    #[must_use]
    pub fn parent_attribute_with<R: Model>(
        self,
        name: impl Into<String>,
        owner: impl Fn(&Attributes) -> Factory<R> + Send + Sync + 'static,
    ) -> Self {
        self.map_factory(|factory| factory.parent_attribute_with(name, owner))
    }

    #[must_use]
    pub fn without_parents(mut self, parents: Vec<FactoryParentSelector>) -> Self {
        self.factory
            .without_parents(parents)
            .count(*self.count.get_mut())
    }

    #[must_use]
    pub fn connection(mut self, name: Option<&str>) -> Self {
        self.factory.connection(name).count(*self.count.get_mut())
    }

    /// The Rust type name of the model bound to this factory.
    pub fn model_name(&self) -> &'static str {
        self.factory.model_name()
    }

    /// Constructs an unsaved model from caller attributes using normal mass assignment.
    pub fn new_model(&self, attributes: Attributes) -> DatabaseResult<M> {
        self.factory.new_model(attributes)
    }

    pub fn get_connection_name(&self) -> Option<&str> {
        self.factory.get_connection_name()
    }

    pub fn trashed(mut self, deleted_at: Option<Value>) -> DatabaseResult<Self> {
        Ok(self
            .factory
            .trashed(deleted_at)?
            .count(*self.count.get_mut()))
    }

    #[must_use]
    pub fn state(
        mut self,
        state: impl Fn(&Attributes) -> Attributes + Send + Sync + 'static,
    ) -> Self {
        self.factory.state(state).count(*self.count.get_mut())
    }

    #[must_use]
    pub fn state_with_parent<P: Model>(
        mut self,
        state: impl Fn(&Attributes, Option<&P>) -> Attributes + Send + Sync + 'static,
    ) -> Self {
        self.factory
            .state_with_parent(state)
            .count(*self.count.get_mut())
    }

    #[must_use]
    pub fn after_creating_with_parent<P: Model>(
        mut self,
        callback: impl Fn(&mut M, Option<&P>) -> DatabaseResult<()> + Send + Sync + 'static,
    ) -> Self {
        self.factory
            .after_creating_with_parent(callback)
            .count(*self.count.get_mut())
    }

    #[must_use]
    pub fn prepend_state(
        mut self,
        state: impl Fn(&Attributes) -> Attributes + Send + Sync + 'static,
    ) -> Self {
        self.factory
            .prepend_state(state)
            .count(*self.count.get_mut())
    }

    #[must_use]
    pub fn set(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.factory.set(name, value).count(*self.count.get_mut())
    }

    #[must_use]
    pub fn without_after_making(mut self) -> Self {
        self.factory
            .without_after_making()
            .count(*self.count.get_mut())
    }

    #[must_use]
    pub fn without_after_creating(mut self) -> Self {
        self.factory
            .without_after_creating()
            .count(*self.count.get_mut())
    }

    pub async fn make_one(&self, attributes: Attributes) -> DatabaseResult<M> {
        self.factory.make_one(attributes).await
    }

    pub async fn make_one_on(
        &self,
        connection: &Connection,
        attributes: Attributes,
    ) -> DatabaseResult<M> {
        self.factory.make_one_on(connection, attributes).await
    }

    pub async fn make_many(&self, records: FactoryRecords) -> DatabaseResult<Collection<M>> {
        self.make_many_on(&self.factory.resolve_connection()?, records)
            .await
    }

    pub async fn make_many_on(
        &self,
        connection: &Connection,
        records: FactoryRecords,
    ) -> DatabaseResult<Collection<M>> {
        self.factory
            .make_many_prepared(connection, records, self.count.swap(1, Ordering::Relaxed))
            .await
    }

    /// Returns a reusable callback that creates the batch when awaited.
    #[track_caller]
    pub fn lazy<'a>(
        &'a self,
        attributes: Attributes,
    ) -> impl Fn() -> DatabaseFuture<'a, DatabaseResult<Collection<M>>> + 'a {
        let caller = Location::caller();
        move || {
            Box::pin(with_query_caller(
                caller,
                self.create_with(attributes.clone()),
            ))
        }
    }

    #[track_caller]
    pub fn create_one(&self, attributes: Attributes) -> impl Future<Output = DatabaseResult<M>> {
        self.factory.create_one(attributes)
    }

    #[track_caller]
    pub fn create_one_on(
        &self,
        connection: &Connection,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<M>> {
        self.factory.create_one_on(connection, attributes)
    }

    #[track_caller]
    pub fn create_one_quietly(
        &self,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<M>> {
        self.factory.create_one_quietly(attributes)
    }

    #[track_caller]
    pub fn create_one_quietly_on(
        &self,
        connection: &Connection,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<M>> {
        self.factory.create_one_quietly_on(connection, attributes)
    }

    #[track_caller]
    pub fn create_many(
        &self,
        records: FactoryRecords,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        with_query_caller(Location::caller(), async move {
            self.create_many_on(&self.factory.resolve_connection()?, records)
                .await
        })
    }

    #[track_caller]
    pub fn create_many_on(
        &self,
        connection: &Connection,
        records: FactoryRecords,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        with_query_caller(Location::caller(), async move {
            self.factory
                .create_many_prepared(connection, records, self.count.swap(1, Ordering::Relaxed))
                .await
        })
    }

    #[track_caller]
    pub fn create_many_quietly(
        &self,
        records: FactoryRecords,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        M::without_events(self.create_many(records))
    }

    #[track_caller]
    pub fn create_many_quietly_on(
        &self,
        connection: &Connection,
        records: FactoryRecords,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        M::without_events(self.create_many_on(connection, records))
    }

    pub async fn raw(&self) -> DatabaseResult<Vec<Attributes>> {
        self.raw_on(&self.factory.resolve_connection()?).await
    }

    pub async fn raw_on(&self, connection: &Connection) -> DatabaseResult<Vec<Attributes>> {
        self.raw_with_state_on(connection, |_| Attributes::new())
            .await
    }

    /// Expands each row with a one-time override after the configured states.
    pub async fn raw_with(&self, attributes: Attributes) -> DatabaseResult<Vec<Attributes>> {
        self.raw_with_on(&self.factory.resolve_connection()?, attributes)
            .await
    }

    pub async fn raw_with_on(
        &self,
        connection: &Connection,
        attributes: Attributes,
    ) -> DatabaseResult<Vec<Attributes>> {
        self.raw_with_state_on(connection, |_| attributes.clone())
            .await
    }

    /// Computes the last state separately for each row before expansion.
    pub async fn raw_with_state(
        &self,
        state: impl FnMut(&Attributes) -> Attributes + Send,
    ) -> DatabaseResult<Vec<Attributes>> {
        self.raw_with_state_on(&self.factory.resolve_connection()?, state)
            .await
    }

    pub async fn raw_with_state_on(
        &self,
        connection: &Connection,
        state: impl FnMut(&Attributes) -> Attributes + Send,
    ) -> DatabaseResult<Vec<Attributes>> {
        self.raw_with_state_on_prepared(connection, None, state)
            .await
    }

    /// Expands each row with a parent available to the configured and final states.
    pub async fn raw_with_parent<P: Model>(
        &self,
        parent: &P,
        state: impl FnMut(&Attributes, &P) -> Attributes + Send,
    ) -> DatabaseResult<Vec<Attributes>> {
        self.raw_with_parent_on(&self.factory.resolve_connection()?, parent, state)
            .await
    }

    pub async fn raw_with_parent_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        mut state: impl FnMut(&Attributes, &P) -> Attributes + Send,
    ) -> DatabaseResult<Vec<Attributes>> {
        let context = RelationContext::parent_only(parent);
        self.raw_with_state_on_prepared(connection, Some(context), |attributes| {
            state(attributes, parent)
        })
        .await
    }

    async fn raw_with_state_on_prepared(
        &self,
        connection: &Connection,
        context: Option<RelationContext<'_>>,
        mut state: impl FnMut(&Attributes) -> Attributes + Send,
    ) -> DatabaseResult<Vec<Attributes>> {
        let faker = std::sync::OnceLock::new();
        let count = self.count.load(Ordering::Relaxed);
        let mut records = Vec::with_capacity(count);
        for _ in 0..count {
            records.push(
                self.factory
                    .raw_attributes(connection, &faker, context, &mut state)
                    .await?,
            );
        }
        Ok(records)
    }

    /// Selects a recycled model of the requested type without accessing the database.
    pub fn get_random_recycled_model<R: Model>(&self) -> Option<&R> {
        self.factory.get_random_recycled_model()
    }

    #[must_use]
    pub fn recycle<R: Model>(self, models: impl IntoModels<R>) -> Self {
        self.recycle_many(models.__models())
    }

    #[must_use]
    pub fn recycle_many<R: Model>(self, models: impl IntoIterator<Item = R>) -> Self {
        Self {
            factory: self.factory.recycle_many(models),
            count: self.count,
        }
    }

    pub async fn make(&self) -> DatabaseResult<Collection<M>> {
        self.make_on(&self.factory.resolve_connection()?).await
    }

    pub async fn make_on(&self, connection: &Connection) -> DatabaseResult<Collection<M>> {
        self.make_with_pool(connection, &self.factory.recycled, None)
            .await
    }

    /// Applies the same final attributes to every model in this operation.
    pub async fn make_with(&self, attributes: Attributes) -> DatabaseResult<Collection<M>> {
        self.make_with_on(&self.factory.resolve_connection()?, attributes)
            .await
    }

    pub async fn make_with_on(
        &self,
        connection: &Connection,
        attributes: Attributes,
    ) -> DatabaseResult<Collection<M>> {
        self.make_with_state_on(connection, |_| attributes.clone())
            .await
    }

    /// Computes the final state separately for every model in the batch.
    pub async fn make_with_state(
        &self,
        state: impl FnMut(&Attributes) -> Attributes + Send,
    ) -> DatabaseResult<Collection<M>> {
        self.make_with_state_on(&self.factory.resolve_connection()?, state)
            .await
    }

    pub async fn make_with_state_on(
        &self,
        connection: &Connection,
        state: impl FnMut(&Attributes) -> Attributes + Send,
    ) -> DatabaseResult<Collection<M>> {
        self.build_batch(
            connection,
            &self.factory.recycled,
            None,
            FactoryBuild::Make,
            state,
        )
        .await
    }

    /// Constructs unsaved models with a parent available to factory states.
    pub async fn make_with_parent<P: Model>(
        &self,
        parent: &P,
        attributes: Attributes,
    ) -> DatabaseResult<Collection<M>> {
        self.make_with_parent_on(&self.factory.resolve_connection()?, parent, attributes)
            .await
    }

    pub async fn make_with_parent_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        attributes: Attributes,
    ) -> DatabaseResult<Collection<M>> {
        self.make_with_parent_state_on(connection, parent, |_, _| attributes.clone())
            .await
    }

    /// Builds unsaved models with a final state that can read the parent.
    pub async fn make_with_parent_state<P: Model>(
        &self,
        parent: &P,
        state: impl FnMut(&Attributes, &P) -> Attributes + Send,
    ) -> DatabaseResult<Collection<M>> {
        self.make_with_parent_state_on(&self.factory.resolve_connection()?, parent, state)
            .await
    }

    pub async fn make_with_parent_state_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        mut state: impl FnMut(&Attributes, &P) -> Attributes + Send,
    ) -> DatabaseResult<Collection<M>> {
        self.build_batch(
            connection,
            &self.factory.recycled,
            Some(RelationContext::parent_only(parent)),
            FactoryBuild::Make,
            |attributes| state(attributes, parent),
        )
        .await
    }

    async fn make_with_pool(
        &self,
        connection: &Connection,
        pool: &[RecycledModel],
        relation: Option<RelationContext<'_>>,
    ) -> DatabaseResult<Collection<M>> {
        self.build_batch(connection, pool, relation, FactoryBuild::Make, |_| {
            Attributes::new()
        })
        .await
    }

    async fn build_batch(
        &self,
        connection: &Connection,
        pool: &[RecycledModel],
        relation: Option<RelationContext<'_>>,
        build: FactoryBuild,
        mut state: impl FnMut(&Attributes) -> Attributes + Send,
    ) -> DatabaseResult<Collection<M>> {
        without_relationship_autoloading(async {
            let count = self.count.load(Ordering::Relaxed);
            let mut models = Vec::with_capacity(count);
            let faker = std::sync::OnceLock::new();
            for _ in 0..count {
                let pending = self
                    .factory
                    .prepare_attributes(connection, relation, &faker)?;
                let changes = state(&pending.definition.values);
                models.push(
                    self.factory
                        .build_model(
                            connection,
                            pool,
                            pending,
                            CreateAttributes::new(changes),
                            build,
                        )
                        .await?,
                );
            }
            if matches!(build, FactoryBuild::Insert) {
                return Ok(Collection::new(models));
            }
            let mut models = M::new_collection(models);
            self.factory
                .run_callbacks(models.models_mut(), &self.factory.after_making)?;
            Ok(models)
        })
        .await
    }

    /// Creates models with a parent available to states and afterCreating callbacks.
    #[track_caller]
    pub fn create_with_parent<P: Model>(
        &self,
        parent: &P,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        self.create_with_parent_state(parent, move |_, _| attributes.clone())
    }

    #[track_caller]
    pub fn create_with_parent_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        self.create_with_parent_state_on(connection, parent, move |_, _| attributes.clone())
    }

    /// Persists models with a final state that can read the parent.
    #[track_caller]
    pub fn create_with_parent_state<P: Model>(
        &self,
        parent: &P,
        state: impl FnMut(&Attributes, &P) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        with_query_caller(Location::caller(), async move {
            self.create_with_parent_state_on(&self.factory.resolve_connection()?, parent, state)
                .await
        })
    }

    #[track_caller]
    pub fn create_with_parent_state_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        mut state: impl FnMut(&Attributes, &P) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        with_query_caller(Location::caller(), async move {
            self.create_with_state_on_prepared(
                connection,
                &[],
                Some(RelationContext::parent_only(parent)),
                |attributes| state(attributes, parent),
            )
            .await
        })
    }

    /// Creates models with parent context while suppressing Eloquent events.
    #[track_caller]
    pub fn create_quietly_with_parent<P: Model>(
        &self,
        parent: &P,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        M::without_events(self.create_with_parent(parent, attributes))
    }

    #[track_caller]
    pub fn create_quietly_with_parent_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        M::without_events(self.create_with_parent_on(connection, parent, attributes))
    }

    /// Applies a final parent-aware state while suppressing model events.
    #[track_caller]
    pub fn create_quietly_with_parent_state<P: Model>(
        &self,
        parent: &P,
        state: impl FnMut(&Attributes, &P) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        with_query_caller(Location::caller(), async move {
            self.create_quietly_with_parent_state_on(
                &self.factory.resolve_connection()?,
                parent,
                state,
            )
            .await
        })
    }

    #[track_caller]
    pub fn create_quietly_with_parent_state_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        state: impl FnMut(&Attributes, &P) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        M::without_events(self.create_with_parent_state_on(connection, parent, state))
    }

    /// Returns a reusable callback borrowing the parent until invocation.
    #[track_caller]
    pub fn lazy_with_parent<'a, P: Model>(
        &'a self,
        parent: &'a P,
        attributes: Attributes,
    ) -> impl Fn() -> DatabaseFuture<'a, DatabaseResult<Collection<M>>> + 'a {
        let caller = Location::caller();
        move || {
            Box::pin(with_query_caller(
                caller,
                self.create_with_parent(parent, attributes.clone()),
            ))
        }
    }

    /// 立即求值各行的工厂定义和状态，返回可静默执行的批量创建构建器。
    ///
    /// 等待构建器后按顺序得到已写入的模型。
    ///
    /// # Panics
    ///
    /// 在应用作用域外构建非空批次会触发 panic。
    #[track_caller]
    pub fn create(self) -> CreateMany<M> {
        CreateMany::from_factory(self.factory, self.count.into_inner())
    }

    /// Applies the same final attributes to every model in this operation.
    #[track_caller]
    pub fn create_with(
        &self,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        self.create_with_state(move |_| attributes.clone())
    }

    #[track_caller]
    pub fn create_with_on(
        &self,
        connection: &Connection,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        self.create_with_state_on(connection, move |_| attributes.clone())
    }

    /// Computes the final state separately for every model in the batch.
    #[track_caller]
    pub fn create_with_state(
        &self,
        state: impl FnMut(&Attributes) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        with_query_caller(Location::caller(), async move {
            self.create_with_state_on(&self.factory.resolve_connection()?, state)
                .await
        })
    }

    #[track_caller]
    pub fn create_with_state_on(
        &self,
        connection: &Connection,
        state: impl FnMut(&Attributes) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        with_query_caller(Location::caller(), async move {
            self.create_with_state_on_prepared(connection, &[], None, state)
                .await
        })
    }

    /// 立即求值各行的工厂定义和状态，等待后直接插入并返回写入数量。
    ///
    /// 模型钩子和事件不运行。
    ///
    /// # Panics
    ///
    /// 在应用作用域外构建非空批次会触发 panic。
    #[track_caller]
    pub fn insert(self) -> impl Future<Output = DatabaseResult<u64>> + Send + 'static {
        let definitions = self.factory.evaluate_rows(self.count.into_inner());
        with_query_caller(Location::caller(), async move {
            let definitions = definitions?;
            if definitions.is_empty() {
                return Ok(0);
            }
            let factory = self.factory;
            factory.validate_insert()?;
            let connection = factory.resolve_connection()?;
            without_relationship_autoloading(async {
                let mut models = Vec::with_capacity(definitions.len());
                for definition in definitions {
                    models.push(
                        factory
                            .build_model(
                                &connection,
                                &factory.recycled,
                                FactoryAttributes {
                                    model: Factory::<M>::draft_model(&connection),
                                    definition,
                                },
                                CreateAttributes::default(),
                                FactoryBuild::Insert,
                            )
                            .await?,
                    );
                }
                Factory::<M>::insert_models(&connection, models).await
            })
            .await
        })
    }

    #[track_caller]
    pub fn insert_on(
        &self,
        connection: &Connection,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(
            Location::caller(),
            self.insert_prepared(connection, None, attributes),
        )
    }

    /// Inserts a batch constructed with a parent available to factory states.
    #[track_caller]
    pub fn insert_with_parent<P: Model>(
        &self,
        parent: &P,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(Location::caller(), async move {
            self.insert_prepared(
                &self.factory.resolve_connection()?,
                Some(RelationContext::parent_only(parent)),
                attributes,
            )
            .await
        })
    }

    #[track_caller]
    pub fn insert_with_parent_on<P: Model>(
        &self,
        connection: &Connection,
        parent: &P,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(
            Location::caller(),
            self.insert_prepared(
                connection,
                Some(RelationContext::parent_only(parent)),
                attributes,
            ),
        )
    }

    async fn insert_prepared(
        &self,
        connection: &Connection,
        relation: Option<RelationContext<'_>>,
        attributes: Attributes,
    ) -> DatabaseResult<u64> {
        if self.count.load(Ordering::Relaxed) == 0 {
            return Ok(0);
        }
        self.factory.validate_insert()?;
        let models = self
            .build_batch(
                connection,
                &self.factory.recycled,
                relation,
                FactoryBuild::Insert,
                |_| attributes.clone(),
            )
            .await?;
        Factory::<M>::insert_models(connection, models.into_iter().collect()).await
    }

    #[track_caller]
    pub fn create_on(
        &self,
        connection: &Connection,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        with_query_caller(Location::caller(), async move {
            Box::pin(self.create_with_pool(connection, &[], None)).await
        })
    }

    #[track_caller]
    pub fn create_quietly(&self) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        with_query_caller(Location::caller(), async move {
            self.create_quietly_on(&self.factory.resolve_connection()?)
                .await
        })
    }

    #[track_caller]
    pub fn create_quietly_on(
        &self,
        connection: &Connection,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        M::without_events(self.create_on(connection))
    }

    /// Applies the same final attributes to every model in this operation.
    #[track_caller]
    pub fn create_quietly_with(
        &self,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        self.create_quietly_with_state(move |_| attributes.clone())
    }

    #[track_caller]
    pub fn create_quietly_with_on(
        &self,
        connection: &Connection,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        self.create_quietly_with_state_on(connection, move |_| attributes.clone())
    }

    /// Computes the final state separately for every model in the batch.
    #[track_caller]
    pub fn create_quietly_with_state(
        &self,
        state: impl FnMut(&Attributes) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        with_query_caller(Location::caller(), async move {
            self.create_quietly_with_state_on(&self.factory.resolve_connection()?, state)
                .await
        })
    }

    #[track_caller]
    pub fn create_quietly_with_state_on(
        &self,
        connection: &Connection,
        state: impl FnMut(&Attributes) -> Attributes + Send,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        M::without_events(self.create_with_state_on(connection, state))
    }

    async fn create_with_pool(
        &self,
        connection: &Connection,
        inherited: &[RecycledModel],
        relation: Option<RelationContext<'_>>,
    ) -> DatabaseResult<Collection<M>> {
        self.create_with_state_on_prepared(connection, inherited, relation, |_| Attributes::new())
            .await
    }

    fn create_with_state_on_prepared<'a>(
        &'a self,
        connection: &'a Connection,
        inherited: &'a [RecycledModel],
        relation: Option<RelationContext<'a>>,
        state: impl FnMut(&Attributes) -> Attributes + Send + 'a,
    ) -> DatabaseFuture<'a, DatabaseResult<Collection<M>>> {
        self.factory.creating(
            connection,
            true,
            Box::pin(async move {
                let pool = self.factory.recycle_pool(inherited);
                let mut models = self
                    .build_batch(connection, &pool, relation, FactoryBuild::Create, state)
                    .await?;
                self.store_models(
                    connection,
                    &pool,
                    &mut models,
                    relation.map(|context| context.parent),
                )
                .await?;
                Ok(models)
            }),
        )
    }

    async fn store_models(
        &self,
        connection: &Connection,
        pool: &[RecycledModel],
        models: &mut Collection<M>,
        parent: Option<&FactoryParentModel>,
    ) -> DatabaseResult<()> {
        let callbacks_per_row = self.factory.has_async_callbacks();
        for model in models.models_mut() {
            self.factory.store(connection, model, pool).await?;
            if callbacks_per_row {
                self.factory
                    .run_after_creating(std::slice::from_mut(model), parent)
                    .await?;
            }
        }
        if !callbacks_per_row {
            self.factory
                .run_after_creating(models.models_mut(), parent)
                .await?;
        }
        Ok(())
    }
}
