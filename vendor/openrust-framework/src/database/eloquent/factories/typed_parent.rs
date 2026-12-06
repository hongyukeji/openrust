use std::{
    any::Any,
    cell::RefCell,
    collections::HashMap,
    hash::{Hash, Hasher},
    sync::{Arc, Mutex, PoisonError},
};

use tokio::sync::OnceCell;

use crate::{
    database::{Connection, DatabaseError, DatabaseResult, Value},
    hash::Password,
};

use super::super::{
    Morph, MorphModel, MorphQuery, MorphType, Variant,
    model_write::{CreateModel, DeferredFactoryParent, MorphParent, ParentInput},
    relations::BelongsTo,
};
use super::{
    CreateBuilder, Factory, FactoryBuild, Model, RecycledModel, TypedFactory,
    current_recycled_models, recycled_owner,
};

type Owners = HashMap<u64, Box<dyn Any + Send + Sync>>;
type Passwords = HashMap<PasswordKey, Arc<OnceCell<Value>>>;

#[derive(PartialEq, Eq)]
struct PasswordKey {
    application: usize,
    password: Password,
}

impl Hash for PasswordKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.application.hash(state);
        self.password.as_str().hash(state);
    }
}

/// 一次工厂求值中的共享所属模型槽位。
#[doc(hidden)]
#[derive(Clone, Default)]
pub struct FactoryBuildScope {
    owners: Arc<Mutex<Owners>>,
    passwords: Arc<Mutex<Passwords>>,
}

thread_local! {
    static BUILDING: RefCell<Vec<FactoryBuildScope>> = const { RefCell::new(Vec::new()) };
}

pub(super) struct Building;

impl Drop for Building {
    fn drop(&mut self) {
        BUILDING.with_borrow_mut(Vec::pop);
    }
}

impl FactoryBuildScope {
    pub(in crate::database::eloquent) fn current() -> Self {
        BUILDING
            .with_borrow(|scopes| scopes.last().cloned())
            .unwrap_or_default()
    }

    pub(super) fn enter(&self) -> Building {
        BUILDING.with_borrow_mut(|scopes| scopes.push(self.clone()));
        Building
    }

    fn parent<N: Model>(&self, id: u64) -> Arc<OnceCell<N>> {
        self.owners
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(id)
            .or_insert_with(|| Box::new(Arc::new(OnceCell::<N>::new())))
            .downcast_ref::<Arc<OnceCell<N>>>()
            .expect("共享所属工厂类型")
            .clone()
    }

    pub(in crate::database::eloquent) async fn hash_password(
        &self,
        password: Password,
        connection: &Connection,
    ) -> DatabaseResult<Value> {
        let Some(application) = Connection::model_container(Some(connection)) else {
            return super::super::casts::hash_password(password, Some(connection)).await;
        };
        let key = PasswordKey {
            application: Arc::as_ptr(&application) as usize,
            password: password.clone(),
        };
        let cached = self
            .passwords
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(key)
            .or_default()
            .clone();
        cached
            .get_or_try_init(|| super::super::casts::hash_password(password, Some(connection)))
            .await
            .cloned()
    }
}

/// `for_` 接受的已有模型或可重用的所属工厂。
#[doc(hidden)]
pub trait IntoFactoryParent<N: Model> {
    fn __shared_factory_parent(self) -> SharedFactoryParent<N>;
}

/// 可由同一次创建操作的多个草稿共享的所属模型来源。
#[doc(hidden)]
pub struct SharedFactoryParent<N: Model>(ParentSource<N>);

impl<N: Model> SharedFactoryParent<N> {
    fn deferred<T: Send + 'static>(
        source: &Arc<SharedFactoryParent<N>>,
        scope: &FactoryBuildScope,
        id: u64,
        map: fn(N) -> T,
    ) -> DeferredFactoryParent<T> {
        let parent = Arc::clone(source);
        let reuse_parent = Arc::clone(source);
        let cached = scope.parent::<N>(id);
        let reuse_cache = Arc::clone(&cached);
        let scope = scope.clone();
        DeferredFactoryParent {
            create: Box::new(move |transaction| {
                Box::pin(async move {
                    let model = cached
                        .get_or_try_init(|| async {
                            let on = transaction.get_connection();
                            if let Some(model) = parent.0.reuse(on, &current_recycled_models()) {
                                return Ok(model);
                            }
                            parent.0.build(transaction, scope).await
                        })
                        .await?;
                    Ok(map(N::from_state(model.state().clone())))
                })
            }),
            reuse: Box::new(move |connection, pool| {
                if reuse_cache.get().is_none() {
                    let model = reuse_parent.0.reuse(connection, pool)?;
                    let _ = reuse_cache.set(model);
                }
                reuse_cache
                    .get()
                    .map(|model| map(N::from_state(model.state().clone())))
            }),
        }
    }
}

enum ParentSource<N: Model> {
    Model(N),
    Factory(Arc<Factory<N>>),
    Typed {
        open: Box<dyn Fn(FactoryBuildScope) -> DeferredFactoryParent<N> + Send + Sync>,
    },
}

impl<N: Model> ParentSource<N> {
    fn reuse(&self, connection: &Connection, inherited: &[RecycledModel]) -> Option<N> {
        match self {
            Self::Model(model) => Some(N::from_state(model.state().clone())),
            Self::Factory(factory) => {
                let connection = factory.resolve_related_connection(connection).ok()?;
                let pool = factory.recycle_pool(inherited);
                let entry = recycled_owner::<N>(&pool, Some(&connection))?;
                let model = entry.model.downcast_ref::<N>().expect("工厂所属模型类型");
                Some(N::from_state(model.state().clone()))
            }
            Self::Typed { open } => {
                (open(FactoryBuildScope::default()).reuse)(connection, inherited)
            }
        }
    }

    async fn build(
        &self,
        transaction: &mut crate::database::Transaction,
        scope: FactoryBuildScope,
    ) -> DatabaseResult<N> {
        match self {
            Self::Model(model) => Ok(N::from_state(model.state().clone())),
            Self::Factory(factory) => {
                let connection =
                    factory.resolve_related_connection(transaction.get_connection())?;
                if !transaction.belongs_to(&connection) {
                    return Err(DatabaseError::InvalidQuery(
                        "嵌套工厂必须使用所属事务的连接",
                    ));
                }
                let parent = factory
                    .resolve_owner(
                        &connection,
                        &current_recycled_models(),
                        FactoryBuild::Create,
                    )
                    .await?;
                Ok(N::from_state(parent.state().clone()))
            }
            Self::Typed { open } => (open(scope).create)(transaction).await,
        }
    }
}

impl<N: Model> IntoFactoryParent<N> for N {
    fn __shared_factory_parent(self) -> SharedFactoryParent<N> {
        SharedFactoryParent(ParentSource::Model(self))
    }
}

impl<N: Model> IntoFactoryParent<N> for &N {
    fn __shared_factory_parent(self) -> SharedFactoryParent<N> {
        N::from_state(self.state().clone()).__shared_factory_parent()
    }
}

impl<N: Model> IntoFactoryParent<N> for Factory<N> {
    fn __shared_factory_parent(self) -> SharedFactoryParent<N> {
        SharedFactoryParent(ParentSource::Factory(Arc::new(self)))
    }
}

impl<N: CreateModel> IntoFactoryParent<N> for TypedFactory<N> {
    fn __shared_factory_parent(self) -> SharedFactoryParent<N> {
        SharedFactoryParent(ParentSource::Typed {
            open: Box::new(move |scope| {
                self.clone()
                    .deferred_owner_in(std::convert::identity, scope)
            }),
        })
    }
}

/// 类型化 `for_` 支持普通和多态所属关系。
#[doc(hidden)]
pub trait FactoryParentRelation<M: Model, N: Model> {
    fn __assign_factory_parent(
        self,
        row: CreateBuilder<M>,
        parent: &Arc<SharedFactoryParent<N>>,
        scope: &FactoryBuildScope,
        id: u64,
    ) -> CreateBuilder<M>;
}

impl<M: Model, N: Model> FactoryParentRelation<M, N> for BelongsTo<M, N> {
    fn __assign_factory_parent(
        self,
        row: CreateBuilder<M>,
        parent: &Arc<SharedFactoryParent<N>>,
        scope: &FactoryBuildScope,
        id: u64,
    ) -> CreateBuilder<M> {
        let input = match &parent.0 {
            ParentSource::Model(owner) => {
                ParentInput::Existing(N::from_state(owner.state().clone()))
            }
            _ => ParentInput::Deferred(SharedFactoryParent::deferred(
                parent,
                scope,
                id,
                std::convert::identity,
            )),
        };
        row.with_belongs_to(self, input)
    }
}

impl<M: Model, N: MorphModel, E: Morph + Variant<N>> FactoryParentRelation<M, N>
    for MorphQuery<M, E>
{
    fn __assign_factory_parent(
        self,
        row: CreateBuilder<M>,
        parent: &Arc<SharedFactoryParent<N>>,
        scope: &FactoryBuildScope,
        id: u64,
    ) -> CreateBuilder<M> {
        let input = match &parent.0 {
            ParentSource::Model(owner) => {
                MorphParent::Existing(Some(E::from(N::from_state(owner.state().clone()))))
            }
            _ => MorphParent::Deferred(
                MorphType::of::<N>(),
                SharedFactoryParent::deferred(parent, scope, id, E::from),
            ),
        };
        row.with_morph_parent(self.into_descriptor(), input)
    }
}
