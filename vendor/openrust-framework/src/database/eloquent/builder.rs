use std::{
    any::{Any, TypeId},
    borrow::Borrow,
    collections::{BTreeMap, HashSet},
    marker::PhantomData,
    mem,
    sync::Arc,
};

use futures_util::TryStreamExt as _;
use indexmap::IndexMap;

use crate::{
    database::{
        Bindings, Connection, DatabaseCursor, DatabaseError, DatabaseFuture, DatabaseResult,
        FromRow, QueryDecode, Row, UnionQuery, Value, events::with_query_caller, query,
    },
    pagination::{
        CursorOptions, CursorPaginator, Links, OffsetPage, PageOptions, Paginate, Paginator,
        SimplePaginator,
    },
    support::Collection as ValueCollection,
};

use super::concerns::queries_relationships::cast_existence;
use super::{
    Attributes, Collection, Column as ModelColumn, DeclaredProjection, EagerLoads, IntoAggregate,
    IntoColumnOperand, IntoCount, IntoEager, IntoHas, Model, ModelState, Numeric, Ordered,
    QueryTable, RelationAggregate, Scope,
    casts::{AttributeCast, CastOverrides},
    column_aggregate::AggregateProjection,
    concerns::{has_relationships::load_eager, has_timestamps::timestamp},
    relations::{
        BelongsTo, BelongsToMany, ConstrainableRelation, ExistenceRelation, MorphIdentity, MorphTo,
        RelatedValues, Relation,
    },
    soft_deletes,
    soft_deleting_scope::Trashed,
};

/// 主键条件接受单值、键列表或模型集合中的主键。
#[derive(Clone, Debug)]
pub enum Key {
    Scalar(Value),
    Many(Vec<Value>),
}

impl<T: Into<Value>> From<T> for Key {
    fn from(value: T) -> Self {
        Self::Scalar(value.into())
    }
}
impl<T: Into<Value>> From<Vec<T>> for Key {
    fn from(values: Vec<T>) -> Self {
        Self::Many(values.into_iter().map(Into::into).collect())
    }
}
impl<T: Into<Value>, const N: usize> From<[T; N]> for Key {
    fn from(values: [T; N]) -> Self {
        Self::Many(values.into_iter().map(Into::into).collect())
    }
}

impl<M: Model> From<&Collection<M>> for Key {
    fn from(models: &Collection<M>) -> Self {
        Self::Many(models.model_keys())
    }
}

fn integer_key(value: Value) -> Option<i64> {
    use serde_json::Value as Json;
    let value = match value {
        Value::Integer(value) => return Some(value),
        Value::Unsigned(value) => return Some(i64::from_ne_bytes(value.to_ne_bytes())),
        Value::Real(value) => serde_json::Number::from_f64(value).map_or(Json::Null, Json::Number),
        Value::Text(value) => Json::String(value),
        Value::Bytes(value) => Json::String(String::from_utf8_lossy(&value).into_owned()),
        Value::Bool(value) => Json::Bool(value),
        Value::Json(value) => value,
        Value::RawJson(value) => serde_json::from_str(value.0.get()).unwrap_or(Json::Null),
        Value::Null => Json::Null,
        Value::InvalidJson(_) => return None,
    };
    Some(crate::support::php_integer_cast(&value))
}

fn string_key(value: Value) -> Value {
    match value {
        Value::Integer(value) => value.to_string().into(),
        Value::Unsigned(value) => value.to_string().into(),
        Value::Real(value) => crate::support::php_float_string(value).into(),
        Value::Bool(value) => if value { "1" } else { "" }.into(),
        Value::Json(_) | Value::RawJson(_) => "Array".into(),
        value => value,
    }
}

fn bind_model_keys(
    keys: impl IntoIterator<Item: TryInto<Value, Error: Into<DatabaseError>>>,
) -> DatabaseResult<Vec<Value>> {
    keys.into_iter()
        .map(
            |key| match key.try_into().map_err(Into::<DatabaseError>::into)? {
                Value::InvalidJson(_) => Err(DatabaseError::InvalidQuery("JSON 参数序列化失败")),
                value => Ok(value),
            },
        )
        .collect()
}

pub(super) fn declared_equality_attributes<M: Model>(
    conditions: &query::Conditions,
) -> BTreeMap<&'static str, (Value, bool)> {
    let mut attributes = BTreeMap::new();
    let columns = M::__declared_columns();
    conditions.for_each_equality(|column, value, typed| {
        let field = match column.rsplit_once('.') {
            Some((table, name)) if table == M::metadata().table => name,
            Some(_) => return,
            None => column,
        };
        if let Some(&name) = columns.iter().find(|name| **name == field) {
            attributes.insert(name, (value.clone(), typed));
        }
    });
    attributes
}

type AfterQuery<M> = dyn Fn(Collection<M>) -> DatabaseResult<Collection<M>> + Send + Sync;
type HydratedQuery<M> = (
    query::Builder<'static>,
    Hydration<M>,
    Vec<Arc<AfterQuery<M>>>,
);
type OnClone<M> = dyn Fn(&mut Builder<'static, M>) -> DatabaseResult<()> + Send + Sync;
type OnDelete<M> =
    dyn Fn(Builder<'static, M>) -> DatabaseFuture<'static, DatabaseResult<u64>> + Send + Sync;
type AfterPluck = dyn Fn(Vec<Value>) -> DatabaseResult<Vec<Value>> + Send + Sync;
type AfterKeyedPluck =
    dyn Fn(ValueCollection<Value>) -> DatabaseResult<ValueCollection<Value>> + Send + Sync;
type BindRelationModel<M> = dyn Fn(&mut M) -> DatabaseResult<()> + Send + Sync;

struct RelationCreation<M> {
    foreign_key: Option<&'static str>,
    discriminator: Option<&'static str>,
    bind: Box<BindRelationModel<M>>,
}

impl<M: Model> RelationCreation<M> {
    fn columns(&self) -> impl Iterator<Item = &'static str> {
        self.foreign_key.into_iter().chain(self.discriminator)
    }
}

/// Builds model queries and hydrates results from the selected connection.
pub struct Builder<'connection, M: Model, Mode = ()> {
    query: query::Builder<'connection>,
    model_table: Option<&'static str>,
    pivot: Option<super::relations::custom_pivot::PivotIdentity>,
    existence_attributes: HashSet<String>,
    pub(super) casts: CastOverrides,
    predicates: query::Conditions,
    pub(super) pending_attributes: Attributes,
    pub(super) required_relation_attributes: BTreeMap<&'static str, (Value, bool)>,
    relation_creation: Option<Arc<RelationCreation<M>>>,
    child_descriptor: Option<Arc<dyn Any + Send + Sync>>,
    eager_load: EagerLoads<M>,
    after_query: Vec<Arc<AfterQuery<M>>>,
    after_pluck: Vec<Arc<AfterPluck>>,
    after_keyed_pluck: Vec<Arc<AfterKeyedPluck>>,
    on_clone: Vec<Arc<OnClone<M>>>,
    on_delete: Option<Arc<OnDelete<M>>>,
    default_counts: bool,
    removed_scopes: Vec<String>,
    scopes: Box<IndexMap<String, super::scope::ScopeEntry<M>>>,
    trashed: Trashed,
    model: PhantomData<fn() -> (M, Mode)>,
}

#[doc(hidden)]
pub struct DeclaredQueryMode;

/// 查询由 `#[model]` 声明的模型，支持模型字段的批量写入构建器。
pub type DeclaredBuilder<M> = Builder<'static, M, DeclaredQueryMode>;

#[doc(hidden)]
pub struct RelationQueryMode;

/// 按绑定的父模型查询关联模型。子关系可在此构建器上创建关联模型。
pub type RelationBuilder<M> = Builder<'static, M, RelationQueryMode>;

#[doc(hidden)]
pub struct ChildQueryMode<D>(PhantomData<fn() -> D>);

/// 声明式子关系的已绑定模型查询。
pub type ChildQuery<D> =
    Builder<'static, <D as super::relations::NestedRelation>::Related, ChildQueryMode<D>>;

#[doc(hidden)]
pub trait BoundRelationMode: 'static {
    const LIMIT_UPDATE_TO_ONE: bool = false;
}

impl BoundRelationMode for RelationQueryMode {}
impl<D: super::relations::NestedRelation> BoundRelationMode for ChildQueryMode<D> {
    const LIMIT_UPDATE_TO_ONE: bool = D::__LIMIT_BOUND_UPDATE_TO_ONE;
}

impl<D: super::relations::NestedRelation> ChildQuery<D> {
    pub(super) fn unbound_child_descriptor(descriptor: D) -> Self {
        let empty = Builder::empty(query::Builder::on_default(D::Related::metadata().table));
        Self::with_child_descriptor(empty, descriptor)
    }

    pub(super) fn with_child_descriptor(query: RelationBuilder<D::Related>, descriptor: D) -> Self {
        let mut query = query.with_mode();
        query.child_descriptor = Some(Arc::new(descriptor));
        query
    }

    /// 访问底层关系描述器，用于需要显式父模型的关系操作。
    pub fn descriptor(&self) -> &D {
        self.child_descriptor
            .as_deref()
            .and_then(|descriptor| descriptor.downcast_ref())
            .expect("声明式子关系查询持有对应的描述器")
    }

    /// 将绑定查询交给接受普通关系查询的调用方。
    pub fn query(self) -> RelationBuilder<D::Related> {
        self.with_mode()
    }

    pub(super) fn replace_child_descriptor(mut self, descriptor: D) -> Self {
        self.child_descriptor = Some(Arc::new(descriptor));
        self
    }
}

impl<M: Model> Builder<'static, M> {
    #[doc(hidden)]
    pub fn __declared_writes(self) -> DeclaredBuilder<M> {
        self.with_mode()
    }

    pub(super) fn new(connection: Connection) -> Self {
        Self::for_query(connection.table(M::metadata().table))
    }

    pub(super) fn failed_relation(error: DatabaseError) -> DeclaredBuilder<M> {
        let error = Arc::new(error);
        let connection_error = error.clone();
        let base = query::Builder::with_connection_resolver(M::metadata().table, move || {
            Err(DatabaseError::RelationQuery(connection_error.clone()))
        });
        let mut conditions = query::Conditions::default();
        let predicate_error = error.clone();
        // 即使调用方切换了连接，原先失败的查询也不能失去关联条件后执行。
        conditions.deferred_raw(false, move |_| {
            Err(DatabaseError::RelationQuery(predicate_error.clone()))
        });
        Self::empty(base.filter(conditions))
            .with_relation_creation(None, None, move |_| {
                Err(DatabaseError::RelationQuery(error.clone()))
            })
            .__declared_writes()
    }

    pub(crate) fn for_model(model: &M, connection: &Connection) -> Self {
        let table = model.get_table();
        Self::with_model_state(model, Self::for_query(connection.table(table)))
    }

    pub(super) fn for_model_source(model: M, table: &str) -> Self {
        Self::for_query(query::Builder::with_connection_resolver(table, move || {
            model.get_connection()
        }))
    }

    pub(super) fn with_model_state(model: &M, mut query: Self) -> Self {
        let table = model.get_table();
        query.model_table = Some(table);
        query.casts.clone_from(&model.state().casts);
        query
    }

    /// 用指定底层查询构造模型查询，供模型工厂定制默认行为。
    pub fn from_query(mut query: query::Builder<'static>) -> DatabaseResult<Self> {
        query.bind_connection()?;
        Ok(Self::from_base_query(query))
    }

    fn from_base_query(query: query::Builder<'static>) -> Self {
        let scopes =
            M::metadata()
                .deleted_at
                .map(|_| {
                    (
                        std::any::type_name::<super::SoftDeletingScope>().into(),
                        super::scope::ScopeEntry::Static(
                            &super::SoftDeletingScope as &'static dyn Scope<M>,
                        ),
                    )
                })
                .into_iter()
                .chain(M::global_scopes().iter().map(|(name, scope)| {
                    ((*name).into(), super::scope::ScopeEntry::Static(*scope))
                }))
                .collect();
        Self {
            scopes: Box::new(scopes),
            ..Self::empty(query)
        }
    }
}

impl<M: Model, Mode: 'static> crate::database::DeferredUnionQuery for Builder<'static, M, Mode> {
    fn failed_union(error: DatabaseError) -> Self {
        Builder::<M>::failed_relation(error).with_mode()
    }
}

impl<M: Model, Mode: 'static> UnionQuery for Builder<'static, M, Mode> {
    fn combine(queries: impl IntoIterator<Item = Self>, all: bool) -> DatabaseResult<Self> {
        let mut queries = queries.into_iter();
        let first = queries
            .next()
            .ok_or(DatabaseError::InvalidQuery("UNION 至少需要一个查询"))?;
        let mut first = first.apply_default_counts()?.apply_scopes()?;
        let qualifier = first.table_name();
        let alias = qualifier.rsplit('.').next().unwrap_or(qualifier).to_owned();
        let branch = first.snapshot_connection_query()?.into_union_branch();
        let branches = queries.map(|query| {
            query
                .apply_default_counts()?
                .apply_scopes()
                .map(Self::into_union_branch)
        });
        first.query = branch.combine_union(branches, &alias, all)?;
        first.predicates = query::Conditions::default();
        first.scopes.clear();
        Ok(first)
    }
}

impl<M: Model, Mode: 'static> Builder<'static, M, Mode> {
    fn for_query(query: query::Builder<'static>) -> Self {
        M::new_eloquent_builder(Builder::from_base_query(query)).with_mode()
    }

    /// 复制查询及其配置，再在副本上执行已注册的克隆回调。
    pub fn clone_query(&self) -> DatabaseResult<Self> {
        let mut cloned = self.snapshot_connection_query()?;
        cloned.run_on_clone_callbacks()?;
        Ok(cloned)
    }

    pub(super) fn snapshot_connection_query(&self) -> DatabaseResult<Self> {
        Ok(self.snapshot(self.query.clone_connection_query()?))
    }

    fn snapshot(&self, query: query::Builder<'static>) -> Self {
        Self {
            query,
            model_table: self.model_table,
            pivot: self.pivot,
            existence_attributes: self.existence_attributes.clone(),
            casts: self.casts.clone(),
            predicates: self.predicates.clone(),
            pending_attributes: self.pending_attributes.clone(),
            required_relation_attributes: self.required_relation_attributes.clone(),
            relation_creation: self.relation_creation.clone(),
            child_descriptor: self.child_descriptor.clone(),
            eager_load: self.eager_load.clone(),
            after_query: self.after_query.clone(),
            after_pluck: self.after_pluck.clone(),
            after_keyed_pluck: self.after_keyed_pluck.clone(),
            on_clone: self.on_clone.clone(),
            on_delete: self.on_delete.clone(),
            default_counts: self.default_counts,
            removed_scopes: self.removed_scopes.clone(),
            scopes: self.scopes.clone(),
            trashed: self.trashed,
            model: PhantomData,
        }
    }

    pub(super) fn eager_template() -> Self {
        Self::for_query(query::Builder::on_default(M::metadata().table))
            .with_only(M::with_default_relations)
            .enable_default_counts()
    }

    pub(super) fn eager_snapshot(&self, connection: Option<&Connection>) -> Self {
        self.snapshot(self.query.eager_snapshot(connection))
    }

    pub(super) fn specified_eager_connection(&self) -> DatabaseResult<Option<Connection>> {
        self.query.specified_eager_connection()
    }

    pub(super) fn with_relation_projection(mut self, projection: &str) -> Self {
        self.query = Self::default_model_columns(self.query).select_default(projection);
        self
    }

    /// 注册克隆回调。回调可调整副本，也可返回数据库错误。
    #[must_use]
    pub fn on_clone(
        mut self,
        callback: impl Fn(&mut Builder<'static, M>) -> DatabaseResult<()> + Send + Sync + 'static,
    ) -> Self {
        self.on_clone.push(Arc::new(callback));
        self
    }

    fn run_on_clone_callbacks(&mut self) -> DatabaseResult<()> {
        for callback in self.on_clone.clone() {
            self.with_model_builder(|query| callback(query))?;
        }
        Ok(())
    }
    /// Filters by the existence of a registered relation or dot-separated path.
    pub fn where_has_path(self, path: &str) -> DatabaseResult<Self> {
        self.has_path_count(path, ">=", 1)
    }

    /// Filters by the absence of a complete registered relation path.
    pub fn where_doesnt_have_path(self, path: &str) -> DatabaseResult<Self> {
        self.has_path_count(path, "<", 1)
    }

    /// Applies the count comparison at the final segment of the relation path.
    pub fn has_path_count(
        mut self,
        path: &str,
        operator: &str,
        count: u64,
    ) -> DatabaseResult<Self> {
        self.add_path_filter(path, (operator, count), false, None, None)?;
        Ok(self)
    }

    query_callers! {
    /// Discovers stored morph aliases before filtering by a named relation path.
    pub async fn where_has_path_all(self, path: &str) -> DatabaseResult<Self> {
        self.has_path_count_all(path, ">=", 1).await
    }

    /// Discovers stored morph aliases before testing for a missing relation path.
    pub async fn where_doesnt_have_path_all(self, path: &str) -> DatabaseResult<Self> {
        self.has_path_count_all(path, "<", 1).await
    }

    /// Discovers stored morph aliases and compares the final segment's count.
    pub async fn has_path_count_all(
        mut self,
        path: &str,
        operator: &str,
        count: u64,
    ) -> DatabaseResult<Self> {
        let found = self.discover_path(path).await?;
        self.add_path_filter(path, (operator, count), false, None, Some(&found))?;
        Ok(self)
    }
    }

    pub fn where_relation_path(
        self,
        path: &str,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        self.filter_path_with(
            path,
            ">=",
            false,
            &Self::path_column(column, operator, value.into()),
            None,
        )
    }

    pub fn or_where_relation_path(
        self,
        path: &str,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        self.filter_path_with(
            path,
            ">=",
            true,
            &Self::path_column(column, operator, value.into()),
            None,
        )
    }

    pub fn where_doesnt_have_relation_path(
        self,
        path: &str,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        self.filter_path_with(
            path,
            "<",
            false,
            &Self::path_column(column, operator, value.into()),
            None,
        )
    }

    pub fn or_where_doesnt_have_relation_path(
        self,
        path: &str,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        self.filter_path_with(
            path,
            "<",
            true,
            &Self::path_column(column, operator, value.into()),
            None,
        )
    }

    /// Filters using a grouped predicate on the final relationship in the path.
    pub fn where_relation_path_with(
        self,
        path: &str,
        constraint: impl Fn(query::Conditions, &str) -> query::Conditions + Send + Sync + 'static,
    ) -> DatabaseResult<Self> {
        let constraint: super::named_relations::PathConstraint = std::sync::Arc::new(constraint);
        self.filter_path_with(path, ">=", false, &constraint, None)
    }

    pub fn with_where_relation_path(
        self,
        path: &str,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        self.with_where_path(
            path,
            Self::path_column(column, operator, value.into()),
            None,
        )
    }

    /// Applies the same grouped predicate when filtering and loading the path.
    pub fn with_where_relation_path_with(
        self,
        path: &str,
        constraint: impl Fn(query::Conditions, &str) -> query::Conditions + Send + Sync + 'static,
    ) -> DatabaseResult<Self> {
        self.with_where_path(path, std::sync::Arc::new(constraint), None)
    }

    query_callers! {
    /// Filters the final relationship after discovering stored morph aliases.
    pub async fn where_relation_path_all(
        mut self,
        path: &str,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        let constraint = Self::path_column(column, operator, value.into());
        let found = self.discover_path(path).await?;
        self.filter_path_with(path, ">=", false, &constraint, Some(&found))
    }

    /// Tests for the absence of a matching relationship after morph alias discovery.
    pub async fn where_doesnt_have_relation_path_all(
        mut self,
        path: &str,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        let constraint = Self::path_column(column, operator, value.into());
        let found = self.discover_path(path).await?;
        self.filter_path_with(path, "<", false, &constraint, Some(&found))
    }

    /// Applies the final column predicate using the same aliases for filtering and loading.
    pub async fn with_where_relation_path_all(
        mut self,
        path: &str,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        let constraint = Self::path_column(column, operator, value.into());
        let found = self.discover_path(path).await?;
        self.with_where_path(path, constraint, Some(&found))
    }

    /// Applies a grouped final predicate using the same aliases for filtering and loading.
    pub async fn with_where_relation_path_all_with(
        mut self,
        path: &str,
        constraint: impl Fn(query::Conditions, &str) -> query::Conditions + Send + Sync + 'static,
    ) -> DatabaseResult<Self> {
        let found = self.discover_path(path).await?;
        self.with_where_path(path, std::sync::Arc::new(constraint), Some(&found))
    }
    }

    async fn discover_path(
        &mut self,
        path: &str,
    ) -> DatabaseResult<super::named_relations::DiscoveredMorphs> {
        Self::validate_path(path)?;
        let mut found = super::named_relations::DiscoveredMorphs::default();
        let connection = self.bind_source_connection()?;
        super::NamedRelations::<M>::discover(&connection, path, &mut found).await?;
        Ok(found)
    }

    fn with_where_path(
        self,
        path: &str,
        constraint: super::named_relations::PathConstraint,
        discovered: Option<&super::named_relations::DiscoveredMorphs>,
    ) -> DatabaseResult<Self> {
        let query = self.filter_path_with(path, ">=", false, &constraint, discovered)?;
        Ok(
            query.with_eager_loads(super::NamedRelations::<M>::prepare_constrained(
                &[path],
                Some(&constraint),
                discovered,
            )?),
        )
    }

    fn filter_path_with(
        mut self,
        path: &str,
        operator: &str,
        or: bool,
        constraint: &super::named_relations::PathConstraint,
        discovered: Option<&super::named_relations::DiscoveredMorphs>,
    ) -> DatabaseResult<Self> {
        self.add_path_filter(path, (operator, 1), or, Some(constraint), discovered)?;
        Ok(self)
    }

    fn add_path_filter(
        &mut self,
        path: &str,
        (operator, count): (&str, u64),
        or: bool,
        constraint: Option<&super::named_relations::PathConstraint>,
        discovered: Option<&super::named_relations::DiscoveredMorphs>,
    ) -> DatabaseResult<()> {
        Self::validate_path(path)?;
        if discovered.is_none()
            && !self.query.connection_is_bound()
            && let Some(qualifier) = self.query.source_qualifier()
        {
            super::NamedRelations::<M>::check_filter_root(path)?;
            let qualifier = qualifier.to_owned();
            let path = path.to_owned();
            let operator = operator.to_owned();
            let constraint = constraint.cloned();
            self.predicates.deferred_raw(or, move |connection| {
                super::NamedRelations::<M>::filter(
                    connection,
                    &connection.table(&qualifier),
                    &path,
                    (&operator, count),
                    None,
                    constraint.as_ref(),
                )
            });
            return Ok(());
        }
        let expression = super::NamedRelations::<M>::filter(
            &self.bind_source_connection()?,
            &self.query,
            path,
            (operator, count),
            discovered,
            constraint,
        )?;
        self.predicates.raw(or, expression);
        Ok(())
    }

    fn path_column(
        column: &str,
        operator: &str,
        value: Value,
    ) -> super::named_relations::PathConstraint {
        let column = column.to_owned();
        let operator = operator.to_owned();
        std::sync::Arc::new(move |conditions, qualifier| {
            let qualified;
            let column = if column.contains('.') {
                &column
            } else {
                qualified = format!("{qualifier}.{column}");
                &qualified
            };
            conditions.r#where(column, &operator, value.clone())
        })
    }

    fn validate_path(path: &str) -> DatabaseResult<()> {
        if path.split('.').any(str::is_empty) {
            return Err(DatabaseError::InvalidQuery("invalid relationship path"));
        }
        Ok(())
    }
}

macro_rules! forward_predicates {
    ($($method:ident($($argument:ident: $value:ty),+)),+ $(,)?) => {
        $(
            pub fn $method(&mut self, $($argument: $value),+) -> &mut Self {
                self.predicates = mem::take(&mut self.predicates).$method($($argument),+);
                self
            }
        )+
    };
}

impl<'connection, M: Model, Mode: 'static> Builder<'connection, M, Mode> {
    fn default_model_columns(query: query::Builder<'connection>) -> query::Builder<'connection> {
        let columns = M::__declared_columns();
        if query.has_columns() || query.has_grouping() || columns.is_empty() {
            return query;
        }
        let Some(table) = query.source_qualifier().filter(|table| !table.is_empty()) else {
            return query;
        };
        // 迁移新增列时，已预备的模型查询仍使用相同的结果列。
        let qualified = columns
            .iter()
            .map(|column| format!("{table}.{column}"))
            .collect::<Vec<_>>();
        query.select(qualified)
    }

    fn empty(query: query::Builder<'connection>) -> Self {
        let query = if super::concerns::has_relationships::EAGER_WRITER
            .try_with(|_| ())
            .is_ok()
        {
            query.use_write_connection()
        } else {
            query
        };
        Self {
            query,
            model_table: None,
            pivot: None,
            existence_attributes: HashSet::new(),
            casts: CastOverrides::default(),
            predicates: query::Conditions::default(),
            pending_attributes: Attributes::new(),
            required_relation_attributes: BTreeMap::new(),
            relation_creation: None,
            child_descriptor: None,
            eager_load: EagerLoads::default(),
            after_query: Vec::new(),
            after_pluck: Vec::new(),
            after_keyed_pluck: Vec::new(),
            on_clone: Vec::new(),
            on_delete: None,
            default_counts: false,
            removed_scopes: Vec::new(),
            scopes: Box::default(),
            trashed: Trashed::default(),
            model: PhantomData,
        }
    }

    pub(super) fn with_mode<Next>(self) -> Builder<'connection, M, Next> {
        let Self {
            query,
            model_table,
            pivot,
            existence_attributes,
            casts,
            predicates,
            pending_attributes,
            required_relation_attributes,
            relation_creation,
            child_descriptor,
            eager_load,
            after_query,
            after_pluck,
            after_keyed_pluck,
            on_clone,
            on_delete,
            default_counts,
            removed_scopes,
            scopes,
            trashed,
            model: _,
        } = self;
        Builder {
            query,
            model_table,
            pivot,
            existence_attributes,
            casts,
            predicates,
            pending_attributes,
            required_relation_attributes,
            relation_creation,
            child_descriptor,
            eager_load,
            after_query,
            after_pluck,
            after_keyed_pluck,
            on_clone,
            on_delete,
            default_counts,
            removed_scopes,
            scopes,
            trashed,
            model: PhantomData,
        }
    }

    /// 交给接受普通 Eloquent 查询的作用域、关系或扩展。
    pub fn into_builder(self) -> Builder<'connection, M> {
        self.with_mode()
    }

    fn with_model_builder<R>(&mut self, f: impl FnOnce(&mut Builder<'connection, M>) -> R) -> R {
        let placeholder = Self::empty(query::Builder::on_default(M::metadata().table));
        let mut original = ModelBuilderBorrow {
            borrowed: mem::replace(self, placeholder).into_builder(),
            destination: self,
        };
        f(&mut original.borrowed)
    }

    pub(crate) fn source_connection(&self) -> DatabaseResult<Connection> {
        self.query.get_connection()
    }

    pub(super) fn bind_source_connection(&mut self) -> DatabaseResult<Connection> {
        self.query.bind_connection()
    }

    crate::database::query::relative_date_methods!([&mut] self => &mut Self);

    forward_predicates! {
        where_any(columns: &[&str], operator: &str, value: impl Into<Value>),
        or_where_any(columns: &[&str], operator: &str, value: impl Into<Value>),
        where_all(columns: &[&str], operator: &str, value: impl Into<Value>),
        or_where_all(columns: &[&str], operator: &str, value: impl Into<Value>),
        where_none(columns: &[&str], operator: &str, value: impl Into<Value>),
        or_where_none(columns: &[&str], operator: &str, value: impl Into<Value>),
        where_date(column: &str, operator: &str, value: jiff::civil::Date),
        or_where_date(column: &str, operator: &str, value: jiff::civil::Date),
        where_time(column: &str, operator: &str, value: jiff::civil::Time),
        or_where_time(column: &str, operator: &str, value: jiff::civil::Time),
        where_day(column: &str, operator: &str, value: u32),
        or_where_day(column: &str, operator: &str, value: u32),
        where_month(column: &str, operator: &str, value: u32),
        or_where_month(column: &str, operator: &str, value: u32),
        where_year(column: &str, operator: &str, value: i32),
        or_where_year(column: &str, operator: &str, value: i32),
        where_column(column: &str, operator: &str, other: &str),
        or_where_column(column: &str, operator: &str, other: &str),
        where_null_safe_equals(column: &str, value: impl Into<Value>),
        or_where_null_safe_equals(column: &str, value: impl Into<Value>),
        where_null_safe_equals_operands(left: impl Into<query::Column>, right: impl Into<query::ValueOperand>, or: bool),
        where_null(column: &str),
        or_where_null(column: &str),
        where_not_null(column: &str),
        or_where_not_null(column: &str),
        where_in(column: &str, values: Vec<Value>),
        or_where_in(column: &str, values: Vec<Value>),
        where_not_in(column: &str, values: Vec<Value>),
        or_where_not_in(column: &str, values: Vec<Value>),
        where_between(column: &str, bounds: [Value; 2]),
        or_where_between(column: &str, bounds: [Value; 2]),
        where_not_between(column: &str, bounds: [Value; 2]),
        or_where_not_between(column: &str, bounds: [Value; 2]),
        where_between_columns(column: &str, bounds: [&str; 2]),
        or_where_between_columns(column: &str, bounds: [&str; 2]),
        where_not_between_columns(column: &str, bounds: [&str; 2]),
        or_where_not_between_columns(column: &str, bounds: [&str; 2]),
        where_value_between(value: impl Into<query::ValueOperand>, bounds: [impl Into<query::Column>; 2]),
        or_where_value_between(value: impl Into<query::ValueOperand>, bounds: [impl Into<query::Column>; 2]),
        where_value_not_between(value: impl Into<query::ValueOperand>, bounds: [impl Into<query::Column>; 2]),
        or_where_value_not_between(value: impl Into<query::ValueOperand>, bounds: [impl Into<query::Column>; 2]),
        where_integer_in_raw(column: &str, values: Vec<i64>),
        or_where_integer_in_raw(column: &str, values: Vec<i64>),
        where_integer_not_in_raw(column: &str, values: Vec<i64>),
        or_where_integer_not_in_raw(column: &str, values: Vec<i64>),
        where_like(column: &str, pattern: &str, case_sensitive: bool),
        where_binary(column: &str, value: impl Into<Value>),
        or_where_binary(column: &str, value: impl Into<Value>),
        where_not_binary(column: &str, value: impl Into<Value>),
        or_where_not_binary(column: &str, value: impl Into<Value>),
        or_where_like(column: &str, pattern: &str, case_sensitive: bool),
        where_not_like(column: &str, pattern: &str, case_sensitive: bool),
        or_where_not_like(column: &str, pattern: &str, case_sensitive: bool),
        where_json_contains(selector: &str, value: serde_json::Value),
        or_where_json_contains(selector: &str, value: serde_json::Value),
        where_json_doesnt_contain(selector: &str, value: serde_json::Value),
        or_where_json_doesnt_contain(selector: &str, value: serde_json::Value),
        where_json_contains_key(selector: &str),
        or_where_json_contains_key(selector: &str),
        where_json_doesnt_contain_key(selector: &str),
        or_where_json_doesnt_contain_key(selector: &str),
        where_json_length(selector: &str, operator: &str, value: i64),
        or_where_json_length(selector: &str, operator: &str, value: i64),
        where_json_overlaps(selector: &str, value: impl Into<query::JsonOperand>),
        or_where_json_overlaps(selector: &str, value: impl Into<query::JsonOperand>),
        where_json_doesnt_overlap(selector: &str, value: impl Into<query::JsonOperand>),
        or_where_json_doesnt_overlap(selector: &str, value: impl Into<query::JsonOperand>),
    }

    pub fn r#where(&mut self, column: &str, operator: &str, value: impl Into<Value>) -> &mut Self {
        self.predicates = mem::take(&mut self.predicates).r#where(column, operator, value);
        self
    }

    pub fn or_where(&mut self, column: &str, operator: &str, value: impl Into<Value>) -> &mut Self {
        self.predicates = mem::take(&mut self.predicates).or_where(column, operator, value);
        self
    }

    /// 根据动态方法名追加模型查询条件。
    pub fn dynamic_where(&mut self, method: &str, values: Vec<Value>) -> DatabaseResult<&mut Self> {
        self.predicates.add_dynamic_where(method, values)?;
        Ok(self)
    }

    pub fn where_nested(
        &mut self,
        configure: impl FnOnce(query::Conditions) -> query::Conditions,
    ) -> &mut Self {
        self.predicates = mem::take(&mut self.predicates).where_nested(configure);
        self
    }

    /// 追加由类型化列或查询表达式组成的条件。
    pub fn filter(mut self, conditions: impl query::IntoCondition) -> Self {
        if let Some(conditions) = conditions.into_condition() {
            self.where_nested(|_| conditions);
        }
        self
    }

    /// 用 OR 追加一组带括号的条件。
    pub fn or_where_nested(
        &mut self,
        configure: impl FnOnce(query::Conditions) -> query::Conditions,
    ) -> &mut Self {
        self.predicates = mem::take(&mut self.predicates).or_where_nested(configure);
        self
    }

    /// 追加带绑定参数的 SQL 条件。
    pub fn where_raw(&mut self, sql: &str, bindings: Vec<Value>) -> &mut Self {
        self.predicates = mem::take(&mut self.predicates).where_raw(sql, bindings);
        self
    }

    /// 用 OR 追加带绑定参数的 SQL 条件。
    pub fn or_where_raw(&mut self, sql: &str, bindings: Vec<Value>) -> &mut Self {
        self.predicates = mem::take(&mut self.predicates).or_where_raw(sql, bindings);
        self
    }

    /// 追加子查询存在条件。
    pub fn where_exists(&mut self, query: &mut query::Builder<'_>) -> DatabaseResult<&mut Self> {
        self.add_where_exists_query(query, false, false)
    }

    /// 用 OR 追加子查询存在条件。
    pub fn or_where_exists(&mut self, query: &mut query::Builder<'_>) -> DatabaseResult<&mut Self> {
        self.add_where_exists_query(query, true, false)
    }

    /// 追加子查询不存在条件。
    pub fn where_not_exists(
        &mut self,
        query: &mut query::Builder<'_>,
    ) -> DatabaseResult<&mut Self> {
        self.add_where_exists_query(query, false, true)
    }

    /// 用 OR 追加子查询不存在条件。
    pub fn or_where_not_exists(
        &mut self,
        query: &mut query::Builder<'_>,
    ) -> DatabaseResult<&mut Self> {
        self.add_where_exists_query(query, true, true)
    }

    /// 在当前连接上配置子查询并追加存在条件。
    pub fn where_exists_with(
        &mut self,
        configure: impl FnOnce(query::Builder<'static>) -> query::Builder<'static>,
        or: bool,
        negated: bool,
    ) -> DatabaseResult<&mut Self> {
        let mut query = configure(self.query.subquery(""));
        self.add_where_exists_query(&mut query, or, negated)
    }

    /// 按指定的连接符和否定选项追加子查询存在条件。
    pub fn add_where_exists_query(
        &mut self,
        query: &mut query::Builder<'_>,
        or: bool,
        negated: bool,
    ) -> DatabaseResult<&mut Self> {
        let conditions = self.query.exists_conditions(query, or, negated)?;
        self.predicates.extend(conditions);
        Ok(self)
    }

    /// 检查列值是否在子查询结果中。
    pub fn where_in_sub(
        &mut self,
        column: &str,
        query: &mut query::Builder<'_>,
    ) -> DatabaseResult<&mut Self> {
        self.where_in_sub_boolean(column, query, false, false)
    }

    /// 检查列值是否不在子查询结果中。
    pub fn where_not_in_sub(
        &mut self,
        column: &str,
        query: &mut query::Builder<'_>,
    ) -> DatabaseResult<&mut Self> {
        self.where_in_sub_boolean(column, query, false, true)
    }

    /// 用 OR 检查列值是否在子查询结果中。
    pub fn or_where_in_sub(
        &mut self,
        column: &str,
        query: &mut query::Builder<'_>,
    ) -> DatabaseResult<&mut Self> {
        self.where_in_sub_boolean(column, query, true, false)
    }

    /// 用 OR 检查列值是否不在子查询结果中。
    pub fn or_where_not_in_sub(
        &mut self,
        column: &str,
        query: &mut query::Builder<'_>,
    ) -> DatabaseResult<&mut Self> {
        self.where_in_sub_boolean(column, query, true, true)
    }

    /// 在当前连接上配置 IN 或 NOT IN 子查询。
    pub fn where_in_sub_with(
        &mut self,
        column: &str,
        configure: impl FnOnce(query::Builder<'static>) -> query::Builder<'static>,
        or: bool,
        negated: bool,
    ) -> DatabaseResult<&mut Self> {
        let mut query = configure(self.query.subquery(""));
        self.where_in_sub_boolean(column, &mut query, or, negated)
    }

    fn where_in_sub_boolean(
        &mut self,
        column: &str,
        query: &mut query::Builder<'_>,
        or: bool,
        negated: bool,
    ) -> DatabaseResult<&mut Self> {
        let conditions = self.query.in_sub_conditions(column, query, or, negated)?;
        self.predicates.extend(conditions);
        Ok(self)
    }

    /// 将列与标量子查询结果比较。
    pub fn where_sub(
        &mut self,
        column: &str,
        operator: &str,
        query: &mut query::Builder<'_>,
    ) -> DatabaseResult<&mut Self> {
        self.where_sub_boolean(column, operator, query, false)
    }

    /// 用 OR 追加列与标量子查询结果的比较。
    pub fn or_where_sub(
        &mut self,
        column: &str,
        operator: &str,
        query: &mut query::Builder<'_>,
    ) -> DatabaseResult<&mut Self> {
        self.where_sub_boolean(column, operator, query, true)
    }

    /// 在当前连接配置右侧标量子查询，再与列比较。
    pub fn where_sub_with(
        &mut self,
        column: &str,
        operator: &str,
        configure: impl FnOnce(query::Builder<'static>) -> query::Builder<'static>,
        or: bool,
    ) -> DatabaseResult<&mut Self> {
        let mut query = configure(self.query.subquery(""));
        self.where_sub_boolean(column, operator, &mut query, or)
    }

    fn where_sub_boolean(
        &mut self,
        column: &str,
        operator: &str,
        query: &mut query::Builder<'_>,
        or: bool,
    ) -> DatabaseResult<&mut Self> {
        let conditions = self
            .query
            .scalar_sub_conditions(column, operator, query, or)?;
        self.predicates.extend(conditions);
        Ok(self)
    }

    /// 将标量子查询结果与绑定值或表达式比较。
    pub fn where_sub_value(
        &mut self,
        query: &mut query::Builder<'_>,
        operator: &str,
        value: impl Into<query::ValueOperand>,
        or: bool,
    ) -> DatabaseResult<&mut Self> {
        let conditions = self
            .query
            .scalar_sub_value_conditions(query, operator, value, or)?;
        self.predicates.extend(conditions);
        Ok(self)
    }

    /// 在当前连接配置左侧标量子查询，再与值比较。
    pub fn where_sub_value_with(
        &mut self,
        configure: impl FnOnce(query::Builder<'static>) -> query::Builder<'static>,
        operator: &str,
        value: impl Into<query::ValueOperand>,
        or: bool,
    ) -> DatabaseResult<&mut Self> {
        let mut query = configure(self.query.subquery(""));
        self.where_sub_value(&mut query, operator, value, or)
    }

    /// 比较多列组成的行值。
    pub fn where_row_values(
        &mut self,
        columns: &[&str],
        operator: &str,
        values: Vec<Value>,
    ) -> DatabaseResult<&mut Self> {
        self.predicates
            .row_values(false, columns, operator, values)?;
        Ok(self)
    }

    /// 用 OR 追加多列行值比较。
    pub fn or_where_row_values(
        &mut self,
        columns: &[&str],
        operator: &str,
        values: Vec<Value>,
    ) -> DatabaseResult<&mut Self> {
        self.predicates
            .row_values(true, columns, operator, values)?;
        Ok(self)
    }

    /// 用 AND 加入一组取反的条件。
    pub fn where_not(
        &mut self,
        configure: impl FnOnce(query::Conditions) -> query::Conditions,
    ) -> &mut Self {
        self.predicates = mem::take(&mut self.predicates).where_not(configure);
        self
    }

    /// 用 OR 加入一组取反的条件。
    pub fn or_where_not(
        &mut self,
        configure: impl FnOnce(query::Conditions) -> query::Conditions,
    ) -> &mut Self {
        self.predicates = mem::take(&mut self.predicates).or_where_not(configure);
        self
    }

    pub fn where_full_text(&mut self, columns: &[&str], value: &str) -> &mut Self {
        self.predicates = mem::take(&mut self.predicates).where_full_text(columns, value);
        self
    }

    pub fn or_where_full_text(&mut self, columns: &[&str], value: &str) -> &mut Self {
        self.predicates = mem::take(&mut self.predicates).or_where_full_text(columns, value);
        self
    }

    pub fn where_full_text_with(
        &mut self,
        columns: &[&str],
        value: &str,
        options: query::FullTextOptions,
    ) -> &mut Self {
        self.predicates =
            mem::take(&mut self.predicates).where_full_text_with(columns, value, options);
        self
    }

    pub fn or_where_full_text_with(
        &mut self,
        columns: &[&str],
        value: &str,
        options: query::FullTextOptions,
    ) -> &mut Self {
        self.predicates =
            mem::take(&mut self.predicates).or_where_full_text_with(columns, value, options);
        self
    }

    pub fn where_vector_distance_less_than(
        &mut self,
        column: impl Into<query::Column>,
        vector: &[f64],
        max_distance: f64,
    ) -> &mut Self {
        self.predicates = mem::take(&mut self.predicates).where_vector_distance_less_than(
            column,
            vector,
            max_distance,
        );
        self
    }

    pub fn or_where_vector_distance_less_than(
        &mut self,
        column: impl Into<query::Column>,
        vector: &[f64],
        max_distance: f64,
    ) -> &mut Self {
        self.predicates = mem::take(&mut self.predicates).or_where_vector_distance_less_than(
            column,
            vector,
            max_distance,
        );
        self
    }

    pub fn where_vector_similar_to(
        mut self,
        column: impl Into<query::Column>,
        vector: &[f64],
        min_similarity: f64,
        order: bool,
    ) -> DatabaseResult<Self> {
        let max_distance = query::vector::similarity_max_distance(min_similarity)?;
        let column = column.into();
        self.where_vector_distance_less_than(column.clone(), vector, max_distance);
        if order {
            self.order_by_vector_distance(column, vector)
        } else {
            Ok(self)
        }
    }

    pub async fn where_vector_similar_to_text(
        self,
        column: impl Into<query::Column> + Send,
        text: &str,
        min_similarity: f64,
        order: bool,
    ) -> DatabaseResult<Self> {
        query::vector::similarity_max_distance(min_similarity)?;
        let vector = self.query.text_vector(text).await?;
        self.where_vector_similar_to(column, &vector, min_similarity, order)
    }

    pub async fn where_vector_distance_less_than_text(
        &mut self,
        column: impl Into<query::Column> + Send,
        text: &str,
        max_distance: f64,
    ) -> DatabaseResult<&mut Self> {
        query::vector::validate_max_distance(max_distance)?;
        let vector = self.query.text_vector(text).await?;
        Ok(self.where_vector_distance_less_than(column, &vector, max_distance))
    }

    pub async fn or_where_vector_distance_less_than_text(
        &mut self,
        column: impl Into<query::Column> + Send,
        text: &str,
        max_distance: f64,
    ) -> DatabaseResult<&mut Self> {
        query::vector::validate_max_distance(max_distance)?;
        let vector = self.query.text_vector(text).await?;
        Ok(self.or_where_vector_distance_less_than(column, &vector, max_distance))
    }

    pub fn where_key(&mut self, value: impl Into<Key>) -> &mut Self {
        self.key_condition(value.into(), false, false)
    }

    pub fn where_key_not(&mut self, value: impl Into<Key>) -> &mut Self {
        self.key_condition(value.into(), false, true)
    }

    /// 按主键排除一个模型。
    #[must_use]
    pub fn except_model(mut self, model: &M) -> Self {
        self.where_key_not(model.get_key().cloned().unwrap_or(Value::Null));
        self
    }

    /// 按主键排除一组模型，可传入集合的迭代器。
    #[must_use]
    pub fn except<'a>(mut self, models: impl IntoIterator<Item = &'a M>) -> Self
    where
        M: 'a,
    {
        let keys: Vec<_> = models
            .into_iter()
            .map(|model| model.get_key().cloned().unwrap_or(Value::Null))
            .collect();
        self.where_key_not(keys);
        self
    }

    pub fn or_where_key(&mut self, value: impl Into<Key>) -> &mut Self {
        self.key_condition(value.into(), true, false)
    }

    pub fn or_where_key_not(&mut self, value: impl Into<Key>) -> &mut Self {
        self.key_condition(value.into(), true, true)
    }

    fn key_condition(&mut self, value: Key, or: bool, not: bool) -> &mut Self {
        let column = self.qualify_query_column(M::metadata().primary_key);
        let integer =
            M::from_state(ModelState::default()).get_key_type() == super::ModelKeyType::Integer;
        // 声明式非自增主键按实际绑定值查询，避免把枚举或自定义键转换成整数。
        let integer_list = integer && (M::__declared_columns().is_empty() || M::get_incrementing());
        let configure = |group: query::Conditions| match value {
            Key::Scalar(value) => group.r#where(
                &column,
                if not { "!=" } else { "=" },
                if integer { value } else { string_key(value) },
            ),
            Key::Many(values) if integer_list => {
                let Some(values) = values
                    .into_iter()
                    .map(integer_key)
                    .collect::<Option<Vec<_>>>()
                else {
                    let mut group = group;
                    group.deferred_raw(false, |_| {
                        Err(DatabaseError::InvalidQuery("JSON 参数序列化失败"))
                    });
                    return group;
                };
                if not {
                    group.where_integer_not_in_raw(&column, values)
                } else {
                    group.where_integer_in_raw(&column, values)
                }
            }
            Key::Many(values) => {
                if not {
                    group.where_not_in(&column, values)
                } else {
                    group.where_in(&column, values)
                }
            }
        };
        let predicates = mem::take(&mut self.predicates);
        self.predicates = if or {
            predicates.or_where_nested(configure)
        } else {
            configure(predicates)
        };
        self
    }

    pub fn qualify_column(&self, column: &str) -> String {
        let model_table = self.model_table.unwrap_or(M::metadata().table);
        let qualifier = self.table_name();
        if let Some(column) = column
            .strip_prefix(model_table)
            .and_then(|suffix| suffix.strip_prefix('.'))
        {
            return format!("{qualifier}.{column}");
        }
        super::model::qualify_column(qualifier, column)
    }

    pub(super) fn qualify_query_column(&self, column: &str) -> String {
        let table = self
            .query
            .write_table_reference()
            .unwrap_or_else(|_| self.table_name());
        super::model::qualify_column(table, column)
    }

    /// 按原顺序补全列名的表限定，并将模型表前缀替换为当前别名。
    pub fn qualify_columns(
        &self,
        columns: impl IntoIterator<Item = impl Into<query::Column>>,
    ) -> Vec<query::Column> {
        columns
            .into_iter()
            .map(|column| {
                let mut column = column.into();
                column.map_identifiers(&|name| *name = self.qualify_column(name));
                column
            })
            .collect()
    }

    pub(super) fn table_name(&self) -> &str {
        self.query
            .source_qualifier()
            .filter(|source| !source.is_empty())
            .or(self.model_table)
            .unwrap_or(M::metadata().table)
    }

    /// 设置查询来源表，支持通过 AS 指定别名。
    #[must_use]
    pub fn from(mut self, source: impl Into<query::Source>) -> Self {
        self.query = self.query.from(source);
        self
    }

    /// 使用具名子查询作为模型查询来源。
    pub fn from_sub(mut self, query: &mut query::Builder<'_>, alias: &str) -> DatabaseResult<Self> {
        self.query = self.query.from_sub(query, alias)?;
        Ok(self)
    }

    /// 使用可信 SQL 作为查询来源，参数值通过 bindings 传递。
    #[must_use]
    pub fn from_raw(mut self, expression: &str, bindings: Vec<Value>) -> Self {
        self.query = self.query.from_raw(expression, bindings);
        self
    }

    #[must_use]
    pub fn select<Kind>(mut self, columns: impl query::IntoSelections<Kind>) -> Self {
        self.default_counts = false;
        self.select_relation_columns(columns)
    }

    /// 按顺序追加投影，跳过已经选中的同名列。
    #[must_use]
    pub fn add_select<Kind>(mut self, columns: impl query::IntoSelections<Kind>) -> Self {
        let columns = columns.into_selections();
        if columns.iter().any(query::Column::is_scalar_subquery) {
            self.query = Self::default_model_columns(self.query);
        }
        self.query = self.query.add_select(columns);
        self
    }

    pub(crate) fn add_model_column(mut self, column: &str) -> Self {
        self.query = Self::default_model_columns(self.query);
        if self.query.has_columns() {
            let column = self.qualify_query_column(column);
            self.query = self.query.add_select([column]);
        }
        self
    }

    /// 追加具名子查询，首次选列时一并选取模型的默认列。
    pub fn add_select_sub(
        mut self,
        query: &mut query::Builder<'_>,
        alias: &str,
    ) -> DatabaseResult<Self> {
        self.query = Self::default_model_columns(self.query).add_select_sub(query, alias)?;
        Ok(self)
    }

    /// 为模型查询追加带绑定参数的 SQL 投影。
    #[must_use]
    pub fn select_raw(mut self, sql: &str, bindings: Vec<Value>) -> Self {
        self.query = self.query.select_raw(sql, bindings);
        self
    }

    /// 为模型查询追加带别名的标量子查询投影。
    pub fn select_sub(
        mut self,
        query: &mut query::Builder<'_>,
        alias: &str,
    ) -> DatabaseResult<Self> {
        self.query = self.query.select_sub(query, alias)?;
        Ok(self)
    }

    /// 为模型查询追加带别名的表达式。
    pub fn select_expression(
        mut self,
        expression: query::Expression,
        alias: &str,
    ) -> DatabaseResult<Self> {
        self.query = self.query.select_expression(expression, alias)?;
        Ok(self)
    }

    /// 设置 MySQL 模型查询的只读 SELECT 超时。
    pub fn timeout(mut self, seconds: Option<u32>) -> DatabaseResult<Self> {
        self.query = self.query.timeout(seconds)?;
        Ok(self)
    }

    /// 对模型查询的投影去重。
    #[must_use]
    pub fn distinct(mut self) -> Self {
        self.query = self.query.distinct();
        self
    }

    /// 指定聚合去重列及 PostgreSQL 的 DISTINCT ON 列。
    #[must_use]
    pub fn distinct_columns(
        mut self,
        columns: impl IntoIterator<Item = impl Into<query::Column>>,
    ) -> Self {
        self.query = self.query.distinct_columns(columns);
        self
    }

    pub fn select_vector_distance(
        mut self,
        column: impl Into<query::Column>,
        vector: &[f64],
        alias: Option<&str>,
    ) -> DatabaseResult<Self> {
        self.query = self.query.select_vector_distance(column, vector, alias)?;
        Ok(self)
    }

    pub async fn select_vector_distance_text(
        mut self,
        column: impl Into<query::Column> + Send,
        text: &str,
        alias: Option<&str>,
    ) -> DatabaseResult<Self> {
        self.query = self
            .query
            .select_vector_distance_text(column, text, alias)
            .await?;
        Ok(self)
    }

    /// Applies attribute casts to models retrieved or created by this query.
    #[must_use]
    pub fn with_casts(
        mut self,
        casts: impl IntoIterator<Item = (impl Into<String>, AttributeCast)>,
    ) -> Self {
        self.casts.merge(casts);
        self
    }

    pub(super) fn select_relation_columns<Kind>(
        mut self,
        columns: impl query::IntoSelections<Kind>,
    ) -> Self {
        self.query = self.query.select(columns);
        self.existence_attributes.clear();
        self
    }

    /// 按列比较追加内连接。
    #[must_use]
    pub fn join(
        mut self,
        source: impl Into<query::Source>,
        on: impl Into<query::Conditions>,
    ) -> Self {
        self.query = self.query.join(source, on);
        self
    }

    #[must_use]
    pub fn join_columns(mut self, table: &str, column: &str, operator: &str, other: &str) -> Self {
        self.query = self.query.join_columns(table, column, operator, other);
        self
    }

    /// 通过闭包配置内连接条件。
    #[must_use]
    pub fn join_with(
        mut self,
        table: &str,
        configure: impl FnOnce(query::JoinClause) -> query::JoinClause,
    ) -> Self {
        self.query = self.query.join_with(table, configure);
        self
    }

    /// 按列与绑定值的比较追加内连接。
    #[must_use]
    pub fn join_where(
        mut self,
        table: &str,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> Self {
        self.query = self.query.join_where(table, column, operator, value);
        self
    }

    /// 追加具名子查询的内连接。
    pub fn join_sub(
        mut self,
        query: &mut query::Builder<'_>,
        alias: &str,
        configure: impl FnOnce(query::JoinClause) -> query::JoinClause,
    ) -> DatabaseResult<Self> {
        self.query = self.query.join_sub(query, alias, configure)?;
        Ok(self)
    }

    /// 按列比较追加左连接。
    #[must_use]
    pub fn left_join(
        mut self,
        source: impl Into<query::Source>,
        on: impl Into<query::Conditions>,
    ) -> Self {
        self.query = self.query.left_join(source, on);
        self
    }

    #[must_use]
    pub fn left_join_columns(
        mut self,
        table: &str,
        column: &str,
        operator: &str,
        other: &str,
    ) -> Self {
        self.query = self.query.left_join_columns(table, column, operator, other);
        self
    }

    /// 通过闭包配置左连接条件。
    #[must_use]
    pub fn left_join_with(
        mut self,
        table: &str,
        configure: impl FnOnce(query::JoinClause) -> query::JoinClause,
    ) -> Self {
        self.query = self.query.left_join_with(table, configure);
        self
    }

    /// 按列与绑定值的比较追加左连接。
    #[must_use]
    pub fn left_join_where(
        mut self,
        table: &str,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> Self {
        self.query = self.query.left_join_where(table, column, operator, value);
        self
    }

    /// 追加具名子查询的左连接。
    pub fn left_join_sub(
        mut self,
        query: &mut query::Builder<'_>,
        alias: &str,
        configure: impl FnOnce(query::JoinClause) -> query::JoinClause,
    ) -> DatabaseResult<Self> {
        self.query = self.query.left_join_sub(query, alias, configure)?;
        Ok(self)
    }

    /// 按列比较追加右连接。
    #[must_use]
    pub fn right_join(
        mut self,
        source: impl Into<query::Source>,
        on: impl Into<query::Conditions>,
    ) -> Self {
        self.query = self.query.right_join(source, on);
        self
    }

    #[must_use]
    pub fn right_join_columns(
        mut self,
        table: &str,
        column: &str,
        operator: &str,
        other: &str,
    ) -> Self {
        self.query = self
            .query
            .right_join_columns(table, column, operator, other);
        self
    }

    /// 通过闭包配置右连接条件。
    #[must_use]
    pub fn right_join_with(
        mut self,
        table: &str,
        configure: impl FnOnce(query::JoinClause) -> query::JoinClause,
    ) -> Self {
        self.query = self.query.right_join_with(table, configure);
        self
    }

    /// 按列与绑定值的比较追加右连接。
    #[must_use]
    pub fn right_join_where(
        mut self,
        table: &str,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> Self {
        self.query = self.query.right_join_where(table, column, operator, value);
        self
    }

    /// 追加具名子查询的右连接。
    pub fn right_join_sub(
        mut self,
        query: &mut query::Builder<'_>,
        alias: &str,
        configure: impl FnOnce(query::JoinClause) -> query::JoinClause,
    ) -> DatabaseResult<Self> {
        self.query = self.query.right_join_sub(query, alias, configure)?;
        Ok(self)
    }

    /// 追加交叉连接。
    #[must_use]
    pub fn cross_join(mut self, source: impl Into<query::Source>) -> Self {
        self.query = self.query.cross_join(source);
        self
    }

    /// 追加具名子查询的交叉连接。
    pub fn cross_join_sub(
        mut self,
        query: &mut query::Builder<'_>,
        alias: &str,
    ) -> DatabaseResult<Self> {
        self.query = self.query.cross_join_sub(query, alias)?;
        Ok(self)
    }

    /// 追加可引用外层列的子查询内连接。
    pub fn join_lateral(
        mut self,
        query: &mut query::Builder<'_>,
        alias: &str,
    ) -> DatabaseResult<Self> {
        self.query = self.query.join_lateral(query, alias)?;
        Ok(self)
    }

    /// 追加可引用外层列的子查询左连接。
    pub fn left_join_lateral(
        mut self,
        query: &mut query::Builder<'_>,
        alias: &str,
    ) -> DatabaseResult<Self> {
        self.query = self.query.left_join_lateral(query, alias)?;
        Ok(self)
    }

    /// 在 MySQL 中按列比较追加 STRAIGHT_JOIN。
    #[must_use]
    pub fn straight_join(mut self, table: &str, column: &str, operator: &str, other: &str) -> Self {
        self.query = self.query.straight_join(table, column, operator, other);
        self
    }

    /// 在 MySQL 中用带绑定参数的比较追加 STRAIGHT_JOIN。
    #[must_use]
    pub fn straight_join_where(
        mut self,
        table: &str,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> Self {
        self.query = self
            .query
            .straight_join_where(table, column, operator, value);
        self
    }

    /// 通过闭包配置 MySQL STRAIGHT_JOIN 条件。
    #[must_use]
    pub fn straight_join_with(
        mut self,
        table: &str,
        configure: impl FnOnce(query::JoinClause) -> query::JoinClause,
    ) -> Self {
        self.query = self.query.straight_join_with(table, configure);
        self
    }

    /// 在 MySQL 中用 STRAIGHT_JOIN 联接具名子查询。
    pub fn straight_join_sub(
        mut self,
        query: &mut query::Builder<'_>,
        alias: &str,
        configure: impl FnOnce(query::JoinClause) -> query::JoinClause,
    ) -> DatabaseResult<Self> {
        self.query = self.query.straight_join_sub(query, alias, configure)?;
        Ok(self)
    }

    /// 按列或查询表达式分组。
    #[must_use]
    pub fn group_by(mut self, columns: impl IntoIterator<Item = impl Into<query::Column>>) -> Self {
        self.query = self.query.group_by(columns);
        self
    }

    /// 按带绑定参数的 SQL 表达式分组。
    #[must_use]
    pub fn group_by_raw(mut self, sql: &str, bindings: Vec<Value>) -> Self {
        self.query = self.query.group_by_raw(sql, bindings);
        self
    }

    /// 将聚合表达式和组合谓词追加到 HAVING。
    #[must_use]
    pub fn having(mut self, condition: impl query::IntoCondition) -> Self {
        self.query = self.query.having(condition);
        self
    }

    /// 按列名、比较运算符和值追加 HAVING 条件。
    #[must_use]
    pub fn having_column(mut self, column: &str, operator: &str, value: impl Into<Value>) -> Self {
        self.query = self.query.having_column(column, operator, value);
        self
    }

    /// 用 OR 追加分组过滤条件。
    #[must_use]
    pub fn or_having(mut self, column: &str, operator: &str, value: impl Into<Value>) -> Self {
        self.query = self.query.or_having(column, operator, value);
        self
    }

    /// 追加分组范围条件。
    #[must_use]
    pub fn having_between(mut self, column: &str, bounds: [Value; 2]) -> Self {
        self.query = self.query.having_between(column, bounds);
        self
    }

    /// 追加分组范围条件。
    #[must_use]
    pub fn having_not_between(mut self, column: &str, bounds: [Value; 2]) -> Self {
        self.query = self.query.having_not_between(column, bounds);
        self
    }

    /// 追加分组范围条件。
    #[must_use]
    pub fn or_having_between(mut self, column: &str, bounds: [Value; 2]) -> Self {
        self.query = self.query.or_having_between(column, bounds);
        self
    }

    /// 追加分组范围条件。
    #[must_use]
    pub fn or_having_not_between(mut self, column: &str, bounds: [Value; 2]) -> Self {
        self.query = self.query.or_having_not_between(column, bounds);
        self
    }

    /// 追加分组空值条件。
    #[must_use]
    pub fn having_null(mut self, columns: &[&str]) -> Self {
        self.query = self.query.having_null(columns);
        self
    }

    /// 追加分组空值条件。
    #[must_use]
    pub fn having_not_null(mut self, columns: &[&str]) -> Self {
        self.query = self.query.having_not_null(columns);
        self
    }

    /// 追加分组空值条件。
    #[must_use]
    pub fn or_having_null(mut self, columns: &[&str]) -> Self {
        self.query = self.query.or_having_null(columns);
        self
    }

    /// 追加分组空值条件。
    #[must_use]
    pub fn or_having_not_null(mut self, columns: &[&str]) -> Self {
        self.query = self.query.or_having_not_null(columns);
        self
    }

    /// 追加一组带括号的分组过滤条件。
    #[must_use]
    pub fn having_nested(
        mut self,
        configure: impl FnOnce(query::Builder<'static>) -> query::Builder<'static>,
    ) -> Self {
        self.query = self.query.having_nested(configure);
        self
    }

    /// 追加一组带括号的分组过滤条件。
    #[must_use]
    pub fn or_having_nested(
        mut self,
        configure: impl FnOnce(query::Builder<'static>) -> query::Builder<'static>,
    ) -> Self {
        self.query = self.query.or_having_nested(configure);
        self
    }

    /// 加入已构造查询的 HAVING 条件组。
    #[must_use]
    pub fn add_nested_having_query(mut self, query: query::Builder<'_>, or: bool) -> Self {
        self.query = self.query.add_nested_having_query(query, or);
        self
    }

    /// 追加带绑定参数的 SQL 分组过滤条件。
    #[must_use]
    pub fn having_raw(mut self, sql: &str, bindings: Vec<Value>) -> Self {
        self.query = self.query.having_raw(sql, bindings);
        self
    }

    /// 追加带绑定参数的 SQL 分组过滤条件。
    #[must_use]
    pub fn or_having_raw(mut self, sql: &str, bindings: Vec<Value>) -> Self {
        self.query = self.query.or_having_raw(sql, bindings);
        self
    }

    #[must_use]
    pub fn order_by(mut self, order: impl Into<query::Order>) -> Self {
        self.query = self.query.order_by(order);
        self
    }

    /// 按列或表达式排序，方向由调用方提供。
    #[must_use]
    pub fn order_by_column(mut self, column: impl Into<query::Column>, direction: &str) -> Self {
        self.query = self.query.order_by_column(column, direction);
        self
    }

    /// 按指定列降序排列模型。
    #[must_use]
    pub fn order_by_desc(mut self, column: &str) -> Self {
        self.query = self.query.order_by_desc(column);
        self
    }

    /// 追加带参数的 SQL 排序表达式。
    #[must_use]
    pub fn order_by_raw(mut self, sql: &str, bindings: Vec<Value>) -> Self {
        self.query = self.query.order_by_raw(sql, bindings);
        self
    }

    /// 按标量子查询的结果排列模型。
    pub fn order_by_sub(
        mut self,
        query: &mut query::Builder<'_>,
        direction: &str,
    ) -> DatabaseResult<Self> {
        self.query = self.query.order_by_sub(query, direction)?;
        Ok(self)
    }

    /// 追加当前数据库的随机排序。
    #[must_use]
    pub fn in_random_order(mut self, seed: Option<i64>) -> Self {
        self.query = self.query.in_random_order(seed);
        self
    }

    /// 按创建时间降序排列，也可指定列或表达式。
    #[must_use]
    pub fn latest(self, column: impl super::OrderColumn<M>) -> Self {
        self.order_by_timestamp(column.into_order_column(), "desc")
    }

    /// 按创建时间升序排列，也可指定列或表达式。
    #[must_use]
    pub fn oldest(self, column: impl super::OrderColumn<M>) -> Self {
        self.order_by_timestamp(column.into_order_column(), "asc")
    }

    fn order_by_timestamp(mut self, column: Option<query::Column>, direction: &str) -> Self {
        let column = column.unwrap_or_else(|| {
            let created = M::metadata().created_at.unwrap_or("created_at");
            if self.query.qualifies_default_timestamp() {
                query::Column::Identifier(self.qualify_column(created))
            } else {
                created.into()
            }
        });
        self.query = self.query.order_by_column(column, direction);
        self
    }

    /// 按给出的值顺序排列模型。
    #[must_use]
    pub fn in_order_of<V>(
        mut self,
        column: impl query::InOrderOfColumn<V>,
        values: impl IntoIterator<Item = V>,
    ) -> Self {
        self.query = self.query.in_order_of(column, values);
        self
    }

    /// 清除当前模型查询的所有排序。
    #[must_use]
    pub fn unordered(mut self) -> Self {
        self.query = self.query.unordered();
        self
    }

    #[must_use]
    pub fn reorder(self) -> Self {
        self.unordered()
    }

    /// 清除已有排序并按指定列降序排列。
    #[must_use]
    pub fn reorder_desc(mut self, column: &str) -> Self {
        self.query = self.query.reorder_desc(column);
        self
    }

    pub fn order_by_vector_distance(
        mut self,
        column: impl Into<query::Column>,
        vector: &[f64],
    ) -> DatabaseResult<Self> {
        self.query = self.query.order_by_vector_distance(column, vector)?;
        Ok(self)
    }

    pub async fn order_by_vector_distance_text(
        mut self,
        column: impl Into<query::Column> + Send,
        text: &str,
    ) -> DatabaseResult<Self> {
        self.query = self
            .query
            .order_by_vector_distance_text(column, text)
            .await?;
        Ok(self)
    }

    /// 按指定全文检索配置计算相关度并应用降序排序。
    pub fn order_by_full_text(
        mut self,
        columns: Vec<String>,
        term: String,
        options: query::FullTextOptions,
    ) -> Self {
        self.query = self.query.order_by_full_text(columns, term, options);
        self
    }

    #[must_use]
    pub fn limit(mut self, limit: u64) -> Self {
        self.query = self.query.limit(limit);
        self
    }

    /// 限制返回的模型数量。
    #[must_use]
    pub fn take(self, rows: u64) -> Self {
        self.limit(rows)
    }

    /// 返回底层查询当前的行数上限。
    pub fn get_limit(&self) -> Option<u64> {
        self.query.get_limit()
    }

    #[must_use]
    pub fn offset(mut self, offset: u64) -> Self {
        self.query = self.query.offset(offset);
        self
    }

    /// 跳过指定数量的模型。
    #[must_use]
    pub fn skip(self, rows: u64) -> Self {
        self.offset(rows)
    }

    /// 按页码设置偏移量和行数上限。
    #[must_use]
    pub fn for_page(mut self, page: u64, per_page: u64) -> Self {
        self.query = self.query.for_page(page, per_page);
        self
    }

    /// 按指定列降序读取边界值之前的一页。
    #[must_use]
    pub fn for_page_before_id(
        mut self,
        per_page: u64,
        last_id: Option<Value>,
        column: &str,
    ) -> Self {
        self.query = self.query.for_page_before_id(per_page, last_id, column);
        self
    }

    /// 按指定列升序读取边界值之后的一页。
    #[must_use]
    pub fn for_page_after_id(
        mut self,
        per_page: u64,
        last_id: Option<Value>,
        column: &str,
    ) -> Self {
        self.query = self.query.for_page_after_id(per_page, last_id, column);
        self
    }

    /// 限制分区列的每个值所对应的模型数量。
    #[must_use]
    pub fn group_limit(mut self, limit: u64, column: &str) -> Self {
        self.query = self.query.group_limit(limit, column);
        self
    }

    /// 返回底层查询当前的偏移量。
    pub fn get_offset(&self) -> Option<u64> {
        self.query.get_offset()
    }

    /// 合并指定查询的结果并去重。
    pub fn union(mut self, query: &mut query::Builder<'_>) -> DatabaseResult<Self> {
        self.query = self.query.union(query)?;
        Ok(self)
    }

    /// 合并指定查询的结果并保留重复行。
    pub fn union_all(mut self, query: &mut query::Builder<'_>) -> DatabaseResult<Self> {
        self.query = self.query.union_all(query)?;
        Ok(self)
    }

    /// 在同一连接上配置并追加联合查询分支。
    pub fn union_with(
        mut self,
        configure: impl FnOnce(query::Builder<'static>) -> query::Builder<'static>,
        all: bool,
    ) -> DatabaseResult<Self> {
        self.query = self.query.union_with(configure, all)?;
        Ok(self)
    }

    pub fn with_scope(&mut self, scope: &dyn Scope<M>) -> DatabaseResult<&mut Self> {
        self.apply_local_scope(|query| scope.apply(query))
    }

    /// 检查查询模型是否声明了指定的局部作用域。
    pub fn has_named_scope(&self, name: &str) -> bool {
        M::has_named_scope(name)
    }

    /// 按给定顺序调用模型声明的局部作用域。
    pub fn scopes(mut self, scopes: &[(&str, &[Value])]) -> DatabaseResult<Self> {
        for &(name, values) in scopes {
            self.apply_local_scope(|query| M::call_named_scope(query, name, values))?;
        }
        Ok(self)
    }

    fn apply_local_scope(
        &mut self,
        apply: impl FnOnce(&mut Builder<'connection, M>) -> DatabaseResult<()>,
    ) -> DatabaseResult<&mut Self> {
        let previous = mem::take(&mut self.predicates);
        if let Err(error) = self.with_model_builder(apply) {
            self.predicates = previous;
            return Err(error);
        }
        let scope = mem::take(&mut self.predicates);
        self.predicates = previous.append_local_scope(scope);
        Ok(self)
    }

    /// 注册或替换本查询的具名全局作用域，并执行其装配钩子。
    pub fn with_global_scope(
        mut self,
        identifier: impl Into<String>,
        scope: impl Scope<M> + 'static,
    ) -> DatabaseResult<Self> {
        let scope: std::sync::Arc<dyn Scope<M>> = std::sync::Arc::new(scope);
        self.scopes.insert(
            identifier.into(),
            super::scope::ScopeEntry::Owned(scope.clone()),
        );
        self.with_model_builder(|builder| scope.extend(builder))?;
        Ok(self)
    }

    #[must_use]
    pub fn without_global_scopes_except(mut self, scopes: &[&str]) -> Self {
        let removed: Vec<_> = self
            .scopes
            .keys()
            .filter(|name| !scopes.contains(&name.as_str()))
            .cloned()
            .collect();
        for name in removed {
            self = self.without_global_scope(&name);
        }
        self
    }

    pub fn removed_scopes(&self) -> &[String] {
        &self.removed_scopes
    }

    /// 取得当前底层查询的所有权，不自动应用尚未执行的全局作用域。
    pub fn get_query(self) -> query::Builder<'connection> {
        let model_table = M::metadata().table;
        let alias = (self.table_name() != model_table).then(|| self.table_name().to_owned());
        let query = Self::default_model_columns(self.query.where_nested(|_| self.predicates));
        match alias {
            Some(alias) => query.requalify_model_columns(model_table, &alias),
            None => query,
        }
    }

    pub(super) fn has_search_filters(&self) -> bool {
        !self.predicates.is_empty() || self.query.has_predicates()
    }

    pub fn set_query(mut self, mut query: query::Builder<'connection>) -> DatabaseResult<Self> {
        query.bind_connection()?;
        self.predicates = query.take_predicates();
        self.query = query;
        Ok(self)
    }

    pub fn get_eager_loads(&self) -> &EagerLoads<M> {
        &self.eager_load
    }

    #[must_use]
    pub fn set_eager_loads(mut self, eager_loads: EagerLoads<M>) -> Self {
        self.eager_load = eager_loads;
        self
    }

    #[must_use]
    pub fn without_global_scope(mut self, name: &str) -> Self {
        self.scopes.shift_remove(name);
        self.removed_scopes.push(name.into());
        self
    }

    #[must_use]
    pub fn without_global_scopes(mut self) -> Self {
        let names: Vec<_> = self.scopes.keys().cloned().collect();
        for name in names {
            self = self.without_global_scope(&name);
        }
        self
    }

    #[must_use]
    pub fn with_trashed(mut self) -> Self {
        self.trashed = Trashed::Include;
        self.without_global_scope(std::any::type_name::<super::SoftDeletingScope>())
    }

    #[must_use]
    pub fn without_trashed(mut self) -> Self {
        self = self.with_trashed();
        self.trashed = Trashed::Without;
        if let Some(column) = M::metadata().deleted_at {
            self.where_null(&self.qualify_query_column(column));
        }
        self
    }

    #[must_use]
    pub fn only_trashed(mut self) -> Self {
        self = self.with_trashed();
        self.trashed = Trashed::Only;
        // 不支持软删除的模型仍在执行时显式报错。
        if let Some(column) = M::metadata().deleted_at {
            let column = self.qualify_query_column(column);
            self.predicates = mem::take(&mut self.predicates).where_not_null(&column);
        }
        self
    }
}

impl<M: Model, Mode: 'static> Builder<'static, M, Mode> {
    pub(super) fn enable_default_counts(mut self) -> Self {
        self.default_counts = true;
        self
    }

    pub(super) fn apply_default_counts(mut self) -> DatabaseResult<Self> {
        if mem::take(&mut self.default_counts) {
            return M::with_default_counts(self.into_builder()).map(Builder::with_mode);
        }
        Ok(self)
    }

    /// 应用当前作用域并移交查询所有权；保留注册项，重复调用会再次应用。
    pub fn apply_scopes(mut self) -> DatabaseResult<Self> {
        let scopes = self.scopes.clone();
        if !scopes.is_empty() {
            self.run_on_clone_callbacks()?;
        }
        let mut conditions = mem::take(&mut self.predicates);
        if !scopes.is_empty() {
            self.query = self.query.group_predicates();
            conditions = query::Conditions::default().where_nested(|_| conditions);
            for (name, scope) in *scopes {
                if self.scopes.contains_key(&name) {
                    self.with_model_builder(|builder| scope.get().apply(builder))?;
                    conditions = conditions.where_nested(|_| mem::take(&mut self.predicates));
                }
            }
        }
        self.predicates = conditions;
        if matches!(self.trashed, Trashed::Only) && M::metadata().deleted_at.is_none() {
            return Err(soft_deletes::unsupported());
        }
        Ok(self)
    }

    /// 应用默认关联计数和全局作用域，交给底层查询构造器执行。
    pub fn to_base(self) -> DatabaseResult<query::Builder<'static>> {
        self.apply_default_counts()?
            .apply_scopes()
            .map(Self::get_query)
    }

    /// 应用模型作用域并将 SELECT 转换为可读取原生行的查询。
    #[track_caller]
    pub fn into_query(self) -> crate::database::Query<'static> {
        match self.to_base() {
            Ok(query) => query.into_query(),
            Err(error) => crate::database::Query::failed(error),
        }
    }

    /// 应用模型作用域并投影一列或一个聚合表达式，可将查询作为子查询使用。
    pub fn select_column(
        self,
        column: impl Into<query::Column>,
    ) -> DatabaseResult<query::Builder<'static>> {
        Ok(self.apply_scopes()?.select([column]).get_query())
    }

    fn into_union_branch(self) -> query::Builder<'static> {
        let column = format!("{}.*", self.table_name());
        self.get_query().select_default(&column)
    }

    pub fn get_connection(self) -> DatabaseResult<Connection> {
        self.to_base()?.get_connection()
    }

    pub fn get_grammar(self) -> DatabaseResult<query::grammars::Grammar> {
        self.to_base()?.get_grammar()
    }

    pub fn raw(self, sql: impl Into<String>) -> DatabaseResult<query::Expression> {
        Ok(self.to_base()?.raw(sql))
    }

    /// 通过底层查询批量插入记录。
    #[track_caller]
    pub fn insert(self, rows: &[query::Record]) -> impl Future<Output = DatabaseResult<bool>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?.insert(rows).await
        })
    }

    #[track_caller]
    pub fn insert_get_id(
        self,
        values: query::Record,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        self.insert_get_id_for(values, "id")
    }

    #[track_caller]
    pub fn insert_get_id_for(
        self,
        values: query::Record,
        key: &str,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?.insert_get_id_for(values, key).await
        })
    }

    #[track_caller]
    pub fn insert_or_ignore(
        self,
        rows: &[query::Record],
    ) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?.insert_or_ignore(rows).await
        })
    }

    #[track_caller]
    pub fn insert_or_ignore_returning(
        self,
        rows: &[query::Record],
        returning: &[&str],
        unique_by: Option<&[&str]>,
    ) -> impl Future<Output = DatabaseResult<Vec<Row>>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?
                .insert_or_ignore_returning(rows, returning, unique_by)
                .await
        })
    }

    #[track_caller]
    pub fn insert_using(
        self,
        columns: &[&str],
        source: &mut query::Builder<'_>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?.insert_using_mut(columns, source).await
        })
    }

    #[track_caller]
    pub fn insert_or_ignore_using(
        self,
        columns: &[&str],
        source: &mut query::Builder<'_>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?
                .insert_or_ignore_using(columns, source)
                .await
        })
    }

    /// 编译应用全局作用域后的 SQL 模板。
    pub fn to_sql(&self) -> DatabaseResult<query::Sql> {
        self.snapshot_connection_query()?.to_base()?.to_sql()
    }

    /// 渲染应用全局作用域后的 SQL 及其参数。
    pub fn to_raw_sql(self) -> DatabaseResult<String> {
        self.to_base()?.to_raw_sql()
    }

    pub fn get_bindings(self) -> DatabaseResult<Vec<Value>> {
        self.to_base()?.get_bindings()
    }

    pub fn get_raw_bindings(self) -> DatabaseResult<IndexMap<&'static str, Vec<Value>>> {
        self.to_base()?.get_raw_bindings()
    }

    /// 返回应用全局作用域后生成的数据库执行计划。
    #[track_caller]
    pub fn explain(self) -> impl Future<Output = DatabaseResult<Vec<Row>>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?.explain().await
        })
    }

    /// 输出 SQL 模板和绑定值，返回已应用作用域的底层查询。
    pub fn dump(self) -> DatabaseResult<query::Builder<'static>> {
        self.dump_to(std::io::stdout().lock(), &[])
    }

    pub fn dump_to(
        self,
        output: impl std::io::Write,
        context: &[&dyn std::fmt::Debug],
    ) -> DatabaseResult<query::Builder<'static>> {
        let mut query = self.to_base()?;
        query.dump_to(output, context)?;
        Ok(query)
    }

    /// 输出已嵌入绑定值的 SQL，返回已应用作用域的底层查询。
    pub fn dump_raw_sql(self) -> DatabaseResult<query::Builder<'static>> {
        self.dump_raw_sql_to(std::io::stdout().lock())
    }

    pub fn dump_raw_sql_to(
        self,
        output: impl std::io::Write,
    ) -> DatabaseResult<query::Builder<'static>> {
        let mut query = self.to_base()?;
        query.dump_raw_sql_to(output)?;
        Ok(query)
    }

    pub fn dd(self) -> DatabaseResult<std::convert::Infallible> {
        self.to_base()?.dd()
    }

    pub fn dd_raw_sql(self) -> DatabaseResult<std::convert::Infallible> {
        self.to_base()?.dd_raw_sql()
    }

    #[track_caller]
    pub fn raw_value(
        self,
        expression: &str,
        bindings: Vec<Value>,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?.raw_value(expression, bindings).await
        })
    }

    #[track_caller]
    pub fn implode(self, column: &str, glue: &str) -> impl Future<Output = DatabaseResult<String>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?.implode(column, glue).await
        })
    }

    #[track_caller]
    pub fn get_count_for_pagination(
        self,
        column: impl Into<query::Column>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        self.get_count_for_pagination_columns([column.into()])
    }

    #[track_caller]
    pub fn get_count_for_pagination_columns(
        self,
        columns: impl IntoIterator<Item = impl Into<query::Column>>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        let columns: Vec<_> = columns.into_iter().map(Into::into).collect();
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?
                .get_count_for_pagination_columns(columns)
                .await
        })
    }

    #[track_caller]
    pub fn exists(&self) -> impl Future<Output = DatabaseResult<bool>> + use<M, Mode> {
        let query = self.snapshot_connection_query();
        with_query_caller(std::panic::Location::caller(), async move {
            query?.to_base()?.exists().await
        })
    }

    #[track_caller]
    pub fn doesnt_exist(&self) -> impl Future<Output = DatabaseResult<bool>> + use<M, Mode> {
        let exists = self.exists();
        with_query_caller(std::panic::Location::caller(), async move {
            exists.await.map(|found| !found)
        })
    }

    #[track_caller]
    pub fn exists_or<T, Fut>(
        self,
        callback: impl FnOnce() -> Fut,
    ) -> impl Future<Output = DatabaseResult<query::ExistsOr<T>>>
    where
        Fut: Future<Output = DatabaseResult<T>>,
    {
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?.exists_or(callback).await
        })
    }

    #[track_caller]
    pub fn doesnt_exist_or<T, Fut>(
        self,
        callback: impl FnOnce() -> Fut,
    ) -> impl Future<Output = DatabaseResult<query::ExistsOr<T>>>
    where
        Fut: Future<Output = DatabaseResult<T>>,
    {
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?.doesnt_exist_or(callback).await
        })
    }

    /// 统计指定列的非空值，`*` 统计匹配的记录。
    #[track_caller]
    pub fn count_column(self, column: &str) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?.count_column(column).await
        })
    }

    /// 统计模型查询返回的行，包括分组、去重和分页的效果。
    #[track_caller]
    pub fn count_rows(&self) -> impl Future<Output = DatabaseResult<u64>> + use<M, Mode> {
        let query = self.aggregate_base();
        with_query_caller(std::panic::Location::caller(), async move {
            query?.count().await
        })
    }

    fn aggregate_base(&self) -> DatabaseResult<query::Builder<'static>> {
        let scoped = self
            .snapshot_connection_query()?
            .apply_default_counts()?
            .apply_scopes()?;
        let table = scoped.table_name().to_owned();
        Ok(scoped.get_query().include_distinct_model(&table))
    }

    /// 读取最小值，没有非空输入时返回 `None`。
    #[track_caller]
    pub fn min<T: QueryDecode + Send + 'static>(
        &self,
        column: impl Into<query::Column>,
    ) -> DatabaseFuture<'static, DatabaseResult<Option<T>>> {
        match self.aggregate_base() {
            Ok(query) => query.min(column),
            Err(error) => Box::pin(async move { Err(error) }),
        }
    }

    /// 读取最大值，没有非空输入时返回 `None`。
    #[track_caller]
    pub fn max<T: QueryDecode + Send + 'static>(
        &self,
        column: impl Into<query::Column>,
    ) -> DatabaseFuture<'static, DatabaseResult<Option<T>>> {
        match self.aggregate_base() {
            Ok(query) => query.max(column),
            Err(error) => Box::pin(async move { Err(error) }),
        }
    }

    /// 求和，没有非空输入时返回 `None`。
    #[track_caller]
    pub fn sum<T: QueryDecode + Send + 'static>(
        &self,
        column: impl Into<query::Column>,
    ) -> DatabaseFuture<'static, DatabaseResult<Option<T>>> {
        match self.aggregate_base() {
            Ok(query) => query.sum(column),
            Err(error) => Box::pin(async move { Err(error) }),
        }
    }

    /// 读取浮点平均值，没有非空输入时返回 `None`。
    #[track_caller]
    pub fn avg(
        &self,
        column: impl Into<query::Column>,
    ) -> DatabaseFuture<'static, DatabaseResult<Option<f64>>> {
        match self.aggregate_base() {
            Ok(query) => query.avg(column),
            Err(error) => Box::pin(async move { Err(error) }),
        }
    }

    #[track_caller]
    pub fn min_untyped(self, column: &str) -> impl Future<Output = DatabaseResult<Value>> {
        self.aggregate("min", column)
    }

    #[track_caller]
    pub fn max_untyped(self, column: &str) -> impl Future<Output = DatabaseResult<Value>> {
        self.aggregate("max", column)
    }

    #[track_caller]
    pub fn sum_untyped(self, column: &str) -> impl Future<Output = DatabaseResult<Value>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?.sum_untyped(column).await
        })
    }

    #[track_caller]
    pub fn avg_untyped(self, column: &str) -> impl Future<Output = DatabaseResult<Value>> {
        self.aggregate("avg", column)
    }

    #[track_caller]
    pub fn average(self, column: &str) -> impl Future<Output = DatabaseResult<Value>> {
        self.avg_untyped(column)
    }

    /// 在应用全局作用域后执行数据库聚合。
    #[track_caller]
    pub fn aggregate(
        self,
        function: &str,
        column: impl Into<query::Column>,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        self.aggregate_columns(function, [column.into()])
    }

    #[track_caller]
    pub fn aggregate_columns(
        self,
        function: &str,
        columns: impl IntoIterator<Item = impl Into<query::Column>>,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        let columns: Vec<_> = columns.into_iter().map(Into::into).collect();
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?.aggregate_columns(function, columns).await
        })
    }

    #[track_caller]
    pub fn numeric_aggregate(
        self,
        function: &str,
        column: impl Into<query::Column>,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        self.numeric_aggregate_columns(function, [column.into()])
    }

    #[track_caller]
    pub fn numeric_aggregate_columns(
        self,
        function: &str,
        columns: impl IntoIterator<Item = impl Into<query::Column>>,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        let columns: Vec<_> = columns.into_iter().map(Into::into).collect();
        with_query_caller(std::panic::Location::caller(), async move {
            self.to_base()?
                .numeric_aggregate_columns(function, columns)
                .await
        })
    }

    pub(super) fn scoped(self) -> DatabaseResult<(query::Builder<'static>, Connection)> {
        let mut query = self.apply_scopes()?;
        let connection = query.bind_source_connection()?;
        Ok((query.get_query(), connection))
    }

    pub(super) fn require_relation_scope(
        mut self,
        configure: impl FnOnce(Self) -> DatabaseResult<Self>,
    ) -> DatabaseResult<Self> {
        let caller = mem::take(&mut self.predicates);
        let mut scoped = configure(self)?;
        let mut required = mem::replace(&mut scoped.predicates, caller);
        required.qualify_relation_columns(Some(M::metadata().table), scoped.table_name());
        scoped.query = scoped.query.where_nested(|_| required);
        Ok(scoped)
    }

    #[cfg(feature = "sanctum")]
    pub(crate) fn require_relation_conditions(
        mut self,
        configure: impl FnOnce(query::Conditions) -> query::Conditions,
    ) -> Self {
        self.query = self.query.where_nested(configure);
        self
    }

    #[cfg(feature = "sanctum")]
    pub(crate) fn require_mysql_morph_alias(self, alias: &str, driver: &str) -> Self {
        if !matches!(driver, "mysql" | "mariadb") {
            return self;
        }
        self.require_relation_conditions(|conditions| {
            conditions.where_raw("BINARY tokenable_type = BINARY ?", vec![alias.into()])
        })
    }

    pub(crate) fn require_relation_value(mut self, column: &str, value: impl Into<Value>) -> Self {
        self.query = self.query.r#where(column, "=", value);
        self
    }

    pub(super) fn relation_candidate(&self, alias: &str) -> Self {
        self.unconstrained_relation_query().alias_relation(alias)
    }

    pub(super) fn unconstrained_relation_query(&self) -> Self {
        let mut candidate = Self::for_query(self.query.for_table(M::metadata().table));
        candidate.removed_scopes.clone_from(&self.removed_scopes);
        candidate.scopes.clone_from(&self.scopes);
        candidate.trashed = self.trashed;
        candidate
    }

    pub(super) fn restrict_relation_attributes(mut self, attributes: &Attributes) -> Self {
        for (column, value) in attributes {
            let column = self.qualify_column(column);
            self.query = if matches!(value, Value::Null) {
                self.query.where_null(&column)
            } else {
                self.query.r#where(&column, "=", value.clone())
            };
        }
        self
    }

    pub(super) fn map_relation_query(
        mut self,
        configure: impl FnOnce(query::Builder<'static>) -> query::Builder<'static>,
    ) -> Self {
        self.query = configure(self.query);
        self
    }

    pub(super) fn try_map_relation_query(
        mut self,
        configure: impl FnOnce(query::Builder<'static>) -> DatabaseResult<query::Builder<'static>>,
    ) -> DatabaseResult<Self> {
        self.query = configure(self.query)?;
        Ok(self)
    }

    pub(super) fn restrict_relation(mut self, column: &str, keys: &[Value]) -> Self {
        // Keep relation keys in the base query so an OR inside a related
        // query constraint cannot admit a different parent's records.
        self.query = self.query.where_in(column, keys.to_vec());
        if keys.len() > 1 {
            self.query = self.query.configure_relation_group_limit(column);
        }
        self
    }

    pub(super) fn take_eager_load(&mut self) -> EagerLoads<M> {
        mem::take(&mut self.eager_load)
    }

    pub(super) fn for_pivot(
        mut self,
        pivot: super::relations::custom_pivot::PivotIdentity,
    ) -> Self {
        self.query = self.query.from(pivot.table);
        self.pivot = Some(pivot);
        self
    }

    /// 使用写连接执行指定锁模式的模型查询。
    #[must_use]
    pub fn lock(mut self, lock: impl Into<query::QueryLock>) -> Self {
        self.query = self.query.lock(lock);
        self
    }

    /// 在调用者事务内锁定读取，SQLite 仍须先取得写锁。
    #[must_use]
    pub fn lock_for_update(self) -> Self {
        self.lock(query::QueryLock::Exclusive)
    }

    /// 在调用者事务内以共享模式锁定读取。
    #[must_use]
    pub fn shared_lock(self) -> Self {
        self.lock(query::QueryLock::Shared)
    }

    pub fn skip_locked(mut self) -> Self {
        self.query = self.query.skip_locked();
        self
    }

    pub fn no_wait(mut self) -> Self {
        self.query = self.query.no_wait();
        self
    }

    pub(super) fn for_persisted_model(mut self, model: &M) -> DatabaseResult<Self> {
        if let Some(identity) = model.state().pivot_identity {
            self = self.for_pivot(identity);
        }
        self.query = super::persistence::scoped_model(model, self.query)?;
        Ok(self)
    }

    pub(super) fn alias_relation(mut self, alias: &str) -> Self {
        self.query = self
            .query
            .from(format!("{} as {alias}", M::metadata().table));
        self
    }

    /// 保留已注册关系存在关联行的模型。
    pub fn has(self, relation: impl IntoHas<M>) -> Self {
        self.filter(relation.__exists(None))
    }

    /// 保留至少有一条关联行满足条件的模型。
    pub fn has_where<R: IntoHas<M, Related: Model>>(
        self,
        relation: R,
        condition: impl Into<query::Conditions>,
    ) -> Self {
        self.filter(relation.__exists(Some(condition.into())))
    }

    pub fn where_has(self, relation: &impl ExistenceRelation<Parent = M>) -> DatabaseResult<Self> {
        self.relation_exists(relation, false, false)
    }

    pub fn or_has(self, relation: &impl ExistenceRelation<Parent = M>) -> DatabaseResult<Self> {
        self.or_where_has(relation)
    }

    pub fn or_where_has(
        self,
        relation: &impl ExistenceRelation<Parent = M>,
    ) -> DatabaseResult<Self> {
        self.relation_exists(relation, true, false)
    }

    fn relation_exists(
        mut self,
        relation: &impl ExistenceRelation<Parent = M>,
        or: bool,
        negated: bool,
    ) -> DatabaseResult<Self> {
        let mut related = relation
            .get_relation_existence_query(&self.bind_source_connection()?, self.table_name())?;
        self.add_where_exists_query(&mut related, or, negated)?;
        Ok(self)
    }

    pub fn has_count(
        mut self,
        relation: &impl ExistenceRelation<Parent = M>,
        operator: &str,
        count: u64,
    ) -> DatabaseResult<Self> {
        if count == 1 {
            match operator {
                ">=" => return self.where_has(relation),
                "<" => return self.where_doesnt_have(relation),
                _ => (),
            }
        }
        let related = relation
            .get_relation_existence_query(&self.bind_source_connection()?, self.table_name())?;
        let mut related = related.select_related_aggregate("count", "*")?;
        let expression = self
            .query
            .related_count_expression(&mut related, operator, count)?;
        self.predicates.raw(false, expression);
        Ok(self)
    }

    pub fn where_doesnt_have(
        self,
        relation: &impl ExistenceRelation<Parent = M>,
    ) -> DatabaseResult<Self> {
        self.relation_exists(relation, false, true)
    }

    /// 保留已注册关系没有关联行的模型。
    pub fn doesnt_have(self, relation: impl IntoHas<M>) -> Self {
        self.filter(relation.__missing(None))
    }

    /// 保留没有任何关联行满足条件的模型。
    pub fn doesnt_have_where<R: IntoHas<M, Related: Model>>(
        self,
        relation: R,
        condition: impl Into<query::Conditions>,
    ) -> Self {
        self.filter(relation.__missing(Some(condition.into())))
    }

    pub fn or_doesnt_have(
        self,
        relation: &impl ExistenceRelation<Parent = M>,
    ) -> DatabaseResult<Self> {
        self.or_where_doesnt_have(relation)
    }

    pub fn or_where_doesnt_have(
        self,
        relation: &impl ExistenceRelation<Parent = M>,
    ) -> DatabaseResult<Self> {
        self.relation_exists(relation, true, true)
    }

    pub fn where_relation(
        self,
        relation: impl ConstrainableRelation<Parent = M>,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        self.where_has(&Self::constrain_relation(
            relation,
            column,
            operator,
            value.into(),
        ))
    }

    pub fn or_where_relation(
        self,
        relation: impl ConstrainableRelation<Parent = M>,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        self.or_where_has(&Self::constrain_relation(
            relation,
            column,
            operator,
            value.into(),
        ))
    }

    pub fn where_doesnt_have_relation(
        self,
        relation: impl ConstrainableRelation<Parent = M>,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        self.where_doesnt_have(&Self::constrain_relation(
            relation,
            column,
            operator,
            value.into(),
        ))
    }

    pub fn or_where_doesnt_have_relation(
        self,
        relation: impl ConstrainableRelation<Parent = M>,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        self.or_where_doesnt_have(&Self::constrain_relation(
            relation,
            column,
            operator,
            value.into(),
        ))
    }

    pub fn with_where_relation(
        self,
        name: impl Into<String>,
        relation: impl ConstrainableRelation<Parent = M>,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        self.with_where_has(
            name,
            Self::constrain_relation(relation, column, operator, value.into()),
        )
    }

    fn constrain_relation<R: ConstrainableRelation<Parent = M>>(
        relation: R,
        column: &str,
        operator: &str,
        value: Value,
    ) -> R {
        let column = column.to_owned();
        let operator = operator.to_owned();
        relation.constrain_query(move |mut query| {
            let column = query.qualify_column(&column);
            let existing = mem::take(&mut query.predicates);
            query.predicates = query::Conditions::default()
                .where_nested(|_| existing)
                .r#where(&column, &operator, value.clone());
            query
        })
    }

    pub fn where_has_morph(self, relation: &MorphTo<M>, aliases: &[&str]) -> DatabaseResult<Self> {
        self.has_morph_count(relation, aliases, ">=", 1)
    }

    /// Filters by the foreign key and the owners' configured owner key.
    pub fn where_belongs_to<R: Model>(
        self,
        relation: &BelongsTo<M, R>,
        owners: &[R],
    ) -> DatabaseResult<Self> {
        self.where_belongs_to_boolean(relation, owners, false)
    }

    pub fn or_where_belongs_to<R: Model>(
        self,
        relation: &BelongsTo<M, R>,
        owners: &[R],
    ) -> DatabaseResult<Self> {
        self.where_belongs_to_boolean(relation, owners, true)
    }

    fn where_belongs_to_boolean<R: Model>(
        mut self,
        relation: &BelongsTo<M, R>,
        owners: &[R],
        or: bool,
    ) -> DatabaseResult<Self> {
        if owners.is_empty() {
            return Err(DatabaseError::InvalidQuery(
                "empty relationship identity list",
            ));
        }
        let (foreign_key, owner_key) = relation.identity_columns();
        let keys = owners
            .iter()
            .map(|model| {
                model
                    .get_attribute(owner_key)
                    .cloned()
                    .unwrap_or(Value::Null)
            })
            .collect();
        let foreign_key = self.qualify_column(foreign_key);
        self.predicates = if or {
            self.predicates.or_where_in(&foreign_key, keys)
        } else {
            self.predicates.where_in(&foreign_key, keys)
        };
        Ok(self)
    }

    /// Filters by related models linked through the intermediate table.
    /// A polymorphic descriptor dereferences to its discriminator-aware relation.
    pub fn where_attached_to<R: Model>(
        self,
        relation: &BelongsToMany<M, R>,
        related: &[R],
    ) -> DatabaseResult<Self> {
        self.where_attached_to_boolean(relation, related, false)
    }

    pub fn or_where_attached_to<R: Model>(
        self,
        relation: &BelongsToMany<M, R>,
        related: &[R],
    ) -> DatabaseResult<Self> {
        self.where_attached_to_boolean(relation, related, true)
    }

    fn where_attached_to_boolean<R: Model>(
        mut self,
        relation: &BelongsToMany<M, R>,
        related: &[R],
        or: bool,
    ) -> DatabaseResult<Self> {
        if related.is_empty() {
            return Err(DatabaseError::InvalidQuery(
                "empty relationship identity list",
            ));
        }
        let keys = related
            .iter()
            .map(|model| model.get_key().cloned().unwrap_or(Value::Null))
            .collect();
        let mut query = relation.existence_query(
            &self.bind_source_connection()?,
            self.table_name(),
            Some(keys),
        )?;
        self.predicates
            .extend(self.query.exists_conditions(&mut query, or, false)?);
        Ok(self)
    }

    pub fn where_morphed_to(
        self,
        relation: &MorphTo<M>,
        identities: &[MorphIdentity],
    ) -> DatabaseResult<Self> {
        self.where_morph_identity(relation, identities, false, false)
    }

    pub fn where_not_morphed_to(
        self,
        relation: &MorphTo<M>,
        identities: &[MorphIdentity],
    ) -> DatabaseResult<Self> {
        self.where_morph_identity(relation, identities, false, true)
    }

    pub fn or_where_morphed_to(
        self,
        relation: &MorphTo<M>,
        identities: &[MorphIdentity],
    ) -> DatabaseResult<Self> {
        self.where_morph_identity(relation, identities, true, false)
    }

    pub fn or_where_not_morphed_to(
        self,
        relation: &MorphTo<M>,
        identities: &[MorphIdentity],
    ) -> DatabaseResult<Self> {
        self.where_morph_identity(relation, identities, true, true)
    }

    /// Filters by a stored morph alias or by a null type.
    #[must_use]
    pub fn where_morph_type(mut self, relation: &MorphTo<M>, alias: Option<&str>) -> Self {
        let column = self.qualify_column(relation.type_column());
        let value = alias.map_or(Value::Null, Value::from);
        self.predicates = self.predicates.where_null_safe_equals(&column, value);
        self
    }

    fn where_morph_identity(
        mut self,
        relation: &MorphTo<M>,
        identities: &[MorphIdentity],
        or: bool,
        negated: bool,
    ) -> DatabaseResult<Self> {
        if identities.is_empty() {
            return Err(DatabaseError::InvalidQuery(
                "empty relationship identity list",
            ));
        }
        let mut groups = IndexMap::<&str, Vec<Value>>::new();
        for identity in identities {
            relation.validate_identity(identity)?;
            groups
                .entry(identity.alias)
                .or_default()
                .push(identity.key.clone());
        }
        let morph_type = self.qualify_column(relation.type_column());
        let morph_id = self.qualify_column(relation.id_column());
        let configure = |conditions: query::Conditions| {
            groups
                .into_iter()
                .fold(conditions, |conditions, (alias, keys)| {
                    conditions.or_where_nested(|group| {
                        group
                            .where_null_safe_equals(&morph_type, alias)
                            .where_in(&morph_id, keys)
                    })
                })
        };
        self.predicates = match (or, negated) {
            (false, false) => self.predicates.where_nested(configure),
            (false, true) => self.predicates.where_not(configure),
            (true, false) => self.predicates.or_where_nested(configure),
            (true, true) => self.predicates.or_where_not(configure),
        };
        Ok(self)
    }

    pub fn where_doesnt_have_morph(
        self,
        relation: &MorphTo<M>,
        aliases: &[&str],
    ) -> DatabaseResult<Self> {
        self.has_morph_count(relation, aliases, "<", 1)
    }

    pub fn has_morph_count(
        self,
        relation: &MorphTo<M>,
        aliases: &[&str],
        operator: &str,
        count: u64,
    ) -> DatabaseResult<Self> {
        self.has_morph_count_with_null(relation, aliases, operator, count, false)
    }

    query_callers! {
    /// Discovers the stored morph types before adding an existence predicate.
    pub async fn where_has_morph_all(self, relation: &MorphTo<M>) -> DatabaseResult<Self> {
        self.has_morph_count_all(relation, ">=", 1).await
    }

    /// Discovers the stored morph types before adding an absence predicate.
    pub async fn where_doesnt_have_morph_all(self, relation: &MorphTo<M>) -> DatabaseResult<Self> {
        self.has_morph_count_all(relation, "<", 1).await
    }

    /// The asynchronous counterpart of wildcard morph query.
    pub async fn has_morph_count_all(
        mut self,
        relation: &MorphTo<M>,
        operator: &str,
        count: u64,
    ) -> DatabaseResult<Self> {
        let aliases = relation
            .discover_types(&self.bind_source_connection()?)
            .await?;
        let include_null = match operator {
            "<" | "!=" => count >= 1,
            "<=" => true,
            "=" => count == 0,
            _ => false,
        };
        self.has_morph_count_with_null(relation, &aliases, operator, count, include_null)
    }
    }

    fn has_morph_count_with_null(
        mut self,
        relation: &MorphTo<M>,
        aliases: &[&str],
        operator: &str,
        count: u64,
        include_null: bool,
    ) -> DatabaseResult<Self> {
        let queries = relation.existence_queries(
            &self.bind_source_connection()?,
            self.table_name(),
            aliases,
        )?;
        self.morph_predicate(relation, queries, (operator, count), include_null, false)
    }

    fn morph_predicate(
        mut self,
        relation: &MorphTo<M>,
        queries: Vec<(&str, query::Builder<'_>)>,
        (operator, count): (&str, u64),
        include_null: bool,
        or: bool,
    ) -> DatabaseResult<Self> {
        let column = self.qualify_column(relation.type_column());
        let expression = self.query.morph_count_expression(
            &column,
            queries,
            operator,
            count,
            include_null,
            false,
        )?;
        self.predicates.raw(or, expression);
        Ok(self)
    }

    pub fn has_morph(self, relation: &MorphTo<M>, aliases: &[&str]) -> DatabaseResult<Self> {
        self.where_has_morph(relation, aliases)
    }

    pub fn doesnt_have_morph(
        self,
        relation: &MorphTo<M>,
        aliases: &[&str],
    ) -> DatabaseResult<Self> {
        self.where_doesnt_have_morph(relation, aliases)
    }

    pub fn or_has_morph(self, relation: &MorphTo<M>, aliases: &[&str]) -> DatabaseResult<Self> {
        self.or_where_has_morph(relation, aliases)
    }

    pub fn or_doesnt_have_morph(
        self,
        relation: &MorphTo<M>,
        aliases: &[&str],
    ) -> DatabaseResult<Self> {
        self.or_where_doesnt_have_morph(relation, aliases)
    }

    pub fn or_where_has_morph(
        mut self,
        relation: &MorphTo<M>,
        aliases: &[&str],
    ) -> DatabaseResult<Self> {
        let queries = relation.existence_queries(
            &self.bind_source_connection()?,
            self.table_name(),
            aliases,
        )?;
        self.morph_predicate(relation, queries, (">=", 1), false, true)
    }

    pub fn or_where_doesnt_have_morph(
        mut self,
        relation: &MorphTo<M>,
        aliases: &[&str],
    ) -> DatabaseResult<Self> {
        let queries = relation.existence_queries(
            &self.bind_source_connection()?,
            self.table_name(),
            aliases,
        )?;
        self.morph_predicate(relation, queries, ("<", 1), false, true)
    }

    pub fn where_morph_relation(
        self,
        relation: &MorphTo<M>,
        aliases: &[&str],
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        self.constrained_morph(
            relation,
            aliases,
            (column, operator, value.into()),
            false,
            false,
        )
    }

    pub fn or_where_morph_relation(
        self,
        relation: &MorphTo<M>,
        aliases: &[&str],
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        self.constrained_morph(
            relation,
            aliases,
            (column, operator, value.into()),
            false,
            true,
        )
    }

    pub fn where_morph_doesnt_have_relation(
        self,
        relation: &MorphTo<M>,
        aliases: &[&str],
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        self.constrained_morph(
            relation,
            aliases,
            (column, operator, value.into()),
            true,
            false,
        )
    }

    pub fn or_where_morph_doesnt_have_relation(
        self,
        relation: &MorphTo<M>,
        aliases: &[&str],
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> DatabaseResult<Self> {
        self.constrained_morph(
            relation,
            aliases,
            (column, operator, value.into()),
            true,
            true,
        )
    }

    fn constrained_morph(
        mut self,
        relation: &MorphTo<M>,
        aliases: &[&str],
        (column, operator, value): (&str, &str, Value),
        negated: bool,
        or: bool,
    ) -> DatabaseResult<Self> {
        let queries = relation
            .existence_queries(&self.bind_source_connection()?, self.table_name(), aliases)?
            .into_iter()
            .map(|(alias, query)| {
                let qualified = if column.contains('.') {
                    column.to_owned()
                } else {
                    format!("{}.{column}", query.relation_qualifier())
                };
                (alias, query.r#where(&qualified, operator, value.clone()))
            })
            .collect();
        self.morph_predicate(
            relation,
            queries,
            (if negated { "<" } else { ">=" }, 1),
            false,
            or,
        )
    }

    pub fn with_where_has(
        self,
        name: impl Into<String>,
        relation: impl ExistenceRelation<Parent = M>,
    ) -> DatabaseResult<Self> {
        Ok(self.where_has(&relation)?.with_named(name, relation))
    }

    pub(super) fn take_existence_attributes(&mut self) -> HashSet<String> {
        mem::take(&mut self.existence_attributes)
    }

    pub fn with_aggregate(
        mut self,
        name: &str,
        relation: &impl ExistenceRelation<Parent = M>,
        aggregate: RelationAggregate<'_>,
    ) -> DatabaseResult<Self> {
        let alias = aggregate.alias(name)?;
        let related = relation
            .get_relation_existence_query(&self.bind_source_connection()?, self.table_name())?;
        let projection = self.qualify_column("*");
        let parent = Self::default_model_columns(self.query).select_default(&projection);
        self.query = if matches!(aggregate, RelationAggregate::Exists) {
            let mut related = related.reorder().select([query::Expression::new("1")]);
            self.existence_attributes.insert(alias.clone());
            parent.select_exists(&mut related, &alias)?
        } else {
            let (function, column) = aggregate.function();
            let mut related = related.select_related_aggregate(function, column)?;
            parent.select_sub(&mut related, &alias)?
        };
        Ok(self)
    }

    /// 随模型读取关联记录数，通过关系方法或元组指定关系。
    pub fn with_count(mut self, relations: impl IntoCount<M>) -> Self {
        self.eager_load = relations.__aggregate(self.eager_load, false);
        self
    }

    /// 随模型读取关系是否存在关联行，通过关系方法或元组指定关系。
    pub fn with_exists(mut self, relations: impl IntoCount<M>) -> Self {
        self.eager_load = relations.__aggregate(self.eager_load, true);
        self
    }

    /// 用明确命名的关系描述符在父查询中添加计数投影。
    pub fn with_count_named(
        self,
        name: &str,
        relation: &impl ExistenceRelation<Parent = M>,
    ) -> DatabaseResult<Self> {
        self.with_aggregate(name, relation, RelationAggregate::Count)
    }

    /// 用明确命名的关系描述符在父查询中添加存在投影。
    pub fn with_exists_named(
        self,
        name: &str,
        relation: &impl ExistenceRelation<Parent = M>,
    ) -> DatabaseResult<Self> {
        self.with_aggregate(name, relation, RelationAggregate::Exists)
    }

    /// 随模型读取关联列的总和。
    pub fn with_sum<R, C, T>(self, relation: R, column: ModelColumn<C, T>) -> Self
    where
        R: IntoAggregate<M>,
        C: QueryTable<R::Related>,
        T: Numeric,
    {
        self.with_column_aggregate(
            relation,
            AggregateProjection::sum::<T>(column.name(), C::__aggregate_table()),
        )
    }

    /// 随模型读取关联列的平均值。
    pub fn with_avg<R, C, T>(self, relation: R, column: ModelColumn<C, T>) -> Self
    where
        R: IntoAggregate<M>,
        C: QueryTable<R::Related>,
        T: Numeric,
    {
        self.with_column_aggregate(
            relation,
            AggregateProjection::avg(column.name(), C::__aggregate_table()),
        )
    }

    /// 随模型读取关联列的最小值。
    pub fn with_min<R, C, T>(self, relation: R, column: ModelColumn<C, T>) -> Self
    where
        R: IntoAggregate<M>,
        C: QueryTable<R::Related>,
        T: Ordered,
    {
        self.with_column_aggregate(
            relation,
            AggregateProjection::extreme::<T>(
                RelationAggregate::Min(column.name()),
                C::__aggregate_table(),
            ),
        )
    }

    /// 随模型读取关联列的最大值。
    pub fn with_max<R, C, T>(self, relation: R, column: ModelColumn<C, T>) -> Self
    where
        R: IntoAggregate<M>,
        C: QueryTable<R::Related>,
        T: Ordered,
    {
        self.with_column_aggregate(
            relation,
            AggregateProjection::extreme::<T>(
                RelationAggregate::Max(column.name()),
                C::__aggregate_table(),
            ),
        )
    }

    fn with_column_aggregate(
        mut self,
        relation: impl IntoAggregate<M>,
        projection: AggregateProjection,
    ) -> Self {
        self.eager_load = relation
            .__eager()
            .with_aggregate(self.eager_load, projection);
        self
    }

    pub fn with_sum_named(
        self,
        name: &str,
        relation: &impl ExistenceRelation<Parent = M>,
        column: &str,
    ) -> DatabaseResult<Self> {
        self.with_aggregate(name, relation, RelationAggregate::Sum(column))
    }

    pub fn with_avg_named(
        self,
        name: &str,
        relation: &impl ExistenceRelation<Parent = M>,
        column: &str,
    ) -> DatabaseResult<Self> {
        self.with_aggregate(name, relation, RelationAggregate::Avg(column))
    }

    pub fn with_min_named(
        self,
        name: &str,
        relation: &impl ExistenceRelation<Parent = M>,
        column: &str,
    ) -> DatabaseResult<Self> {
        self.with_aggregate(name, relation, RelationAggregate::Min(column))
    }

    pub fn with_max_named(
        self,
        name: &str,
        relation: &impl ExistenceRelation<Parent = M>,
        column: &str,
    ) -> DatabaseResult<Self> {
        self.with_aggregate(name, relation, RelationAggregate::Max(column))
    }

    #[must_use]
    pub fn with(mut self, relations: impl IntoEager<M>) -> Self {
        self.eager_load = relations.__with(self.eager_load);
        self
    }

    /// 以调用方指定的名称预加载一个关系描述器。
    #[must_use]
    pub fn with_named(
        mut self,
        name: impl Into<String>,
        relation: impl Relation<Parent = M>,
    ) -> Self {
        self.eager_load = self.eager_load.with(name, relation);
        self
    }

    /// Adds eager loads by their registered names or dot-separated paths.
    pub fn with_paths(self, paths: &[&str]) -> DatabaseResult<Self> {
        Ok(self.with_eager_loads(super::NamedRelations::<M>::prepare(paths)?))
    }

    pub(super) fn select_path_columns(self, columns: &[String]) -> Self {
        let columns = columns
            .iter()
            .map(|column| self.qualify_column(column))
            .collect::<Vec<_>>();
        self.select(columns.iter().map(String::as_str))
    }

    pub(super) fn with_path_constraint(
        mut self,
        constraint: &(impl Fn(query::Conditions, &str) -> query::Conditions + ?Sized),
    ) -> Self {
        let qualifier = self.table_name().to_owned();
        let existing = mem::take(&mut self.predicates);
        self.predicates = query::Conditions::default()
            .where_nested(|_| existing)
            .where_nested(|conditions| constraint(conditions, &qualifier));
        self
    }

    pub(super) fn with_eager_loads(mut self, loads: EagerLoads<M>) -> Self {
        self.eager_load.extend(loads);
        self
    }

    /// Removes named eager loads from this query.
    #[must_use]
    pub fn without(mut self, names: &[&str]) -> Self {
        self.eager_load = self.eager_load.without(names);
        self
    }

    /// 清空当前查询配置的全部预加载关系。
    #[must_use]
    pub fn without_eager_loads(self) -> Self {
        self.set_eager_loads(EagerLoads::default())
    }

    /// Replaces this query's eager loads with the supplied relationships.
    #[must_use]
    pub fn with_only(mut self, configure: impl FnOnce(EagerLoads<M>) -> EagerLoads<M>) -> Self {
        self.eager_load = configure(EagerLoads::default());
        self
    }

    /// Supplies model defaults and optionally adds matching query conditions.
    #[must_use]
    pub fn with_attributes(mut self, attributes: Attributes, as_conditions: bool) -> Self {
        if as_conditions {
            for (column, value) in &attributes {
                let column = self.qualify_column(column);
                self.r#where(&column, "=", value.clone());
            }
        }
        self.pending_attributes.extend(attributes);
        self
    }

    pub fn make(&self, attributes: Attributes) -> DatabaseResult<M> {
        self.new_model_instance(attributes)
    }

    /// 使用当前查询的连接、模型表、转换规则和待填属性构造模型。
    pub fn new_model_instance(&self, attributes: Attributes) -> DatabaseResult<M> {
        let mut model = self.make_with_attributes(self.creation_attributes(attributes))?;
        self.bind_created_relation(&mut model)?;
        Ok(model)
    }

    pub(super) fn creation_attributes(&self, attributes: Attributes) -> Attributes {
        let mut pending = self.pending_attributes.clone();
        pending.extend(attributes);
        self.bind_required_relation_attributes(&mut pending);
        if let Some(relation) = &self.relation_creation {
            for column in relation.columns() {
                pending.remove(column);
            }
        }
        pending
    }

    pub(super) fn with_declared_filter(mut self, conditions: query::Conditions) -> Self {
        self.required_relation_attributes
            .extend(declared_equality_attributes::<M>(&conditions));
        self.query = self.query.where_nested(|_| conditions);
        self
    }

    pub(super) fn bind_required_relation_attributes(&self, attributes: &mut Attributes) {
        attributes.extend(
            self.required_relation_attributes
                .iter()
                .map(|(key, (value, _))| ((*key).into(), value.clone())),
        );
    }

    pub(super) fn protected_creation_columns(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.required_relation_attributes.keys().copied().chain(
            self.relation_creation
                .iter()
                .flat_map(|relation| relation.columns()),
        )
    }

    pub(super) fn with_relation_creation(
        mut self,
        foreign_key: Option<&'static str>,
        discriminator: Option<&'static str>,
        bind: impl Fn(&mut M) -> DatabaseResult<()> + Send + Sync + 'static,
    ) -> Self {
        self.relation_creation = Some(Arc::new(RelationCreation {
            foreign_key,
            discriminator,
            bind: Box::new(bind),
        }));
        self
    }

    fn bind_created_relation(&self, model: &mut M) -> DatabaseResult<()> {
        if let Some(relation) = &self.relation_creation {
            (relation.bind)(model)?;
        }
        Ok(())
    }

    pub(super) fn apply_creation_relation(
        &self,
        model: &mut M,
        attributes: &mut Attributes,
    ) -> DatabaseResult<()> {
        self.bind_created_relation(model)?;
        if let Some(relation) = &self.relation_creation {
            attributes.extend(relation.columns().filter_map(|column| {
                model
                    .state()
                    .attributes
                    .get(column)
                    .map(|value| (column.into(), value.clone()))
            }));
        }
        Ok(())
    }

    pub(super) fn prepare_declared_create(
        &self,
        attributes: super::model_write::CreateAttributes,
    ) -> DatabaseResult<super::model_write::CreateDraft<M>> {
        let mut model = self.make_with_attributes(Attributes::new())?;
        let mut pending =
            super::model_write::CreateAttributes::new(self.pending_attributes.clone());
        pending.values.extend(attributes.values);
        pending.untyped = attributes.untyped;
        self.bind_declared_creation_attributes(&mut model, &mut pending)?;
        Ok((model, pending, self.protected_creation_columns().collect()))
    }

    pub(super) fn bind_declared_creation_attributes(
        &self,
        model: &mut M,
        attributes: &mut super::model_write::CreateAttributes,
    ) -> DatabaseResult<()> {
        for (&column, (value, typed)) in &self.required_relation_attributes {
            attributes.insert(column, value.clone(), *typed);
        }
        if let Some(relation) = &self.relation_creation {
            for column in relation.columns() {
                attributes.values.remove(column);
                attributes.untyped.remove(column);
            }
        }
        self.apply_creation_relation(model, &mut attributes.values)
    }

    fn make_with_attributes(&self, attributes: Attributes) -> DatabaseResult<M> {
        self.predicates.validate_bindings()?;
        self.query.validate_predicate_bindings()?;
        let connection = self.source_connection()?;
        if self.casts.is_empty() && self.model_table.is_none() {
            return M::new_instance_on(&connection, attributes);
        }
        let mut model = M::new_instance_on(&connection, Attributes::new())?;
        if let Some(table) = self.model_table {
            model.set_table(table);
        }
        model.state_mut().casts.merge_from(&self.casts);
        model.fill(attributes)?;
        Ok(model)
    }

    #[track_caller]
    fn create_attributes(self, attributes: Attributes) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(std::panic::Location::caller(), async move {
            let mut model = self.make_async(attributes).await?;
            model.save().await?;
            Ok(model)
        })
    }

    /// 创建模型并抑制本次操作中的模型事件。
    #[track_caller]
    pub fn create_quietly(self, attributes: Attributes) -> impl Future<Output = DatabaseResult<M>> {
        M::without_events(self.create_attributes(attributes))
    }

    /// 在本次创建操作中跳过批量赋值保护。
    #[track_caller]
    pub fn force_create(self, attributes: Attributes) -> impl Future<Output = DatabaseResult<M>> {
        super::concerns::guards_attributes::unguarded(self.create_attributes(attributes))
    }

    /// 跳过批量赋值保护并抑制本次操作中的模型事件。
    #[track_caller]
    pub fn force_create_quietly(
        self,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<M>> {
        M::without_events(self.force_create(attributes))
    }

    /// 尝试创建模型，唯一键冲突时从写连接查找符合条件的现有模型。
    #[track_caller]
    pub fn create_or_first<'a>(
        mut self,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(std::panic::Location::caller(), async move {
            let mut insert = attributes.clone();
            insert.extend(values.into().resolve());
            let mut model = self.make_async(insert).await?;
            match model.save().await {
                Ok(_) => Ok(model),
                Err(error)
                    if !model.state().exists()
                        && super::persistence::is_unique_violation(&error) =>
                {
                    self.add_lookup_attributes(attributes);
                    self.use_write_pdo().first().await?.ok_or(error)
                }
                Err(error) => Err(error),
            }
        })
    }

    /// 在保存点内尝试创建模型，唯一键冲突后在同一事务中回查。
    #[track_caller]
    pub fn create_or_first_in_transaction<'a>(
        mut self,
        transaction: &mut crate::database::Transaction,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(std::panic::Location::caller(), async move {
            let connection = self.bind_source_connection()?;
            if !transaction.belongs_to(&connection) || transaction.transaction_level() == 0 {
                return Err(DatabaseError::InvalidQuery("创查需要同一连接的活动事务"));
            }
            let mut insert = attributes.clone();
            insert.extend(values.into().resolve());
            let mut model = self.make_async(insert).await?;
            let inserted = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let state = inserted.clone();
            let result = transaction
                .transaction(move |transaction| {
                    Box::pin(async move {
                        let saved = model.save_in_transaction(transaction).await;
                        state.store(model.state().exists(), std::sync::atomic::Ordering::Relaxed);
                        saved?;
                        Ok(model)
                    })
                })
                .await;
            match result {
                Err(error)
                    if !inserted.load(std::sync::atomic::Ordering::Relaxed)
                        && super::persistence::is_unique_violation(&error) =>
                {
                    self.add_lookup_attributes(attributes);
                    if matches!(
                        transaction.get_connection().get_driver_name(),
                        "mysql" | "mariadb"
                    ) {
                        // 一致性快照可能早于冲突记录的提交，锁定读取使用当前数据。
                        self.query = self.query.shared_lock_if_unlocked();
                    }
                    self.limit(1)
                        .get_in_transaction(transaction)
                        .await?
                        .into_iter()
                        .next()
                        .ok_or(error)
                }
                result => result,
            }
        })
    }

    fn add_lookup_attributes(&mut self, attributes: Attributes) {
        for (column, value) in attributes {
            let column = self.qualify_column(&column);
            self.r#where(&column, "=", value);
        }
    }

    /// 查找匹配模型，未命中时构造一个待保存的模型。
    #[track_caller]
    pub fn first_or_new<'a>(
        self,
        mut attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(std::panic::Location::caller(), async move {
            let mut lookup = self.clone_query()?;
            lookup.add_lookup_attributes(attributes.clone());
            if let Some(model) = lookup.first().await? {
                return Ok(model);
            }
            attributes.extend(values.into().resolve());
            self.make_async(attributes).await
        })
    }

    /// 按主键读取模型，未命中时构造一个待保存的模型。
    #[track_caller]
    pub fn find_or_new(
        self,
        key: impl TryInto<Value, Error: Into<DatabaseError>>,
    ) -> impl Future<Output = DatabaseResult<M>> {
        let key: DatabaseResult<Value> = key.try_into().map_err(Into::into);
        with_query_caller(std::panic::Location::caller(), async move {
            let key = key?;
            if let Some(model) = self.clone_query()?.find_value(key).await? {
                return Ok(model);
            }
            self.make_async(Attributes::new()).await
        })
    }

    /// 查找匹配的模型，未命中时才求值并尝试创建。
    #[track_caller]
    pub fn first_or_create<'a>(
        self,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(std::panic::Location::caller(), async move {
            let mut lookup = self.clone_query()?.use_write_pdo();
            lookup.add_lookup_attributes(attributes.clone());
            if let Some(model) = lookup.first().await? {
                return Ok(model);
            }
            self.create_or_first(attributes, values).await
        })
    }

    /// 在同一事务中查找模型，未命中时才求值并通过保存点创建。
    #[track_caller]
    pub fn first_or_create_in_transaction<'a>(
        mut self,
        transaction: &mut crate::database::Transaction,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(std::panic::Location::caller(), async move {
            let connection = self.bind_source_connection()?;
            if !transaction.belongs_to(&connection) || transaction.transaction_level() == 0 {
                return Err(DatabaseError::InvalidQuery("创查需要同一连接的活动事务"));
            }
            let mut lookup = self.clone_query()?;
            lookup.add_lookup_attributes(attributes.clone());
            let models = lookup.limit(1).get_in_transaction(transaction).await?;
            if let Some(model) = models.into_iter().next() {
                return Ok(model);
            }
            self.create_or_first_in_transaction(transaction, attributes, values)
                .await
        })
    }

    /// 创建缺失模型，或按常规批量赋值和保存规则更新已存在的模型。
    #[track_caller]
    pub fn update_or_create<'a>(
        self,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(std::panic::Location::caller(), async move {
            if attributes.is_empty() && !self.has_search_filters() {
                return Err(DatabaseError::InvalidQuery(
                    "update_or_create 需要至少一个查询条件",
                ));
            }
            let mut values = values.into();
            let mut model = self
                .first_or_create(attributes, RelatedValues::deferred(|| values.resolve()))
                .await?;
            if !model.state().was_recently_created() {
                model.update(values.resolve()).await?;
            }
            Ok(model)
        })
    }

    /// 在同一事务中创建缺失模型，或更新已存在的模型。
    #[track_caller]
    pub fn update_or_create_in_transaction<'a>(
        self,
        transaction: &mut crate::database::Transaction,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(std::panic::Location::caller(), async move {
            if attributes.is_empty() && !self.has_search_filters() {
                return Err(DatabaseError::InvalidQuery(
                    "update_or_create 需要至少一个查询条件",
                ));
            }
            let mut values = values.into();
            let mut model = self
                .first_or_create_in_transaction(
                    transaction,
                    attributes,
                    RelatedValues::deferred(|| values.resolve()),
                )
                .await?;
            if !model.state().was_recently_created() {
                model
                    .update_in_transaction(values.resolve(), transaction)
                    .await?;
            }
            Ok(model)
        })
    }

    /// 以初始计数创建缺失模型，或按步长更新已存在的模型。
    #[track_caller]
    pub fn increment_or_create(
        self,
        attributes: Attributes,
        column: &str,
        default: impl Into<Value>,
        step: impl Into<Value>,
        mut extra: Attributes,
    ) -> impl Future<Output = DatabaseResult<M>> {
        let default = default.into();
        let step = step.into();
        with_query_caller(std::panic::Location::caller(), async move {
            super::persistence::validate_counter::<M>(column, &default, &step, &extra)?;
            extra.remove(column);
            let mut values = extra.clone();
            values.insert(column.into(), default);
            let model = self.first_or_create(attributes, values).await?;
            if model.state().was_recently_created() {
                return Ok(model);
            }
            super::persistence::increment_related(model, column, step, extra).await
        })
    }

    /// 在同一事务中用初始计数创建模型，或增加现有模型的计数。
    #[track_caller]
    pub fn increment_or_create_in_transaction(
        self,
        transaction: &mut crate::database::Transaction,
        attributes: Attributes,
        column: &str,
        default: impl Into<Value>,
        step: impl Into<Value>,
        mut extra: Attributes,
    ) -> impl Future<Output = DatabaseResult<M>> {
        let default = default.into();
        let step = step.into();
        with_query_caller(std::panic::Location::caller(), async move {
            super::persistence::validate_counter::<M>(column, &default, &step, &extra)?;
            extra.remove(column);
            let mut values = extra.clone();
            values.insert(column.into(), default);
            let model = self
                .first_or_create_in_transaction(transaction, attributes, values)
                .await?;
            if model.state().was_recently_created() {
                return Ok(model);
            }
            super::persistence::increment_related_in_transaction(
                model,
                transaction,
                column,
                step,
                extra,
            )
            .await
        })
    }

    /// 优先查找并恢复匹配的模型，找不到时再创建。
    #[track_caller]
    pub fn restore_or_create<'a>(
        self,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(std::panic::Location::caller(), async move {
            M::metadata()
                .deleted_at
                .ok_or_else(soft_deletes::unsupported)?;
            let mut model = self
                .with_trashed()
                .first_or_create(attributes, values)
                .await?;
            model.restore().await?;
            Ok(model)
        })
    }

    /// 尝试创建模型，唯一键已存在时恢复匹配的软删除记录。
    #[track_caller]
    pub fn create_or_restore<'a>(
        self,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(std::panic::Location::caller(), async move {
            M::metadata()
                .deleted_at
                .ok_or_else(soft_deletes::unsupported)?;
            let mut model = self
                .with_trashed()
                .create_or_first(attributes, values)
                .await?;
            model.restore().await?;
            Ok(model)
        })
    }

    /// 在同一事务中优先查找并恢复模型，找不到时再创建。
    #[track_caller]
    pub fn restore_or_create_in_transaction<'a>(
        self,
        transaction: &mut crate::database::Transaction,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(std::panic::Location::caller(), async move {
            M::metadata()
                .deleted_at
                .ok_or_else(soft_deletes::unsupported)?;
            let mut model = self
                .with_trashed()
                .first_or_create_in_transaction(transaction, attributes, values)
                .await?;
            model.restore_in_transaction(transaction).await?;
            Ok(model)
        })
    }

    /// 在同一事务中尝试创建，唯一键冲突时回查并恢复匹配模型。
    #[track_caller]
    pub fn create_or_restore_in_transaction<'a>(
        self,
        transaction: &mut crate::database::Transaction,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(std::panic::Location::caller(), async move {
            M::metadata()
                .deleted_at
                .ok_or_else(soft_deletes::unsupported)?;
            let mut model = self
                .with_trashed()
                .create_or_first_in_transaction(transaction, attributes, values)
                .await?;
            model.restore_in_transaction(transaction).await?;
            Ok(model)
        })
    }

    /// Prepares insert rows with model defaults, casts, unique IDs and timestamps.
    pub async fn fill_for_insert(&self, rows: Vec<Attributes>) -> DatabaseResult<Vec<Attributes>> {
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let connection = self.source_connection()?;
        let mut prepared = Vec::with_capacity(rows.len());
        for row in rows {
            let mut model = M::new_instance_on(&connection, Attributes::new())?;
            if let Some(table) = self.model_table {
                model.set_table(table);
            }
            let state = model.state_mut();
            state.casts.merge_from(&self.casts);
            let mut attributes = state.attributes.clone();
            for (name, value) in self.creation_attributes(row) {
                super::casts::write_async::<M>(
                    &mut attributes,
                    name,
                    value,
                    Some(&connection),
                    &state.casts,
                )
                .await?;
            }
            model.state_mut().replace_attributes(attributes);
            self.bind_created_relation(&mut model)?;
            prepared.push(model);
        }
        self.prepare_insert_models(prepared).await
    }

    async fn prepare_insert_models(&self, models: Vec<M>) -> DatabaseResult<Vec<Attributes>> {
        if models.is_empty() {
            return Ok(Vec::new());
        }
        let metadata = M::metadata();
        let connection = self.source_connection()?;
        let time = if metadata.created_at.is_some() || metadata.updated_at.is_some() {
            Some(timestamp(&connection, metadata.date_format)?)
        } else {
            None
        };
        let mut prepared = Vec::with_capacity(models.len());
        for mut model in models {
            model.set_unique_ids().await?;
            let mut attributes = mem::take(&mut model.state_mut().attributes);
            if let Some(time) = &time {
                for column in [metadata.created_at, metadata.updated_at]
                    .into_iter()
                    .flatten()
                {
                    attributes
                        .entry(column.into())
                        .or_insert_with(|| time.clone());
                }
            }
            super::casts::normalize_dates_for_storage::<M>(
                &mut attributes,
                &model.state().casts,
                &connection,
            )?;
            prepared.push(attributes);
        }
        Ok(prepared)
    }

    /// Inserts prepared rows without dispatching model persistence events.
    #[track_caller]
    pub fn fill_and_insert(
        mut self,
        rows: Vec<Attributes>,
    ) -> impl Future<Output = DatabaseResult<bool>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.bind_source_connection()?;
            let rows = self.fill_for_insert(rows).await?;
            self.scoped()?.0.insert(&rows).await
        })
    }

    #[track_caller]
    pub fn fill_and_insert_or_ignore(
        mut self,
        rows: Vec<Attributes>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.bind_source_connection()?;
            let rows = self.fill_for_insert(rows).await?;
            self.scoped()?.0.insert_or_ignore(&rows).await
        })
    }

    #[track_caller]
    pub fn fill_and_insert_get_id(
        mut self,
        row: Attributes,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.bind_source_connection()?;
            let row = self
                .fill_for_insert(vec![row])
                .await?
                .pop()
                .expect("one prepared insert row");
            self.scoped()?
                .0
                .insert_get_id_for(row, M::metadata().primary_key)
                .await
        })
    }

    pub async fn make_async(&self, attributes: Attributes) -> DatabaseResult<M> {
        let mut model = self
            .make_with_attributes_async(self.creation_attributes(attributes))
            .await?;
        self.bind_created_relation(&mut model)?;
        Ok(model)
    }

    pub(super) async fn make_with_attributes_async(
        &self,
        attributes: Attributes,
    ) -> DatabaseResult<M> {
        if !attributes
            .keys()
            .any(|name| super::casts::needs_async::<M>(name, &self.casts))
        {
            return self.make_with_attributes(attributes);
        }
        let mut model = self.make_with_attributes(Attributes::new())?;
        model.fill_async(attributes).await?;
        Ok(model)
    }

    /// 从写连接读取模型和预加载的关联。
    #[must_use]
    pub fn use_write_connection(mut self) -> Self {
        self.query = self.query.use_write_connection();
        self
    }

    /// `use_write_connection` 的兼容入口。
    #[must_use]
    pub fn use_write_pdo(self) -> Self {
        self.use_write_connection()
    }

    /// 注册在底层查询执行前按顺序执行的回调。
    #[must_use]
    pub fn before_query(
        mut self,
        callback: impl for<'a> Fn(query::Builder<'a>) -> DatabaseResult<query::Builder<'a>>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.query = self.query.before_query(callback);
        self
    }

    /// 注册在模型集合生成后按顺序执行的回调。
    #[must_use]
    pub fn after_query(
        mut self,
        callback: impl Fn(Collection<M>) -> DatabaseResult<Collection<M>> + Send + Sync + 'static,
    ) -> Self {
        self.after_query.push(Arc::new(callback));
        self
    }

    /// 在传入的模型集合上执行已注册的回调。
    pub fn apply_after_query_callbacks(
        &self,
        models: Collection<M>,
    ) -> DatabaseResult<Collection<M>> {
        run_after_query(&self.after_query, models)
    }

    /// 捕获查询及连接，读取模型并按查询顺序返回列表。
    #[track_caller]
    pub fn get(&self) -> impl Future<Output = DatabaseResult<Vec<M>>> + Send + use<M, Mode> {
        let models = Self::read_prepared_collection(self.prepare_read(Ok));
        async move { Ok(models.await?.into_iter().collect()) }
    }

    /// 返回由模型集合工厂建立的集合，保留自定义键和集合操作。
    #[track_caller]
    pub fn get_collection(self) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.get_with_transaction(None).await
        })
    }

    fn prepare_read(
        &self,
        configure: impl FnOnce(Self) -> DatabaseResult<Self>,
    ) -> DatabaseResult<Self> {
        let mut query = configure(self.snapshot_connection_query()?)?
            .apply_default_counts()?
            .apply_scopes()?;
        query.bind_source_connection()?;
        Ok(query)
    }

    #[track_caller]
    fn read_prepared_collection(
        query: DatabaseResult<Self>,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> + Send + use<M, Mode> {
        with_query_caller(std::panic::Location::caller(), async move {
            query?
                .get_scoped_collection(None, false, None, |_, _| Ok(()))
                .await
        })
    }

    /// 从明确的同连接事务水合模型，保留Scope、retrieved事件与关系加载。
    /// 连接不匹配时拒绝，不能悄悄改用池连接冒充事务读取。
    pub fn get_in_transaction<'a>(
        self,
        transaction: &'a mut crate::database::Transaction,
    ) -> crate::database::DatabaseFuture<'a, DatabaseResult<Collection<M>>> {
        Box::pin(async move {
            let mut query = self;
            if !transaction.belongs_to(&query.bind_source_connection()?) {
                return Err(DatabaseError::InvalidQuery(
                    "模型查询与事务必须使用同一连接",
                ));
            }
            query
                .get_collection_using_transaction(Some(transaction), true, None, |_, _| Ok(()))
                .await
        })
    }

    /// 有活动事务时在同一连接的保存点内执行回调，否则直接执行。
    #[track_caller]
    pub fn with_savepoint_if_needed<T: Send>(
        &self,
        transaction: Option<&mut crate::database::Transaction>,
        callback: impl for<'a> FnOnce(
            Option<&'a mut crate::database::Transaction>,
        ) -> crate::database::DatabaseFuture<'a, DatabaseResult<T>>
        + Send,
    ) -> impl Future<Output = DatabaseResult<T>> {
        with_query_caller(std::panic::Location::caller(), async move {
            match transaction {
                Some(transaction) if !transaction.belongs_to(&self.source_connection()?) => Err(
                    DatabaseError::InvalidQuery("模型查询与事务必须使用同一连接"),
                ),
                Some(transaction) if transaction.transaction_level() > 0 => {
                    transaction
                        .transaction(|transaction| callback(Some(transaction)))
                        .await
                }
                _ => callback(None).await,
            }
        })
    }

    pub(super) fn get_with_transaction<'a>(
        self,
        transaction: Option<&'a mut crate::database::Transaction>,
    ) -> crate::database::DatabaseFuture<'a, DatabaseResult<Collection<M>>> {
        Box::pin(self.get_collection_using_transaction(transaction, false, None, |_, _| Ok(())))
    }

    pub(super) async fn get_hydrated(
        self,
        hydrate: impl FnOnce(&mut [M], &Connection) -> DatabaseResult<()> + Send,
    ) -> DatabaseResult<Collection<M>> {
        self.get_collection_using_transaction(None, false, None, hydrate)
            .await
    }

    pub(super) async fn get_aggregate_attributes(self) -> DatabaseResult<Vec<Attributes>> {
        let mut query = self.apply_default_counts()?.apply_scopes()?;
        let connection = query.bind_source_connection()?;
        let hydration = query.hydration(connection);
        query
            .get_query()
            .get_rows()
            .await?
            .into_iter()
            .map(|row| {
                let mut attributes = row.into_columns()?.into_iter().collect();
                hydration.decode_aggregates(&mut attributes)?;
                cast_existence(&mut attributes, &hydration.existence);
                Ok(attributes)
            })
            .collect()
    }

    async fn get_collection_using_transaction(
        self,
        transaction: Option<&mut crate::database::Transaction>,
        strict: bool,
        fallback_column: Option<query::Column>,
        hydrate: impl FnOnce(&mut [M], &Connection) -> DatabaseResult<()> + Send,
    ) -> DatabaseResult<Collection<M>> {
        self.apply_default_counts()?
            .apply_scopes()?
            .get_scoped_collection(transaction, strict, fallback_column, hydrate)
            .await
    }

    async fn get_scoped_collection(
        mut self,
        transaction: Option<&mut crate::database::Transaction>,
        strict: bool,
        fallback_column: Option<query::Column>,
        hydrate: impl FnOnce(&mut [M], &Connection) -> DatabaseResult<()> + Send,
    ) -> DatabaseResult<Collection<M>> {
        let callbacks = mem::take(&mut self.after_query);
        let models = self
            .get_models_using_transaction(transaction, strict, fallback_column, hydrate)
            .await?;
        run_after_query(&callbacks, M::new_collection(models))
    }

    pub(super) async fn get_models_with_transaction(
        self,
        transaction: Option<&mut crate::database::Transaction>,
    ) -> DatabaseResult<Vec<M>> {
        self.apply_default_counts()?
            .apply_scopes()?
            .get_models_using_transaction(transaction, false, None, |_, _| Ok(()))
            .await
    }

    /// 执行当前底层查询并水合模型。调用方可事先应用全局作用域。
    #[track_caller]
    pub fn get_models(self) -> impl Future<Output = DatabaseResult<Vec<M>>> {
        with_query_caller(std::panic::Location::caller(), async move {
            let mut query = self.apply_default_counts()?;
            let connection = query.bind_source_connection()?;
            let hydration = query.hydration(connection);
            let mut models = hydration.rows(query.get_query().get_rows().await?)?;
            super::concerns::has_events::retrieved(&mut models, &hydration.connection).await?;
            Ok(models)
        })
    }

    /// 将原始属性水合为模型并派发 retrieved 事件。
    pub async fn hydrate(
        &self,
        rows: impl IntoIterator<Item = Attributes>,
    ) -> DatabaseResult<Collection<M>> {
        self.hydrate_on(self.source_connection()?, rows).await
    }

    async fn hydrate_on(
        &self,
        connection: Connection,
        rows: impl IntoIterator<Item = Attributes>,
    ) -> DatabaseResult<Collection<M>> {
        let hydration = self.hydration(connection);
        let mut models = rows
            .into_iter()
            .map(|row| hydration.model(row))
            .collect::<DatabaseResult<Vec<_>>>()?;
        super::concerns::has_events::retrieved(&mut models, &hydration.connection).await?;
        Ok(M::new_collection(models))
    }

    /// 在当前连接上执行原始 SQL，将结果水合为模型并派发 retrieved 事件。
    #[track_caller]
    pub fn hydrate_from_sql<'a>(
        &self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        with_query_caller(std::panic::Location::caller(), async move {
            let connection = self.source_connection()?;
            let rows = connection.select(sql, bindings).await?;
            self.hydrate_on(
                connection,
                rows.into_iter()
                    .map(|row| Ok(row.into_columns()?.into_iter().collect()))
                    .collect::<DatabaseResult<Vec<_>>>()?,
            )
            .await
        })
    }

    query_callers! {
    /// 在已有模型上执行当前构造器的预加载配置。
    pub async fn eager_load_relations(&self, models: &mut [M]) -> DatabaseResult<()> {
        load_eager(self.routed_eager_loads(), models).await
    }
    }

    fn routed_eager_loads(&self) -> EagerLoads<M> {
        let mut loads = self.eager_load.clone();
        if self.query.uses_write_connection() {
            loads = loads.on_writer();
        }
        loads
    }

    fn hydration(&self, connection: Connection) -> Hydration<M> {
        Hydration {
            inline_aggregates: Vec::new(),
            connection,
            casts: self.casts.clone(),
            eager: self.routed_eager_loads(),
            existence: self.existence_attributes.clone(),
            pivot: self.pivot,
            table: self.model_table,
        }
    }

    async fn get_models_using_transaction(
        mut self,
        mut transaction: Option<&mut crate::database::Transaction>,
        strict: bool,
        fallback_column: Option<query::Column>,
        hydrate: impl FnOnce(&mut [M], &Connection) -> DatabaseResult<()> + Send,
    ) -> DatabaseResult<Vec<M>> {
        if let Some(column) = fallback_column
            && !self.query.has_columns()
        {
            self.query = self.query.select([column]);
        }
        let (query, hydration) = self.into_hydration_query(true)?;
        if strict
            && transaction
                .as_deref()
                .is_some_and(|tx| !tx.belongs_to(&hydration.connection))
        {
            return Err(DatabaseError::InvalidQuery("模型Scope切换了事务连接"));
        }
        let mut models = hydration.rows(
            query
                .get_with_transaction(transaction.as_deref_mut())
                .await?,
        )?;
        hydrate(&mut models, &hydration.connection)?;
        let source = transaction
            .as_deref_mut()
            .filter(|tx| tx.belongs_to(&hydration.connection));
        super::concerns::has_events::retrieved_with_transaction(
            &mut models,
            &hydration.connection,
            source,
        )
        .await?;
        super::concerns::has_relationships::load_eager_with_transaction(
            hydration.eager,
            &mut models,
            transaction,
        )
        .await?;
        Ok(models)
    }

    #[track_caller]
    pub fn paginate(&self, per_page: u64) -> Paginate<Paginator<M>> {
        let query = self.snapshot_connection_query();
        let caller = std::panic::Location::caller();
        Paginate::new("page", move |links, requested| {
            Box::pin(with_query_caller(caller, async move {
                let page = OffsetPage::new(requested.as_deref(), per_page);
                query?.paginate_selected(page, links, |_, _| Ok(())).await
            }))
        })
    }

    pub(super) async fn paginate_selected(
        self,
        page: OffsetPage,
        links: Links,
        hydrate: impl FnOnce(&mut [M], &Connection) -> DatabaseResult<()>,
    ) -> DatabaseResult<Paginator<M>> {
        let (query, hydration, callbacks) = self.hydration_query()?;
        let (query, total) = query.numbered_page(&page).await?;
        let rows = match query {
            Some(query) => {
                query
                    .offset_page_rows(Some(M::metadata().primary_key))
                    .await?
            }
            None => Vec::new(),
        };
        let callbacks = if total == 0 { &[][..] } else { &callbacks };
        let models = Self::hydrate_offset_page(hydration, callbacks, rows, hydrate).await?;
        Ok(Paginator::from_model_query(
            models,
            total,
            page.number,
            page.size,
            links,
        ))
    }

    #[track_caller]
    pub fn paginate_with(
        self,
        options: PageOptions<'_>,
    ) -> impl Future<Output = DatabaseResult<Paginator<M>>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.paginate_hydrated(options, |_, _| Ok(())).await
        })
    }

    pub(super) fn select_page_columns(mut self, columns: &[&str]) -> Self {
        self.query = self.query.select_page_columns(columns);
        self
    }

    pub(super) async fn paginate_hydrated(
        self,
        mut options: PageOptions<'_>,
        hydrate: impl FnOnce(&mut [M], &Connection) -> DatabaseResult<()>,
    ) -> DatabaseResult<Paginator<M>> {
        options.per_page.get_or_insert(M::metadata().per_page);
        let (query, hydration, callbacks) = self.hydration_query()?;
        let name = options.page_name;
        let (rows, total, page, size) = query
            .length_aware_page_rows(options, Some(M::metadata().primary_key))
            .await?;
        let callbacks = if total == 0 { &[][..] } else { &callbacks };
        let models = Self::hydrate_offset_page(hydration, callbacks, rows, hydrate).await?;
        Ok(Paginator::from_model_query(
            models,
            total,
            page,
            size,
            Links::current(name),
        ))
    }

    #[track_caller]
    pub fn simple_paginate(&self, per_page: u64) -> Paginate<SimplePaginator<M>> {
        let query = self.snapshot_connection_query();
        let caller = std::panic::Location::caller();
        Paginate::new("page", move |links, requested| {
            Box::pin(with_query_caller(caller, async move {
                let page = OffsetPage::new(requested.as_deref(), per_page);
                query?
                    .simple_paginate_selected(page, links, |_, _| Ok(()))
                    .await
            }))
        })
    }

    pub(super) async fn simple_paginate_selected(
        self,
        page: OffsetPage,
        links: Links,
        hydrate: impl FnOnce(&mut [M], &Connection) -> DatabaseResult<()>,
    ) -> DatabaseResult<SimplePaginator<M>> {
        let (query, hydration, callbacks) = self.hydration_query()?;
        let rows = match query.lookahead_page(&page) {
            Some(query) => {
                query
                    .offset_page_rows(Some(M::metadata().primary_key))
                    .await?
            }
            None => Vec::new(),
        };
        let models = Self::hydrate_offset_page(hydration, &callbacks, rows, hydrate).await?;
        Ok(SimplePaginator::from_model_query(
            models,
            page.number,
            page.size,
            links,
        ))
    }

    #[track_caller]
    pub fn simple_paginate_with(
        self,
        options: PageOptions<'_>,
    ) -> impl Future<Output = DatabaseResult<SimplePaginator<M>>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.simple_paginate_hydrated(options, |_, _| Ok(())).await
        })
    }

    pub(super) async fn simple_paginate_hydrated(
        self,
        mut options: PageOptions<'_>,
        hydrate: impl FnOnce(&mut [M], &Connection) -> DatabaseResult<()>,
    ) -> DatabaseResult<SimplePaginator<M>> {
        options.per_page.get_or_insert(M::metadata().per_page);
        let (query, hydration, callbacks) = self.hydration_query()?;
        let page_name = options.page_name;
        let (rows, page, size) = query
            .simple_page_rows(options, Some(M::metadata().primary_key))
            .await?;
        let models = Self::hydrate_offset_page(hydration, &callbacks, rows, hydrate).await?;
        Ok(SimplePaginator::from_model_query(
            models,
            page,
            size,
            Links::current(page_name),
        ))
    }

    async fn hydrate_offset_page(
        hydration: Hydration<M>,
        callbacks: &[Arc<AfterQuery<M>>],
        rows: Vec<Row>,
        hydrate: impl FnOnce(&mut [M], &Connection) -> DatabaseResult<()>,
    ) -> DatabaseResult<Collection<M>> {
        let mut models = hydration.rows(rows)?;
        hydrate(&mut models, &hydration.connection)?;
        super::concerns::has_events::retrieved(&mut models, &hydration.connection).await?;
        load_eager(hydration.eager, &mut models).await?;
        run_after_query(callbacks, M::new_collection(models))
    }

    /// Streams hydrated models one at a time from separately fetched offset batches.
    #[track_caller]
    pub fn lazy(self, chunk_size: u64) -> DatabaseCursor<'static, M> {
        let caller = std::panic::Location::caller();
        let stream = query::flatten_batches(
            self.chunk_collections_using(chunk_size, None, true, |_, _| Ok(())),
            |models| models,
        );
        Box::pin(crate::database::events::stream_with_query_caller(
            caller, stream,
        ))
    }

    #[track_caller]
    pub fn lazy_by_id_column(
        self,
        chunk_size: u64,
        column: Option<&str>,
        alias: Option<&str>,
    ) -> DatabaseCursor<'static, M> {
        let caller = std::panic::Location::caller();
        let stream = self.lazy_by_key(chunk_size, column, alias, false);
        Box::pin(crate::database::events::stream_with_query_caller(
            caller, stream,
        ))
    }

    #[track_caller]
    pub fn lazy_by_id_desc(
        self,
        chunk_size: u64,
        column: Option<&str>,
        alias: Option<&str>,
    ) -> DatabaseCursor<'static, M> {
        let caller = std::panic::Location::caller();
        let stream = self.lazy_by_key(chunk_size, column, alias, true);
        Box::pin(crate::database::events::stream_with_query_caller(
            caller, stream,
        ))
    }

    pub(super) fn lazy_by_key(
        self,
        chunk_size: u64,
        column: Option<&str>,
        alias: Option<&str>,
        descending: bool,
    ) -> DatabaseCursor<'static, M> {
        let mut key = Self::chunk_key(column, alias, descending);
        key.lazy = true;
        query::flatten_batches(
            self.chunk_collections(chunk_size, Some(key), |_, _| Ok(())),
            |models| models,
        )
    }

    #[track_caller]
    pub fn chunk_map<T, Fut>(
        self,
        callback: impl FnMut(M) -> Fut,
        count: u64,
    ) -> impl Future<Output = DatabaseResult<crate::support::Collection<T>>>
    where
        Fut: Future<Output = DatabaseResult<T>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let rows = query::flatten_batches(
                self.chunk_collections(count, None, |_, _| Ok(())),
                |models| models,
            );
            query::map_chunk_rows(rows, callback).await
        })
    }

    /// Visits models with their keys from each hydrated batch.
    #[track_caller]
    pub fn each<Fut>(
        self,
        callback: impl FnMut(M, crate::support::ArrayKey) -> Fut,
        count: u64,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let batches = self
                .chunk_collections(count, None, |_, _| Ok(()))
                .map_ok(Collection::to_base);
            query::visit_batches(batches, |_, key| Ok(key), callback).await
        })
    }

    /// Visits models in ascending key order, with indices spanning all batches.
    #[track_caller]
    pub fn each_by_id<Fut>(
        self,
        callback: impl FnMut(M, i64) -> Fut,
        count: u64,
        column: Option<&str>,
        alias: Option<&str>,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let key = Self::chunk_key(column, alias, false);
            let batches = self
                .chunk_collections(count, Some(key), |_, _| Ok(()))
                .map_ok(Collection::to_base);
            query::visit_batches(
                batches,
                |batch, key| query::collection_chunk_index(batch, count, key),
                callback,
            )
            .await
        })
    }

    /// 应用模型作用域后，按需读取有序查询的非空偏移页。
    #[track_caller]
    pub fn chunk<T: FromRow + Send + 'static>(&self, size: u64) -> DatabaseCursor<'static, Vec<T>> {
        match self.snapshot_connection_query().and_then(Self::to_base) {
            Ok(query) => query.chunk(size),
            Err(error) => Box::pin(crate::stream::once(std::future::ready(Err(error)))),
        }
    }

    /// 应用模型作用域后，按整数键分批读取并解码结果。
    #[track_caller]
    pub fn chunk_by_id<T: FromRow + Send + 'static>(
        &self,
        size: u64,
        key: impl Into<query::Order>,
    ) -> DatabaseCursor<'static, Vec<T>> {
        match self.snapshot_connection_query().and_then(Self::to_base) {
            Ok(query) => query.chunk_by_id(size, key),
            Err(error) => Box::pin(crate::stream::once(std::future::ready(Err(error)))),
        }
    }

    /// 读取整数键分页，每次输出一个解码后的结果。
    #[track_caller]
    pub fn lazy_by_id<T: FromRow + Send + 'static>(
        &self,
        size: u64,
        key: impl Into<query::Order>,
    ) -> DatabaseCursor<'static, T> {
        query::flatten_batches(self.chunk_by_id(size, key), |rows| rows)
    }

    /// 用装配完成的模型集合调用回调，回调返回 false 时停止。
    #[track_caller]
    pub fn chunk_with<Fut>(
        self,
        count: u64,
        callback: impl FnMut(Collection<M>, u64) -> Fut,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.chunk_hydrated(count, None, |_, _| Ok(()), callback)
                .await
        })
    }

    /// Processes successive batches ordered by the model key or a projected key.
    #[track_caller]
    pub fn chunk_by_id_with<Fut>(
        self,
        count: u64,
        callback: impl FnMut(Collection<M>, u64) -> Fut,
        column: Option<&str>,
        alias: Option<&str>,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        self.ordered_chunk_by_id(count, callback, column, alias, false)
    }

    #[track_caller]
    pub fn chunk_by_id_desc<Fut>(
        self,
        count: u64,
        callback: impl FnMut(Collection<M>, u64) -> Fut,
        column: Option<&str>,
        alias: Option<&str>,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        self.ordered_chunk_by_id(count, callback, column, alias, true)
    }

    #[track_caller]
    pub fn ordered_chunk_by_id<Fut>(
        self,
        count: u64,
        callback: impl FnMut(Collection<M>, u64) -> Fut,
        column: Option<&str>,
        alias: Option<&str>,
        descending: bool,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let key = Self::chunk_key(column, alias, descending);
            self.chunk_hydrated(count, Some(key), |_, _| Ok(()), callback)
                .await
        })
    }

    pub(super) fn chunk_key(
        column: Option<&str>,
        alias: Option<&str>,
        descending: bool,
    ) -> query::ChunkKey {
        let primary_key = M::metadata().primary_key;
        query::ChunkKey {
            column: column.unwrap_or(primary_key).to_owned(),
            qualify_source: column.is_none(),
            alias: alias.or(column).unwrap_or(primary_key).into(),
            descending,
            lazy: false,
        }
    }

    pub(super) async fn chunk_hydrated<Fut>(
        self,
        count: u64,
        key: Option<query::ChunkKey>,
        hydrate: impl FnMut(&mut [M], &Connection) -> DatabaseResult<()> + Send,
        mut callback: impl FnMut(Collection<M>, u64) -> Fut,
    ) -> DatabaseResult<bool>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        let mut batches = self.chunk_collections(count, key, hydrate);
        let mut page = 1;
        while let Some(models) = batches.try_next().await? {
            if !callback(models, page).await? {
                return Ok(false);
            }
            page += 1;
        }
        Ok(true)
    }

    pub(super) fn chunk_collections<'a>(
        self,
        count: u64,
        key: Option<query::ChunkKey>,
        hydrate: impl FnMut(&mut [M], &Connection) -> DatabaseResult<()> + Send + 'a,
    ) -> DatabaseCursor<'a, Collection<M>> {
        self.chunk_collections_using(count, key, false, hydrate)
    }

    pub(super) fn chunk_collections_using<'a>(
        self,
        count: u64,
        key: Option<query::ChunkKey>,
        lazy_offset: bool,
        mut hydrate: impl FnMut(&mut [M], &Connection) -> DatabaseResult<()> + Send + 'a,
    ) -> DatabaseCursor<'a, Collection<M>> {
        Box::pin(async_stream::try_stream! {
            let (mut query, hydration, callbacks) = self.hydration_query()?;
            let hydration = &hydration;
            let callbacks = callbacks.as_slice();
            let mut hydrate_batch = |rows| {
                let prepared = hydration.rows(rows).and_then(|mut models| {
                    hydrate(&mut models, &hydration.connection)?;
                    Ok(models)
                });
                async move {
                    let mut models = prepared?;
                    super::concerns::has_events::retrieved(&mut models, &hydration.connection).await?;
                    load_eager(hydration.eager.clone(), &mut models).await?;
                    run_after_query(callbacks, M::new_collection(models))
                }
            };
            if let Some(key) = key {
                let alias = key.alias.clone();
                let mut pages = query.chunk_id_pages_with(count, key, move |rows| {
                    let raw_last_id = if callbacks.is_empty() {
                        rows.last().and_then(|row| row.get(&alias)).cloned()
                    } else {
                        None
                    };
                    let hydrate = hydrate_batch(rows);
                    let alias = alias.clone();
                    async move {
                        let models = hydrate.await?;
                        let last_id = if callbacks.is_empty() {
                            raw_last_id
                        } else {
                            models.iter().last().and_then(|model| model.get_raw_original(&alias)).cloned()
                        };
                        let length = models.len();
                        Ok((models, length, last_id))
                    }
                });
                while let Some(models) = pages.try_next().await? {
                    yield models;
                }
            } else {
                let mut pages = query.chunk_pages_with(
                    count,
                    lazy_offset,
                    Some(M::metadata().primary_key),
                    move |rows| {
                        let hydrate = hydrate_batch(rows);
                        async move {
                            let models = hydrate.await?;
                            let length = models.len();
                            Ok((models, length))
                        }
                    },
                );
                while let Some(models) = pages.try_next().await? {
                    yield models;
                }
            }
        })
    }

    /// 捕获查询连接和作用域，逐行装配模型。预加载关系时使用批量查询。
    #[track_caller]
    pub fn cursor(&self) -> DatabaseCursor<'static, M> {
        let source = if self.eager_load.has_loads() {
            Err(DatabaseError::InvalidQuery(
                "模型游标逐行读取，请使用批量查询预加载关系",
            ))
        } else {
            self.snapshot_connection_query()
                .and_then(Self::hydration_query)
        };
        let stream = crate::database::events::stream_with_query_caller(
            std::panic::Location::caller(),
            Self::stream_hydrated_cursor(source, |_, _| Ok(())),
        );
        Box::pin(crate::database::events::stream_in_query_scope(stream))
    }

    pub(super) fn cursor_hydrated<'a>(
        self,
        hydrate: impl FnMut(&mut M, &Connection) -> DatabaseResult<()> + Send + 'a,
    ) -> DatabaseCursor<'a, M> {
        Self::stream_hydrated_cursor(self.hydration_query(), hydrate)
    }

    fn stream_hydrated_cursor<'a>(
        source: DatabaseResult<HydratedQuery<M>>,
        mut hydrate: impl FnMut(&mut M, &Connection) -> DatabaseResult<()> + Send + 'a,
    ) -> DatabaseCursor<'a, M> {
        Box::pin(async_stream::try_stream! {
            let (query, hydration, callbacks) = source?;
            let mut rows = query.cursor_rows();
            while let Some(row) = rows.try_next().await? {
                let mut model = hydration.row(row)?;
                hydrate(&mut model, &hydration.connection)?;
                super::concerns::has_events::retrieved(
                    std::slice::from_mut(&mut model),
                    &hydration.connection,
                ).await?;
                let models = run_after_query(&callbacks, M::new_collection(vec![model]))?;
                if let Some(model) = models.into_iter().next() {
                    yield model;
                }
            }
        })
    }

    #[track_caller]
    pub fn cursor_paginate(&self, per_page: u64) -> Paginate<CursorPaginator<M>> {
        let query = self.snapshot_connection_query();
        let caller = std::panic::Location::caller();
        Paginate::new("cursor", move |links, requested| {
            Box::pin(with_query_caller(caller, async move {
                let (query, hydration, callbacks) = query?.hydration_query()?;
                let page = query
                    .cursor_window_rows(
                        per_page.max(1),
                        &["*"],
                        query::CursorSelection::Text(requested),
                        Some(M::metadata().primary_key),
                    )
                    .await?;
                Self::hydrate_cursor_page(hydration, &callbacks, page, links, |_, _| Ok(())).await
            }))
        })
    }

    #[track_caller]
    pub fn cursor_paginate_with(
        self,
        options: CursorOptions<'_>,
    ) -> impl Future<Output = DatabaseResult<CursorPaginator<M>>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.cursor_paginate_hydrated(options, |_, _| Ok(())).await
        })
    }

    pub(super) async fn cursor_paginate_hydrated(
        self,
        mut options: CursorOptions<'_>,
        hydrate: impl FnOnce(&mut [M], &Connection) -> DatabaseResult<()>,
    ) -> DatabaseResult<CursorPaginator<M>> {
        options.per_page.get_or_insert(M::metadata().per_page);
        let (query, hydration, callbacks) = self.hydration_query()?;
        let cursor_name = options.cursor_name;
        let page = query
            .cursor_page_rows(options, Some(M::metadata().primary_key))
            .await?;
        Self::hydrate_cursor_page(
            hydration,
            &callbacks,
            page,
            Links::current(cursor_name),
            hydrate,
        )
        .await
    }

    async fn hydrate_cursor_page(
        hydration: Hydration<M>,
        callbacks: &[Arc<AfterQuery<M>>],
        page: query::CursorPage,
        links: Links,
        hydrate: impl FnOnce(&mut [M], &Connection) -> DatabaseResult<()>,
    ) -> DatabaseResult<CursorPaginator<M>> {
        let key_kinds: BTreeMap<_, _> = if let Some(row) = page.rows.first().filter(|_| page.typed)
        {
            page.keys
                .iter()
                .filter_map(|key| {
                    row.cursor_kind(&key.output)
                        .map(|kind| (key.output.as_str(), kind))
                })
                .collect()
        } else {
            BTreeMap::new()
        };
        let validate_rows = if page.typed { u64::MAX } else { page.size };
        let raw_keys = callbacks.is_empty().then(|| {
            page.rows
                .iter()
                .map(|row| {
                    page.keys
                        .iter()
                        .filter_map(|key| {
                            row.get(&key.output)
                                .cloned()
                                .map(|value| (key.output.as_str(), value))
                        })
                        .collect::<BTreeMap<_, _>>()
                })
                .collect::<Vec<_>>()
        });
        let rows = if callbacks.is_empty() && !page.hidden_order_columns.is_empty() {
            page.rows
                .into_iter()
                .map(|row| {
                    let mut columns = row.into_columns()?;
                    columns.retain(|(name, _)| !page.hidden_order_columns.contains(name));
                    Ok(Row::from_columns(columns))
                })
                .collect::<DatabaseResult<_>>()?
        } else {
            page.rows
        };
        let mut models = hydration.rows(rows)?;
        hydrate(&mut models, &hydration.connection)?;
        super::concerns::has_events::retrieved(&mut models, &hydration.connection).await?;
        load_eager(hydration.eager, &mut models).await?;
        if let Some(raw_keys) = raw_keys {
            // 关联水合会把 Pivot 投影移出模型，游标仍使用查询返回的排序值。
            query::validate_cursor_keys(
                raw_keys.iter(),
                validate_rows,
                &page.keys,
                |keys, name| keys.get(name),
            )?;
            let mut paginator = CursorPaginator::from_ordered(
                models.into_iter().zip(raw_keys).collect(),
                page.size,
                links,
                page.cursor,
                |(_, keys), next| {
                    query::make_cursor(
                        |name| keys.get(name),
                        |name| key_kinds.get(name).copied(),
                        &page.keys,
                        next,
                    )
                },
            )?
            .map(|(model, _)| model);
            paginator.apply_model_collection();
            return Ok(paginator);
        }
        let models: Vec<_> = run_after_query(callbacks, M::new_collection(models))?
            .into_iter()
            .collect();
        query::validate_cursor_keys(models.iter(), validate_rows, &page.keys, M::get_attribute)?;
        let paginator =
            CursorPaginator::from_ordered(models, page.size, links, page.cursor, |model, next| {
                query::make_cursor(
                    |name| model.get_attribute(name),
                    |name| key_kinds.get(name).copied(),
                    &page.keys,
                    next,
                )
            })?;
        if page.hidden_order_columns.is_empty() {
            return Ok(paginator);
        }
        Ok(paginator.map(|mut model| {
            let state = model.state_mut();
            for column in &page.hidden_order_columns {
                state.attributes.remove(column);
                state.original.remove(column);
            }
            model
        }))
    }

    fn hydration_query(self) -> DatabaseResult<HydratedQuery<M>> {
        let mut scoped = self.apply_default_counts()?.apply_scopes()?;
        let callbacks = mem::take(&mut scoped.after_query);
        let (query, hydration) = scoped.into_hydration_query(true)?;
        Ok((query, hydration, callbacks))
    }

    fn into_hydration_query(
        mut self,
        inline: bool,
    ) -> DatabaseResult<(query::Builder<'static>, Hydration<M>)> {
        let connection = self.bind_source_connection()?;
        let mut eager = self.take_eager_load();
        if self.query.uses_write_connection() {
            eager = eager.on_writer();
        }
        let existence = self.take_existence_attributes();
        let casts = mem::take(&mut self.casts);
        let pivot = self.pivot;
        let table = self.model_table;
        let parent_table = self.table_name().to_owned();
        let query = self.get_query();
        let (query, inline_aggregates) = if inline && query.supports_correlated_aggregate() {
            eager.inline_aggregates(query, &connection, &parent_table)?
        } else {
            (query, Vec::new())
        };
        Ok((
            query,
            Hydration {
                inline_aggregates,
                connection,
                casts,
                eager,
                existence,
                pivot,
                table,
            },
        ))
    }

    async fn model_value(self, column: query::Column) -> DatabaseResult<Value> {
        let attribute = value_attribute(&column)?;
        self.value_models(column, 1)
            .await?
            .into_iter()
            .next()
            .map(|model| model.get_attribute_value(&attribute))
            .transpose()
            .map(|value| value.flatten().unwrap_or(Value::Null))
    }

    /// 注册在 pluck 取值及模型转换完成后执行的回调。
    #[must_use]
    pub fn after_pluck(
        mut self,
        callback: impl Fn(Vec<Value>) -> DatabaseResult<Vec<Value>> + Send + Sync + 'static,
    ) -> Self {
        self.after_pluck.push(Arc::new(callback));
        self
    }

    /// 按查询顺序读取单列，应用该列的模型访问器或转换。
    #[track_caller]
    pub fn pluck_values(
        self,
        column: impl Into<query::Column>,
    ) -> impl Future<Output = DatabaseResult<Vec<Value>>> {
        let column = column.into();
        with_query_caller(std::panic::Location::caller(), async move {
            let mut scoped = self.apply_default_counts()?.apply_scopes()?;
            let callbacks = mem::take(&mut scoped.after_pluck);
            let projected = scoped.query.has_columns();
            if !projected {
                scoped.query = scoped.query.select([column.clone()]);
            }
            let (mut query, hydration) = scoped.into_hydration_query(false)?;
            let rows = query.execute_rows().await?;
            let mut raw = Vec::with_capacity(rows.len());
            let mut name = None;
            for row in rows {
                let (output, value) = pluck_model_column(&row, &column, projected, 0)?;
                name.get_or_insert_with(|| output.clone());
                raw.push(value.clone());
            }
            let mut values = query.apply_after_pluck(raw)?;
            if let Some(name) = name {
                for value in &mut values {
                    let raw = mem::replace(value, Value::Null);
                    *value = hydration.pluck_value(name.clone(), raw).await?;
                }
            }
            for callback in callbacks {
                values = callback(values)?;
            }
            Ok(values)
        })
    }

    /// 按查询顺序读取模型主键，沿用单列读取的作用域、转换和回调。
    #[track_caller]
    pub fn model_keys(self) -> impl Future<Output = DatabaseResult<Vec<Value>>> {
        let column =
            query::Column::Identifier(self.qualify_query_column(M::metadata().primary_key));
        self.pluck_values(column)
    }

    /// 注册在键控取值及模型转换完成后执行的回调。
    #[must_use]
    pub fn after_keyed_pluck(
        mut self,
        callback: impl Fn(ValueCollection<Value>) -> DatabaseResult<ValueCollection<Value>>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.after_keyed_pluck.push(Arc::new(callback));
        self
    }

    /// 以指定列为键读取值，同键使用查询顺序中的最后一个值。
    #[track_caller]
    pub fn pluck_keyed(
        self,
        column: impl Into<query::Column>,
        key: impl Into<query::Column>,
    ) -> impl Future<Output = DatabaseResult<ValueCollection<Value>>> {
        let columns = [column.into(), key.into()];
        with_query_caller(std::panic::Location::caller(), async move {
            let mut scoped = self.apply_default_counts()?.apply_scopes()?;
            let callbacks = mem::take(&mut scoped.after_keyed_pluck);
            let projected = scoped.query.has_columns();
            if !projected {
                scoped.query = scoped.query.select(columns.clone());
            }
            let (mut query, hydration) = scoped.into_hydration_query(false)?;
            let mut raw = ValueCollection::new();
            let rows = query.execute_rows().await?;
            let mut name = None;
            for row in rows {
                let (output, value) = pluck_model_column(&row, &columns[0], projected, 0)?;
                let (_, key) = pluck_model_column(&row, &columns[1], projected, 1)?;
                name.get_or_insert_with(|| output.clone());
                raw.put(
                    crate::database::value::pluck_array_key(key.clone())?,
                    value.clone(),
                );
            }
            let mut values = ValueCollection::new();
            let raw = query.apply_after_keyed_pluck(raw)?;
            if let Some(name) = name {
                for (key, value) in raw {
                    values.put(key, hydration.pluck_value(name.clone(), value).await?);
                }
            }
            for callback in callbacks {
                values = callback(values)?;
            }
            Ok(values)
        })
    }

    /// 借用查询读取唯一匹配模型，并在预加载前检查匹配数量。
    #[track_caller]
    pub fn sole(&self) -> impl Future<Output = DatabaseResult<M>> + Send + use<M, Mode> {
        let query = self.prepare_read(|query| Ok(query.limit(2)));
        with_query_caller(std::panic::Location::caller(), async move {
            let models = query?
                .get_scoped_collection(None, false, None, |models, _| {
                    super::relations::ensure_sole::<M>(models.len())
                })
                .await?;
            super::relations::sole_match(models.into_iter().collect())
        })
    }

    query_callers! {
    pub async fn sole_value(self, column: impl Into<query::Column>) -> DatabaseResult<Value> {
        let column = column.into();
        let attribute = value_attribute(&column)?;
        super::relations::sole_match(self.value_models(column, 2).await?.into_iter().collect())?
            .get_attribute_value(&attribute)
            .map(|value| value.unwrap_or(Value::Null))
    }

    pub async fn value_or_fail(self, column: impl Into<query::Column>) -> DatabaseResult<Value> {
        let column = column.into();
        let attribute = value_attribute(&column)?;
        self.value_models(column, 1)
            .await?
            .into_iter()
            .next()
            .ok_or(DatabaseError::ModelNotFound(M::metadata().table))?
            .get_attribute_value(&attribute)
            .map(|value| value.unwrap_or(Value::Null))
    }
    }

    async fn value_models(
        self,
        mut column: query::Column,
        limit: u64,
    ) -> DatabaseResult<Collection<M>> {
        let declared = M::__declared_columns();
        if !declared.is_empty() {
            column.map_identifiers(&|name| *name = self.qualify_column(name));
        }
        // 声明列的访问器可以读取已水合的其他模型字段。
        let uses_model_columns = matches!(&column, query::Column::Identifier(name)
            if declared.iter().any(|column| *name == self.qualify_column(column)));
        self.limit(limit)
            .get_collection_using_transaction(
                None,
                false,
                (!uses_model_columns).then_some(column),
                |_, _| Ok(()),
            )
            .await
    }

    /// 捕获查询及连接，读取首个匹配模型。
    #[track_caller]
    pub fn first(&self) -> impl Future<Output = DatabaseResult<Option<M>>> + Send + use<M, Mode> {
        Self::read_first_model(self.prepare_read(|query| Ok(query.limit(1))))
    }

    #[track_caller]
    fn into_first(self) -> impl Future<Output = DatabaseResult<Option<M>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            Ok(self.limit(1).get_collection().await?.into_iter().next())
        })
    }

    /// 添加比较条件并返回当前排序下的首条匹配记录。
    #[track_caller]
    pub fn first_where(
        mut self,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> impl Future<Output = DatabaseResult<Option<M>>> {
        self.r#where(column, operator, value);
        self.into_first()
    }

    /// 添加一组嵌套条件并返回当前排序下的首条匹配记录。
    #[track_caller]
    pub fn first_where_nested(
        mut self,
        configure: impl FnOnce(query::Conditions) -> query::Conditions,
    ) -> impl Future<Output = DatabaseResult<Option<M>>> {
        self.where_nested(configure);
        self.into_first()
    }

    pub(super) async fn first_hydrated(
        self,
        hydrate: impl FnOnce(&mut [M], &Connection) -> DatabaseResult<()> + Send,
    ) -> DatabaseResult<Option<M>> {
        let models = self
            .limit(1)
            .apply_default_counts()?
            .apply_scopes()?
            .get_models_using_transaction(None, false, None, hydrate)
            .await?;
        Ok(models.into_iter().next())
    }

    #[track_caller]
    pub fn first_or_fail(&self) -> impl Future<Output = DatabaseResult<M>> + Send + use<M, Mode> {
        let model = self.first();
        async move {
            model
                .await?
                .ok_or(DatabaseError::ModelNotFound(M::metadata().table))
        }
    }

    #[track_caller]
    pub fn first_or<T, Fut>(
        self,
        callback: impl FnOnce() -> Fut,
    ) -> impl Future<Output = DatabaseResult<crate::database::query::FindOr<T, M>>>
    where
        Fut: Future<Output = DatabaseResult<T>>,
    {
        use crate::database::query::FindOr;
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            match self.into_first().await? {
                Some(model) => Ok(FindOr::Found(model)),
                None => callback().await.map(FindOr::Callback),
            }
        })
    }

    /// 根据与模型主键兼容的值或表达式查找第一个匹配模型。
    #[track_caller]
    pub fn find<K: IntoColumnOperand<M::Key, Kind>, Kind>(
        &self,
        key: K,
    ) -> impl Future<Output = DatabaseResult<Option<M>>> + Send + use<M, Mode, K, Kind> {
        let key = key.into_operand();
        let prepared = self.prepare_read(|query| {
            let column = query.qualify_query_column(M::metadata().primary_key);
            Ok(query.filter(query::col(column).eq(key?)).limit(1))
        });
        Self::read_first_model(prepared)
    }

    /// 根据与模型主键兼容的值或表达式查找模型，缺失时返回错误。
    #[track_caller]
    pub fn find_or_fail<K: IntoColumnOperand<M::Key, Kind>, Kind>(
        &self,
        key: K,
    ) -> impl Future<Output = DatabaseResult<M>> + Send + use<M, Mode, K, Kind> {
        let model = self.find(key);
        async move {
            model
                .await?
                .ok_or(DatabaseError::ModelNotFound(M::metadata().table))
        }
    }

    /// 根据数据库值查找模型，应用动态主键转换。
    #[track_caller]
    pub fn find_value<K: TryInto<Value, Error: Into<DatabaseError>>>(
        &self,
        key: K,
    ) -> impl Future<Output = DatabaseResult<Option<M>>> + Send + use<M, Mode, K> {
        let prepared = self.prepare_read(|mut query| {
            query.where_key(key.try_into().map_err(Into::<DatabaseError>::into)?);
            Ok(query.limit(1))
        });
        Self::read_first_model(prepared)
    }

    /// 根据数据库值查找模型，缺失时返回错误。
    #[track_caller]
    pub fn find_value_or_fail<K: TryInto<Value, Error: Into<DatabaseError>>>(
        &self,
        key: K,
    ) -> impl Future<Output = DatabaseResult<M>> + Send + use<M, Mode, K> {
        let model = self.find_value(key);
        async move {
            model
                .await?
                .ok_or(DatabaseError::ModelNotFound(M::metadata().table))
        }
    }

    #[track_caller]
    fn read_first_model(
        query: DatabaseResult<Self>,
    ) -> impl Future<Output = DatabaseResult<Option<M>>> + Send + use<M, Mode> {
        let models = Self::read_prepared_collection(query);
        async move { Ok(models.await?.into_iter().next()) }
    }

    #[track_caller]
    pub fn find_or<T, Fut>(
        mut self,
        key: impl TryInto<Value, Error: Into<DatabaseError>>,
        callback: impl FnOnce() -> Fut,
    ) -> impl Future<Output = DatabaseResult<crate::database::query::FindOr<T, M>>>
    where
        Fut: Future<Output = DatabaseResult<T>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.where_key(key.try_into().map_err(Into::<DatabaseError>::into)?);
            self.first_or(callback).await
        })
    }

    /// 借用查询并按当前顺序返回指定主键的模型列表。
    #[track_caller]
    pub fn find_many<K>(
        &self,
        keys: K,
    ) -> impl Future<Output = DatabaseResult<Vec<M>>> + Send + use<M, Mode, K>
    where
        K: IntoIterator<Item: Borrow<M::Key> + TryInto<Value, Error: Into<DatabaseError>>>,
    {
        let keys = bind_model_keys(keys);
        let prepared = self.prepare_read(|query| {
            let column = query.qualify_query_column(M::metadata().primary_key);
            Ok(query.filter(query::col(column).is_in(keys?)))
        });
        let models = Self::read_prepared_collection(prepared);
        async move { Ok(models.await?.into_iter().collect()) }
    }

    /// 按动态主键列表读取模型集合并保留集合键。
    #[track_caller]
    pub fn find_many_collection(
        self,
        keys: impl IntoIterator<Item: TryInto<Value, Error: Into<DatabaseError>>>,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        let keys = bind_model_keys(keys);
        with_query_caller(std::panic::Location::caller(), async move {
            self.find_bound_keys(keys?).await
        })
    }

    /// 查询已转换为数据库值的主键列表。可直接传入 `&[]` 或混合类型的值。
    #[track_caller]
    pub fn find_many_values(
        self,
        keys: &[Value],
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        self.find_many_collection(keys)
    }

    /// 要求结果行数与去重后的主键数一致，允许使用自定义查询投影。
    #[track_caller]
    pub fn find_many_or_fail(
        self,
        keys: impl IntoIterator<Item: TryInto<Value, Error: Into<DatabaseError>>>,
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        let keys = bind_model_keys(keys);
        with_query_caller(std::panic::Location::caller(), async move {
            let keys = keys?;
            let distinct: HashSet<_> = keys
                .iter()
                .cloned()
                .map(|key| match string_key(key) {
                    Value::Text(key) => key.into_bytes(),
                    Value::Bytes(key) => key,
                    Value::Null => Vec::new(),
                    _ => unreachable!("主键应已转换为字符串"),
                })
                .collect();
            let models = self.find_bound_keys(keys).await?;
            if models.len() != distinct.len() {
                return Err(DatabaseError::ModelNotFound(M::metadata().table));
            }
            Ok(models)
        })
    }

    /// 要求已转换为数据库值的每个去重主键均存在。
    #[track_caller]
    pub fn find_many_values_or_fail(
        self,
        keys: &[Value],
    ) -> impl Future<Output = DatabaseResult<Collection<M>>> {
        self.find_many_or_fail(keys)
    }

    async fn find_bound_keys(mut self, keys: Vec<Value>) -> DatabaseResult<Collection<M>> {
        if keys.is_empty() {
            return Ok(M::new_collection(Vec::new()));
        }
        self.where_key(keys);
        self.get_collection().await
    }

    /// 按单个主键或主键列表查询，要求恰有一条符合当前查询条件的记录。
    #[track_caller]
    pub fn find_sole(mut self, key: impl Into<Key>) -> impl Future<Output = DatabaseResult<M>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.where_key(key);
            self.sole().await
        })
    }

    #[track_caller]
    fn update_attributes(
        self,
        attributes: Attributes,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let mut attributes = attributes;
            self.add_updated_at(&mut attributes).await?;
            self.scoped()?.0.update(attributes).await
        })
    }

    /// 更新当前查询选中的模型行，支持 JSON 路径和数据库计算表达式。
    #[track_caller]
    pub fn update_values(
        self,
        values: impl Into<query::Values>,
    ) -> impl Future<Output = DatabaseResult<u64>> + Send {
        self.update_value_assignments(values.into(), Vec::new())
    }

    #[track_caller]
    pub(super) fn update_value_assignments(
        self,
        mut values: query::Values,
        arithmetic: Vec<query::ColumnArithmetic>,
    ) -> impl Future<Output = DatabaseResult<u64>> + Send {
        with_query_caller(std::panic::Location::caller(), async move {
            if values.is_empty() && arithmetic.is_empty() {
                return Ok(0);
            }
            super::persistence::check_update_columns::<M>(
                values
                    .columns()
                    .chain(arithmetic.iter().map(|step| step.column)),
                &self.casts,
            )?;
            if let Some(column) = M::metadata().updated_at {
                let qualified = self.qualify_query_column(column);
                if !values
                    .columns()
                    .any(|name| name == column || name == qualified)
                    && !arithmetic.iter().any(|step| step.column == column)
                {
                    values = values.set(column, self.update_timestamp(column).await?);
                }
            }
            let (query, connection) = self.scoped()?;
            let values = values.with_arithmetic(&connection, arithmetic)?;
            query
                .model_update_target(M::metadata().primary_key)?
                .update_values(values)
                .await
        })
    }

    /// 按模型配置补齐缺失的时间戳和唯一标识，冲突时保留显式更新表达式。
    #[track_caller]
    pub fn upsert_values(
        &self,
        rows: impl query::IntoRows,
        unique_by: impl IntoIterator<Item = impl Into<query::Column>>,
        updates: impl query::IntoUpdates,
    ) -> DatabaseFuture<'static, DatabaseResult<u64>> {
        let mut rows = rows.into_rows();
        if rows.is_empty() {
            return Box::pin(async { Ok(0) });
        }
        let keys: Vec<query::Column> = unique_by.into_iter().map(Into::into).collect();
        let mut updates = updates.into_updates();
        let snapshot = self.snapshot_connection_query();
        Box::pin(with_query_caller(
            std::panic::Location::caller(),
            async move {
                let query = snapshot?;
                let metadata = M::metadata();
                let model = query.make_with_attributes(Attributes::new())?;
                if model.uses_unique_ids_for_instance() {
                    for &column in model.unique_ids_for_instance() {
                        for row in &mut rows {
                            if row.get(column).is_none() {
                                let id = model.new_unique_id()?.map_or(Value::Null, Value::Text);
                                *row = mem::take(row).set(column, id);
                            }
                        }
                    }
                }
                let (base, connection) = query.scoped()?;
                if metadata.created_at.is_some() || metadata.updated_at.is_some() {
                    let now = timestamp(&connection, metadata.date_format)?;
                    for row in &mut rows {
                        for column in [metadata.created_at, metadata.updated_at]
                            .into_iter()
                            .flatten()
                        {
                            if row.get(column).is_none() {
                                *row = mem::take(row).set(column, now.clone());
                            }
                        }
                    }
                    if let Some(column) = metadata.updated_at
                        && updates.get(column).is_none()
                    {
                        updates = updates.set(column, query::excluded(column));
                    }
                }
                base.upsert(rows, keys, updates).await
            },
        ))
    }

    /// 以属性映射写入，省略更新列时使用首行的字段。
    #[track_caller]
    pub fn upsert(
        self,
        mut rows: Vec<Attributes>,
        unique_by: &[&str],
        update: Option<&[&str]>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(std::panic::Location::caller(), async move {
            let Some(first) = rows.first() else {
                return Ok(0);
            };
            let mut columns: Vec<String> = update.map_or_else(
                || first.keys().cloned().collect(),
                |columns| columns.iter().map(|column| (*column).into()).collect(),
            );
            let metadata = M::metadata();
            let timestamp = if metadata.created_at.is_some() || metadata.updated_at.is_some() {
                Some(timestamp(&self.source_connection()?, metadata.date_format)?)
            } else {
                None
            };
            if let Some(column) = metadata.updated_at
                && !columns.iter().any(|candidate| candidate == column)
            {
                columns.push(column.into());
            }
            let model = self.make_with_attributes(Attributes::new())?;
            if model.uses_unique_ids_for_instance() {
                for &column in model.unique_ids_for_instance() {
                    for row in &mut rows {
                        if !row.contains_key(column) {
                            let id = model.new_unique_id()?;
                            row.insert(column.into(), id.map_or(Value::Null, Value::Text));
                        }
                    }
                }
            }
            for row in &mut rows {
                if let Some(time) = &timestamp {
                    for column in [metadata.created_at, metadata.updated_at]
                        .into_iter()
                        .flatten()
                    {
                        row.entry(column.into()).or_insert_with(|| time.clone());
                    }
                }
            }
            let columns: Vec<&str> = columns.iter().map(String::as_str).collect();
            self.scoped()?
                .0
                .upsert(&rows, unique_by, Some(&columns))
                .await
        })
    }

    /// 批量更新时间列。列列表为空时使用模型的默认更新时间列。
    /// 模型未配置默认更新时间列时返回 `None`。
    #[track_caller]
    pub fn touch(self, columns: &[&str]) -> impl Future<Output = DatabaseResult<Option<u64>>> {
        with_query_caller(std::panic::Location::caller(), async move {
            let metadata = M::metadata();
            let columns = if columns.is_empty() {
                let Some(column) = metadata.updated_at.as_ref() else {
                    return Ok(None);
                };
                std::slice::from_ref(column)
            } else {
                columns
            };
            let time = timestamp(&self.source_connection()?, metadata.date_format)?;
            let attributes: Attributes = columns
                .iter()
                .map(|&column| (column.into(), time.clone()))
                .collect();
            self.scoped()?.0.update(attributes).await.map(Some)
        })
    }

    #[track_caller]
    pub fn increment(
        self,
        column: &str,
        amount: impl Into<Value>,
        extra: Attributes,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.increment_each(Attributes::from([(column.into(), amount.into())]), extra)
                .await
        })
    }

    #[track_caller]
    pub fn increment_each(
        self,
        columns: Attributes,
        mut extra: Attributes,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.add_updated_at(&mut extra).await?;
            self.scoped()?.0.increment_each(columns, extra).await
        })
    }

    #[track_caller]
    pub fn decrement(
        self,
        column: &str,
        amount: impl Into<Value>,
        extra: Attributes,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.decrement_each(Attributes::from([(column.into(), amount.into())]), extra)
                .await
        })
    }

    #[track_caller]
    pub fn decrement_each(
        self,
        columns: Attributes,
        mut extra: Attributes,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.add_updated_at(&mut extra).await?;
            self.scoped()?.0.decrement_each(columns, extra).await
        })
    }

    async fn add_updated_at(&self, attributes: &mut Attributes) -> DatabaseResult<()> {
        if let Some(column) = M::metadata().updated_at {
            let qualified_column = self.qualify_query_column(column);
            let explicit = attributes.remove(column);
            if attributes.contains_key(&qualified_column) {
                return Ok(());
            }
            if let Some(value) = explicit {
                attributes.insert(qualified_column, value);
                return Ok(());
            }
            attributes.insert(qualified_column, self.update_timestamp(column).await?);
        }
        Ok(())
    }

    pub(super) async fn update_timestamp(&self, column: &str) -> DatabaseResult<Value> {
        let mut time = timestamp(&self.source_connection()?, M::metadata().date_format)?;
        if M::attribute(column).is_some_and(|attribute| attribute.set.is_some())
            || super::casts::cast_for::<M>(column, &self.casts).is_some()
        {
            let mut model = self.make_with_attributes(Attributes::new())?;
            model
                .set_attribute_value_async(column, time.clone())
                .await?;
            if let Some(value) = model.state().attributes.get(column) {
                time = value.clone();
            }
        }
        Ok(time)
    }

    /// 注册普通删除的替代操作。再次注册时替换此前的回调。
    #[must_use]
    pub fn on_delete<Fut>(
        mut self,
        callback: impl Fn(Builder<'static, M>) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = DatabaseResult<u64>> + Send + 'static,
    {
        self.on_delete = Some(Arc::new(move |query| Box::pin(callback(query))));
        self
    }

    #[track_caller]
    pub fn delete(mut self) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(std::panic::Location::caller(), async move {
            if let Some(callback) = self.on_delete.take() {
                return callback(self.into_builder()).await;
            }
            if let Some(column) = M::metadata().deleted_at {
                let time = timestamp(&self.source_connection()?, M::metadata().date_format)?;
                let column = self.qualify_query_column(column);
                return self
                    .update_attributes(Attributes::from([(column, time)]))
                    .await;
            }
            self.delete_target()?.delete().await
        })
    }

    #[track_caller]
    pub fn restore(mut self) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(std::panic::Location::caller(), async move {
            let column = M::metadata()
                .deleted_at
                .ok_or_else(soft_deletes::unsupported)?;
            if matches!(self.trashed, Trashed::Exclude) {
                self = self.with_trashed();
            }
            let column = self.qualify_query_column(column);
            self.update_attributes(Attributes::from([(column, Value::Null)]))
                .await
        })
    }

    #[track_caller]
    pub fn force_delete(mut self) -> impl Future<Output = DatabaseResult<u64>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.scopes.clear();
            if matches!(self.trashed, Trashed::Exclude) {
                self = self.with_trashed();
            }
            self.delete_target()?.delete().await
        })
    }

    fn delete_target(self) -> DatabaseResult<query::Builder<'static>> {
        let bound_relation = self.relation_creation.is_some()
            || TypeId::of::<Mode>() == TypeId::of::<RelationQueryMode>()
            || self.child_descriptor.is_some();
        let (query, _) = self.scoped()?;
        if bound_relation {
            return query.model_update_target(M::metadata().primary_key);
        }
        Ok(query)
    }
}

impl<M: Model> Builder<'static, M> {
    #[track_caller]
    pub fn count(self, column: &str) -> impl Future<Output = DatabaseResult<u64>> {
        self.count_column(column)
    }

    query_callers! {
    /// 通过模型取值，保留访问器、类型转换、检索事件及全局作用域。
    pub async fn value(self, column: impl Into<query::Column>) -> DatabaseResult<Value> {
        self.model_value(column.into()).await
    }
    }

    /// 按查询顺序读取单列，应用该列的模型访问器或转换。
    #[track_caller]
    pub fn pluck(
        self,
        column: impl Into<query::Column>,
    ) -> impl Future<Output = DatabaseResult<Vec<Value>>> {
        self.pluck_values(column)
    }

    #[track_caller]
    pub fn create(self, attributes: Attributes) -> impl Future<Output = DatabaseResult<M>> {
        self.create_attributes(attributes)
    }

    #[track_caller]
    pub fn update(self, attributes: Attributes) -> impl Future<Output = DatabaseResult<u64>> {
        self.update_attributes(attributes)
    }
}

impl<M: Model> DeclaredBuilder<M> {
    /// 统计模型查询返回的行。按指定列计数时使用 `count_column`。
    #[track_caller]
    pub fn count(&self) -> impl Future<Output = DatabaseResult<u64>> + use<M> {
        self.count_rows()
    }

    /// 返回第一行的列值。声明列保留空记录与 SQL NULL 的区别。
    #[track_caller]
    pub fn value<C: DeclaredProjection<M>>(
        &self,
        column: C,
    ) -> impl Future<Output = DatabaseResult<C::First>> + use<M, C> {
        let query = self.snapshot_connection_query();
        let column = column.into();
        with_query_caller(std::panic::Location::caller(), async move {
            let query = query?;
            let value = if C::TYPED {
                query
                    .project_column_values(column, true)
                    .await?
                    .into_iter()
                    .next()
            } else {
                Some(query.model_value(column).await?)
            };
            C::decode_first(value)
        })
    }

    /// 按查询顺序读取一列。声明列按其 Rust 类型解码。
    #[track_caller]
    pub fn pluck<C: DeclaredProjection<M>>(
        &self,
        column: C,
    ) -> impl Future<Output = DatabaseResult<Vec<C::Item>>> + use<M, C> {
        let query = self.snapshot_connection_query();
        let column = column.into();
        with_query_caller(std::panic::Location::caller(), async move {
            let query = query?;
            let values = if C::TYPED {
                query.project_column_values(column, false).await?
            } else {
                query.pluck_values(column).await?
            };
            values.into_iter().map(C::decode).collect()
        })
    }

    query_callers! {
    /// 通过模型读取列的数据库值，并应用访问器和模型转换。
    pub async fn value_column(self, column: impl Into<query::Column>) -> DatabaseResult<Value> {
        self.model_value(column.into()).await
    }
    }

    #[track_caller]
    pub fn create(self, attributes: Attributes) -> impl Future<Output = DatabaseResult<M>> {
        self.create_attributes(attributes)
    }
}

impl<M: Model, Mode: BoundRelationMode> Builder<'static, M, Mode> {
    /// 统计关系查询返回的记录数，包含筛选、分组和分页的影响。
    #[track_caller]
    pub fn count(&self) -> impl Future<Output = DatabaseResult<u64>> + use<M, Mode> {
        self.count_rows()
    }

    /// 按关系查询顺序读取单列，应用该列的模型访问器或转换。
    #[track_caller]
    pub fn pluck(
        self,
        column: impl Into<query::Column>,
    ) -> impl Future<Output = DatabaseResult<Vec<Value>>> {
        self.pluck_values(column)
    }

    /// 返回第一条记录的类型化列值，可区分空记录和空列值。
    #[track_caller]
    pub fn value<C: QueryTable<M>, T: QueryDecode>(
        &self,
        column: ModelColumn<C, T>,
    ) -> impl Future<Output = DatabaseResult<Option<T>>> + use<M, Mode, C, T> {
        let value = self.project_value(column.into());
        async move { value.await?.map(T::decode_query_value).transpose() }
    }

    /// 按查询顺序解码模型列或中间表列，保留可空列中的空值。
    #[track_caller]
    pub fn pluck_typed<C: QueryTable<M>, T: QueryDecode>(
        &self,
        column: ModelColumn<C, T>,
    ) -> impl Future<Output = DatabaseResult<Vec<T>>> + use<M, Mode, C, T> {
        let query = self.snapshot_connection_query();
        let column: query::Column = column.into();
        with_query_caller(std::panic::Location::caller(), async move {
            query?
                .project_column_values(column, false)
                .await?
                .into_iter()
                .map(T::decode_query_value)
                .collect()
        })
    }

    /// 读取第一条记录的指定列，返回数据库原始值。
    #[track_caller]
    pub fn value_column<C: Into<query::Column>>(
        &self,
        column: C,
    ) -> impl Future<Output = DatabaseResult<Value>> + use<M, Mode, C> {
        let value = self.project_value(column.into());
        async move { Ok(value.await?.unwrap_or(Value::Null)) }
    }

    #[track_caller]
    fn project_value(
        &self,
        mut column: query::Column,
    ) -> impl Future<Output = DatabaseResult<Option<Value>>> + use<M, Mode> {
        let query = self.snapshot_connection_query();
        with_query_caller(std::panic::Location::caller(), async move {
            let query = query?;
            column.map_identifiers(&|name| *name = query.qualify_column(name));
            query
                .to_base()?
                .select([column])
                .first_row()
                .await?
                .map(Row::scalar)
                .transpose()
        })
    }
}

impl<M: Model, Mode: 'static> Builder<'static, M, Mode> {
    async fn project_column_values(
        self,
        mut column: query::Column,
        first: bool,
    ) -> DatabaseResult<Vec<Value>> {
        column.map_identifiers(&|name| *name = self.qualify_column(name));
        let query = self.to_base()?;
        let limit = query.get_limit().unwrap_or(1).min(1);
        let query = if first { query.limit(limit) } else { query };
        query.pluck_projected_column(column).await
    }
}

impl<M: super::MassUpdateModel> DeclaredBuilder<M> {
    /// 设置字段并等待写入当前查询选中的所有模型行。
    #[track_caller]
    pub fn update(&self) -> M::MassUpdate {
        self.mass_update(false)
    }
}

impl<M: super::MassUpdateModel, Mode: BoundRelationMode> Builder<'static, M, Mode> {
    /// 设置字段并更新当前关系查询选中的记录。单值子关系至多更新一行。
    #[track_caller]
    pub fn update(&self) -> M::MassUpdate {
        self.mass_update(Mode::LIMIT_UPDATE_TO_ONE)
    }
}

impl<M: super::MassUpdateModel, Mode: 'static> Builder<'static, M, Mode> {
    #[track_caller]
    fn mass_update(&self, limit_to_one: bool) -> M::MassUpdate {
        let query = self.query.clone_connection_query().map(|query| {
            let query = if limit_to_one {
                let limit = query.get_limit().unwrap_or(1).min(1);
                query.limit(limit)
            } else {
                query
            };
            self.snapshot(query).into_builder()
        });
        M::MassUpdate::from(super::MassUpdateBuilder::new(query))
    }
}

impl<M: super::CreateModel> DeclaredBuilder<M> {
    /// 在查询使用的连接上创建并回读模型，整批共用一个事务。
    #[track_caller]
    pub fn create_many<V: super::IntoCreate<M>>(
        &self,
        creates: impl IntoIterator<Item = V>,
    ) -> super::CreateMany<M> {
        self.create_many_through(creates)
    }
}

impl<M: super::CreateModel, Mode: BoundRelationMode> Builder<'static, M, Mode> {
    /// 创建一个记录，父键和多态类型由关系提供。
    #[track_caller]
    pub fn create(&self) -> M::Builder {
        match self.snapshot_connection_query() {
            Ok(query) => super::CreateTarget::__create_target(query),
            Err(error) => M::__create_builder().in_context(move |_| Err(error)).into(),
        }
    }

    /// 在同一事务中创建多条记录，父键和多态类型由关系提供。
    #[track_caller]
    pub fn create_many<V: super::IntoCreate<M>>(
        &self,
        creates: impl IntoIterator<Item = V>,
    ) -> super::CreateMany<M> {
        self.create_many_through(creates)
    }
}

impl<M: super::CreateModel, Mode: 'static> Builder<'static, M, Mode> {
    #[track_caller]
    fn create_many_through<V: super::IntoCreate<M>>(
        &self,
        creates: impl IntoIterator<Item = V>,
    ) -> super::CreateMany<M> {
        let query = self
            .query
            .clone_connection_query()
            .map(|query| self.snapshot(query).into_builder());
        super::CreateMany::through_query(creates, query)
    }
}

impl<M: super::CreateModel, Mode: 'static> super::CreateTarget for Builder<'static, M, Mode> {
    type Related = M;

    #[track_caller]
    fn __create_target(self) -> M::Builder {
        M::__create_builder()
            .in_context(move |attributes| self.prepare_declared_create(attributes))
            .into()
    }
}

struct ModelBuilderBorrow<'a, 'connection, M: Model, Mode: 'static> {
    borrowed: Builder<'connection, M>,
    destination: &'a mut Builder<'connection, M, Mode>,
}

impl<M: Model, Mode: 'static> Drop for ModelBuilderBorrow<'_, '_, M, Mode> {
    fn drop(&mut self) {
        let placeholder = Builder::empty(query::Builder::on_default(M::metadata().table));
        *self.destination = mem::replace(&mut self.borrowed, placeholder).with_mode();
    }
}

fn run_after_query<M: Model>(
    callbacks: &[Arc<AfterQuery<M>>],
    mut models: Collection<M>,
) -> DatabaseResult<Collection<M>> {
    for callback in callbacks {
        models = callback(models)?;
    }
    Ok(models)
}

fn value_attribute(column: &query::Column) -> DatabaseResult<String> {
    column
        .pluck_output()
        .map(str::to_owned)
        .ok_or(DatabaseError::InvalidQuery(
            "模型单值查询的表达式需要列别名",
        ))
}

fn pluck_model_column<'a>(
    row: &'a Row,
    column: &query::Column,
    projected: bool,
    index: usize,
) -> DatabaseResult<&'a (String, Value)> {
    if !projected {
        return row
            .columns()?
            .get(index)
            .ok_or(DatabaseError::InvalidScalar);
    }
    let output = column.pluck_output();
    row.columns()?
        .iter()
        .rfind(|(name, _)| Some(name.as_str()) == output)
        .ok_or(DatabaseError::InvalidQuery("查询结果缺少 pluck 指定的列"))
}

struct Hydration<M: Model> {
    inline_aggregates: Vec<(String, AggregateProjection)>,
    connection: Connection,
    casts: CastOverrides,
    eager: EagerLoads<M>,
    existence: HashSet<String>,
    pivot: Option<super::relations::custom_pivot::PivotIdentity>,
    table: Option<&'static str>,
}

impl<M: Model> Hydration<M> {
    async fn pluck_value(&self, name: String, value: Value) -> DatabaseResult<Value> {
        if M::attribute(&name).is_none_or(|attribute| attribute.get.is_none())
            && super::casts::cast_for::<M>(&name, &self.casts).is_none()
        {
            return Ok(value);
        }
        let mut model = M::from_state(self.state(Attributes::from([(name.clone(), value)])));
        super::concerns::has_events::retrieved(std::slice::from_mut(&mut model), &self.connection)
            .await?;
        Ok(model.get_attribute_value(&name)?.unwrap_or(Value::Null))
    }

    fn rows(&self, rows: Vec<Row>) -> DatabaseResult<Vec<M>> {
        rows.into_iter().map(|row| self.row(row)).collect()
    }

    fn row(&self, row: Row) -> DatabaseResult<M> {
        self.model(row.into_columns()?.into_iter().collect())
    }

    fn model(&self, mut attributes: Attributes) -> DatabaseResult<M> {
        self.decode_aggregates(&mut attributes)?;
        M::__hydrate(self.state(attributes))
    }

    fn decode_aggregates(&self, attributes: &mut Attributes) -> DatabaseResult<()> {
        for (alias, projection) in &self.inline_aggregates {
            if let Some(value) = attributes.get_mut(alias) {
                *value = projection.decode(mem::replace(value, Value::Null))?;
            }
        }
        Ok(())
    }

    fn state(&self, mut attributes: Attributes) -> ModelState {
        cast_existence(&mut attributes, &self.existence);
        let mut state = ModelState::hydrated_attributes(
            attributes,
            self.connection.clone(),
            self.casts.clone(),
        );
        state.pivot_identity = self.pivot;
        state.table = self.table;
        state
    }
}
