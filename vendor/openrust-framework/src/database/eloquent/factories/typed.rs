use std::{
    fmt,
    panic::Location,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use crate::database::{
    Connection, DatabaseError, DatabaseFuture, DatabaseResult, Transaction,
    events::with_query_caller,
};

use super::super::model_write::{
    CreateModel, CreateTarget, DeferredFactoryParent, IntoCreate, IntoMorphParent, IntoParent,
    MorphParent, ParentInput,
};
use super::super::{Morph, MorphModel, MorphType, Variant};
use super::{
    CreateBuilder, CreateCallback, CreateMany, Factory, FactoryBuildScope, FactoryChildInput,
    FactoryParentRelation, Faker, IntoFactoryParent, IntoModels, Model, RecycledModel,
    current_recycled_models, recycled_owner,
};

type Definition<M> = fn(&mut Faker) -> CreateBuilder<M>;
type Step<M> = dyn Fn(CreateBuilder<M>, &mut Faker, usize, &FactoryBuildScope) -> CreateBuilder<M>
    + Send
    + Sync;

/// `#[factory]` 使用的类型化工厂。
#[must_use = "工厂在构建创建操作时求值"]
pub struct TypedFactory<M: Model> {
    definition: Definition<M>,
    steps: Vec<Arc<Step<M>>>,
    recycled: Vec<RecycledModel>,
}

impl<M: Model> Clone for TypedFactory<M> {
    fn clone(&self) -> Self {
        Self {
            definition: self.definition,
            steps: self.steps.clone(),
            recycled: self.recycled.clone(),
        }
    }
}

impl<M: Model> fmt::Debug for TypedFactory<M> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TypedFactory")
            .field("model", &std::any::type_name::<M>())
            .finish_non_exhaustive()
    }
}

impl<M: CreateModel> TypedFactory<M> {
    #[doc(hidden)]
    pub fn __new(definition: Definition<M>) -> Self {
        Self {
            definition,
            steps: Vec::new(),
            recycled: Vec::new(),
        }
    }

    /// 使用模型原生字段设置器修改创建草稿。
    pub fn state(
        self,
        state: impl Fn(M::Builder, &mut Faker) -> M::Builder + Send + Sync + 'static,
    ) -> Self {
        self.step(move |row, fake, _, _| state(row.into(), fake).__into_create(Location::caller()))
    }

    /// 在同一事务内通过关系创建子模型。
    #[track_caller]
    pub fn has<N: Model, I, K>(
        self,
        relation: impl FactoryChildInput<M, N, I, K>,
        children: I,
    ) -> Self {
        let step = relation.__typed_step(children);
        self.step(move |row, _, _, scope| step(row, scope))
    }

    /// 让同一次创建操作的各条记录共享所属工厂产生的模型。
    pub fn for_<N: Model, D: FactoryParentRelation<M, N>>(
        self,
        relation: impl Fn(&M) -> D + Send + Sync + 'static,
        parent: impl IntoFactoryParent<N>,
    ) -> Self {
        static NEXT_PARENT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT_PARENT.fetch_add(1, Ordering::Relaxed);
        let parent = Arc::new(parent.__shared_factory_parent());
        self.step(move |row, _, _, scope| {
            let prototype = M::from_state(Default::default());
            relation(&prototype).__assign_factory_parent(row, &parent, scope, id)
        })
    }

    /// 为嵌套所属工厂提供可复用的已有模型。
    pub fn recycle<N: Model>(mut self, models: impl IntoModels<N>) -> Self {
        self.recycled
            .extend(models.__models().into_iter().filter_map(|model| {
                if !model.state().exists() {
                    return None;
                }
                Some(RecycledModel {
                    connection: model.state().connection.clone()?,
                    model: Arc::new(model),
                })
            }));
        self
    }

    /// 在提交前等待异步创建后回调。
    pub fn after_creating<F, Fut>(self, callback: F) -> Self
    where
        M: Clone,
        F: Fn(M) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = DatabaseResult<()>> + Send + 'static,
    {
        let callback = Arc::new(callback);
        self.step(move |row, _, _, _| {
            let callback = Arc::clone(&callback);
            row.with_factory_lifecycle(|factory| {
                factory
                    .after_creating
                    .push(CreateCallback::Async(Box::new(move |model| {
                        Box::pin(callback(model.clone()))
                    })));
            })
        })
    }

    /// 按给定数量构建本工厂的批次。
    pub fn count(self, count: usize) -> TypedFactoryBatch<M> {
        TypedFactoryBatch {
            factory: self,
            count,
        }
    }

    /// 立即求值定义和状态，返回可继续覆写字段的构建器。
    #[track_caller]
    pub fn create(self) -> M::Builder {
        self.build(0, None, &FactoryBuildScope::current()).into()
    }

    fn step(
        mut self,
        step: impl Fn(CreateBuilder<M>, &mut Faker, usize, &FactoryBuildScope) -> CreateBuilder<M>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.steps.push(Arc::new(step));
        self
    }

    #[track_caller]
    fn build(
        &self,
        index: usize,
        connection: Option<&Connection>,
        scope: &FactoryBuildScope,
    ) -> CreateBuilder<M> {
        assert!(
            crate::support::facades::current_container().is_some(),
            "模型工厂必须在应用作用域内求值"
        );
        let mut fake = match Faker::for_factory(connection) {
            Ok(fake) => fake.as_ref().clone(),
            Err(error) => return M::__create_builder().__with_assignments(Err(error)),
        };
        let _building = scope.enter();
        let mut row = (self.definition)(&mut fake);
        for step in &self.steps {
            if row.is_failed() {
                break;
            }
            row = step(row, &mut fake, index, scope);
        }
        row.with_factory_scope(scope)
            .with_factory_lifecycle(|factory| {
                factory.recycled.extend(self.recycled.iter().cloned());
            })
    }

    pub(super) fn single_child(&self, scope: &FactoryBuildScope) -> CreateBuilder<M> {
        self.build(0, None, scope)
    }

    fn create_as_owner(
        self,
        transaction: &mut Transaction,
        scope: FactoryBuildScope,
    ) -> DatabaseFuture<'_, DatabaseResult<M>> {
        Box::pin(async move {
            let connection = transaction.get_connection();
            let inherited = current_recycled_models();
            if let Some(owner) = self.reuse_owner(connection, &inherited) {
                return Ok(owner);
            }
            self.build(0, Some(connection), &scope)
                .run_nested(transaction)
                .await
        })
    }

    fn reuse_owner(&self, connection: &Connection, inherited: &[RecycledModel]) -> Option<M> {
        let pool: Vec<_> = inherited
            .iter()
            .chain(self.recycled.iter())
            .cloned()
            .collect();
        recycled_owner::<M>(&pool, Some(connection)).map(|owner| {
            let model = owner.model.downcast_ref::<M>().expect("工厂所属模型类型");
            M::from_state(model.state().clone())
        })
    }

    fn deferred_owner<T: Send + 'static>(self, map: fn(M) -> T) -> DeferredFactoryParent<T> {
        self.deferred_owner_in(map, FactoryBuildScope::current())
    }

    pub(super) fn deferred_owner_in<T: Send + 'static>(
        self,
        map: fn(M) -> T,
        scope: FactoryBuildScope,
    ) -> DeferredFactoryParent<T> {
        let factory = self.clone();
        DeferredFactoryParent {
            create: Box::new(move |transaction| {
                Box::pin(async move { factory.create_as_owner(transaction, scope).await.map(map) })
            }),
            reuse: Box::new(move |connection, pool| self.reuse_owner(connection, pool).map(map)),
        }
    }
}

impl<M: CreateModel> CreateTarget for TypedFactory<M> {
    type Related = M;

    #[track_caller]
    fn __create_target(self) -> M::Builder {
        self.create()
    }
}

impl<M: CreateModel> IntoParent<M> for TypedFactory<M> {
    fn __parent(self) -> ParentInput<M> {
        ParentInput::Deferred(self.deferred_owner(std::convert::identity))
    }
}

impl<M: CreateModel + MorphModel, E: Morph + Variant<M>, const OPTIONAL: bool>
    IntoMorphParent<E, OPTIONAL> for TypedFactory<M>
{
    fn __morph_parent(self) -> MorphParent<E> {
        MorphParent::Deferred(MorphType::of::<M>(), self.deferred_owner(E::from))
    }
}

/// 类型化工厂的计数操作。
#[must_use = "工厂在构建创建操作时求值"]
pub struct TypedFactoryBatch<M: Model> {
    factory: TypedFactory<M>,
    count: usize,
}

impl<M: Model> Clone for TypedFactoryBatch<M> {
    fn clone(&self) -> Self {
        Self {
            factory: self.factory.clone(),
            count: self.count,
        }
    }
}

impl<M: Model> fmt::Debug for TypedFactoryBatch<M> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TypedFactoryBatch")
            .field("factory", &self.factory)
            .field("count", &self.count)
            .finish()
    }
}

impl<M: CreateModel> TypedFactoryBatch<M> {
    pub fn state(
        self,
        state: impl Fn(M::Builder, &mut Faker) -> M::Builder + Send + Sync + 'static,
    ) -> Self {
        self.map(|factory| factory.state(state))
    }

    /// 依从零开始的位置应用类型化状态。
    pub fn sequence(
        self,
        state: impl Fn(M::Builder, &mut Faker, usize) -> M::Builder + Send + Sync + 'static,
    ) -> Self {
        self.map(|factory| {
            factory.step(move |row, fake, index, _| {
                state(row.into(), fake, index).__into_create(Location::caller())
            })
        })
    }

    #[track_caller]
    pub fn has<N: Model, I, K>(
        self,
        relation: impl FactoryChildInput<M, N, I, K>,
        children: I,
    ) -> Self {
        self.map(|factory| factory.has(relation, children))
    }

    pub fn recycle<N: Model>(self, models: impl IntoModels<N>) -> Self {
        self.map(|factory| factory.recycle(models))
    }

    pub fn for_<N: Model, D: FactoryParentRelation<M, N>>(
        self,
        relation: impl Fn(&M) -> D + Send + Sync + 'static,
        parent: impl IntoFactoryParent<N>,
    ) -> Self {
        self.map(|factory| factory.for_(relation, parent))
    }

    pub fn after_creating<F, Fut>(self, callback: F) -> Self
    where
        M: Clone,
        F: Fn(M) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = DatabaseResult<()>> + Send + 'static,
    {
        self.map(|factory| factory.after_creating(callback))
    }

    #[track_caller]
    pub fn create(self) -> CreateMany<M> {
        CreateMany::from_rows(self.rows())
    }

    /// 写入类型化草稿，返回受影响行数。
    #[track_caller]
    pub fn insert(self) -> impl Future<Output = DatabaseResult<u64>> + Send + 'static {
        let caller = Location::caller();
        let rows = self.rows();
        with_query_caller(caller, async move {
            let mut connection: Option<Connection> = None;
            let mut models = Vec::with_capacity(rows.len());
            for row in rows {
                let model = row.into_factory_insert().await?;
                let on = model.get_connection()?;
                if let Some(connection) = &connection {
                    if !connection.same_query_source(&on) {
                        return Err(DatabaseError::InvalidQuery("批量工厂的插入连接不一致"));
                    }
                } else {
                    connection = Some(on);
                }
                models.push(model);
            }
            match connection {
                Some(connection) => Factory::<M>::insert_models(&connection, models).await,
                None => Ok(0),
            }
        })
    }

    #[track_caller]
    fn rows(&self) -> Vec<CreateBuilder<M>> {
        self.rows_in(&FactoryBuildScope::current())
    }

    pub(super) fn rows_in(&self, scope: &FactoryBuildScope) -> Vec<CreateBuilder<M>> {
        let mut rows = Vec::with_capacity(self.count);
        for index in 0..self.count {
            rows.push(self.factory.build(index, None, scope));
        }
        rows
    }

    fn map(self, map: impl FnOnce(TypedFactory<M>) -> TypedFactory<M>) -> Self {
        Self {
            factory: map(self.factory),
            count: self.count,
        }
    }
}
