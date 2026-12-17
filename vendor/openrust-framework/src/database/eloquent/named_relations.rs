use std::{
    any::{Any, TypeId},
    collections::HashMap,
    sync::Arc,
};

use indexmap::IndexMap;

use crate::{
    database::{Connection, DatabaseError, DatabaseFuture, DatabaseResult, query},
    http::{HttpError, HttpFuture},
    routing::BindingContext,
};

use super::{
    EagerLoads, Model, RelatedModels,
    concerns::has_relationships::load,
    relations::{ExistenceRelation, NestedRelation, Relation},
};

pub(super) type PathConstraint =
    Arc<dyn Fn(query::Conditions, &str) -> query::Conditions + Send + Sync>;

/// A registered relationship path and its optional terminal predicate.
pub struct MissingRelation<'a> {
    path: &'a str,
    constraint: Option<PathConstraint>,
}

impl<'a> MissingRelation<'a> {
    pub fn new(path: &'a str) -> Self {
        Self {
            path,
            constraint: None,
        }
    }

    /// Applies grouped conditions using the final relationship's table qualifier.
    #[must_use]
    pub fn constrain(
        mut self,
        constraint: impl Fn(query::Conditions, &str) -> query::Conditions + Send + Sync + 'static,
    ) -> Self {
        self.constraint = Some(Arc::new(constraint));
        self
    }
}

pub(super) type MissingPaths<'a> = IndexMap<&'a str, MissingPath<'a>>;

#[derive(Default)]
pub(super) struct MissingPath<'a> {
    columns: Option<Vec<String>>,
    constraint: Option<PathConstraint>,
    children: MissingPaths<'a>,
}

impl<'a> MissingPath<'a> {
    fn parse(
        paths: impl IntoIterator<Item = MissingRelation<'a>>,
    ) -> DatabaseResult<MissingPaths<'a>> {
        let mut roots = MissingPaths::new();
        for path in paths {
            let (names, columns) = split_path(path.path)?;
            let mut children = &mut roots;
            let mut names = names.split('.').peekable();
            while let Some(name) = names.next() {
                let node = children.entry(name).or_default();
                if names.peek().is_some() {
                    children = &mut node.children;
                    continue;
                }
                if let Some(columns) = columns {
                    node.columns.get_or_insert(parse_columns(columns)?);
                }
                if let Some(next) = path.constraint {
                    node.constraint = Some(match node.constraint.take() {
                        Some(previous) => Arc::new(move |conditions, qualifier| {
                            previous(next(conditions, qualifier), qualifier)
                        }),
                        None => next,
                    });
                }
                break;
            }
        }
        Ok(roots)
    }
}

type Prepare<M> = dyn Fn(
        EagerLoads<M>,
        &str,
        &[&str],
        Option<&[String]>,
        Option<&PathConstraint>,
        Option<&DiscoveredMorphs>,
    ) -> DatabaseResult<EagerLoads<M>>
    + Send
    + Sync;

type Existence = dyn Fn(
        &Connection,
        &query::Builder<'static>,
        &str,
        &str,
        u64,
        Option<&DiscoveredMorphs>,
        Option<&PathConstraint>,
    ) -> DatabaseResult<query::Expression>
    + Send
    + Sync;

type Discover = dyn for<'a> Fn(
        &'a Connection,
        &'a str,
        &'a str,
        &'a mut DiscoveredMorphs,
    ) -> DatabaseFuture<'a, DatabaseResult<()>>
    + Send
    + Sync;

#[derive(Default)]
pub(super) struct DiscoveredMorphs(HashMap<(TypeId, String), Vec<&'static str>>);

impl DiscoveredMorphs {
    pub(super) fn get<M: Model>(&self, name: &str) -> Option<&[&'static str]> {
        self.0
            .get(&(TypeId::of::<M>(), name.to_owned()))
            .map(Vec::as_slice)
    }

    pub(super) fn insert<M: Model>(&mut self, name: &str, aliases: Vec<&'static str>) {
        self.0.insert((TypeId::of::<M>(), name.to_owned()), aliases);
    }
}

type LoadMissing<M> = dyn for<'a> Fn(&'a mut [M], &'a str, &'a MissingPath<'a>) -> DatabaseFuture<'a, DatabaseResult<()>>
    + Send
    + Sync;

pub(super) type Descriptor = dyn Fn() -> Box<dyn Any + Send + Sync> + Send + Sync;
type RouteChild<M> = dyn for<'a> Fn(
        &'a M,
        TypeId,
        BindingContext<'a>,
    ) -> HttpFuture<'a, Result<Option<Box<dyn Any + Send + Sync>>, HttpError>>
    + Send
    + Sync;

struct RegisteredMethod {
    id: TypeId,
    descriptor: Arc<Descriptor>,
}

struct NamedRelation<M: Model> {
    descriptor: Arc<Descriptor>,
    method: Option<RegisteredMethod>,
    route_child: Option<Box<RouteChild<M>>>,
    prepare: Box<Prepare<M>>,
    load_missing: Box<LoadMissing<M>>,
    existence: Option<Box<Existence>>,
    discover: Option<Box<Discover>>,
}

/// The relation factories available for eager loading and querying by name.
pub struct NamedRelations<M: Model>(IndexMap<&'static str, NamedRelation<M>>);

impl<M: Model> Default for NamedRelations<M> {
    fn default() -> Self {
        Self(IndexMap::new())
    }
}

impl<M: Model> NamedRelations<M> {
    pub(super) fn method_descriptor<F: 'static>() -> (&'static str, Arc<Descriptor>) {
        let method = TypeId::of::<F>();
        M::named_relations()
            .0
            .into_iter()
            .find_map(|(name, entry)| {
                let registered = entry.method?;
                (registered.id == method).then_some((name, registered.descriptor))
            })
            .unwrap_or_else(|| panic!("未注册模型关系方法 {}", std::any::type_name::<F>()))
    }

    fn bind_method<F: 'static>(self, name: &'static str) -> Self {
        let descriptor = self.0[name].descriptor.clone();
        self.bind_method_descriptor::<F>(name, descriptor)
    }

    fn bind_method_descriptor<F: 'static>(
        mut self,
        name: &'static str,
        descriptor: Arc<Descriptor>,
    ) -> Self {
        let id = TypeId::of::<F>();
        assert!(
            !self
                .0
                .values()
                .any(|entry| entry.method.as_ref().is_some_and(|method| method.id == id)),
            "模型关系方法 {} 已注册",
            std::any::type_name::<F>()
        );
        self.0[name].method = Some(RegisteredMethod { id, descriptor });
        self
    }

    /// 注册具名关系及对应的模型方法，供类型化查询和加载使用。
    ///
    /// 直接传入方法项，例如 `Author::posts`，并由 `factory` 返回同一关系的描述器。
    #[must_use]
    pub fn nested_method<R, F>(
        self,
        name: &'static str,
        _method: F,
        factory: impl Fn() -> R + Send + Sync + 'static,
    ) -> Self
    where
        R: NestedRelation<Parent = M> + ExistenceRelation,
        R::Output: RelatedModels<Model = R::Related>,
        F: Fn(&M) -> R + Copy + Send + Sync + 'static,
    {
        self.nested(name, factory).bind_method::<F>(name)
    }

    #[doc(hidden)]
    pub fn __child_query_method<D, F>(
        self,
        name: &'static str,
        _method: F,
        factory: impl Fn() -> D + Send + Sync + 'static,
    ) -> Self
    where
        D: NestedRelation<Parent = M> + ExistenceRelation + Clone,
        D::Output: RelatedModels<Model = D::Related>,
        F: Fn(&M) -> super::ChildQuery<D> + Copy + Send + Sync + 'static,
    {
        // 具名加载和工厂仍使用原始描述器类型，方法项使用对应的查询类型。
        let factory = Arc::new(factory);
        let named = factory.clone();
        let method = Arc::new(move || {
            Box::new(super::ChildQuery::unbound_child_descriptor(factory()))
                as Box<dyn Any + Send + Sync>
        });
        self.nested(name, move || named())
            .bind_method_descriptor::<F>(name, method)
    }

    #[doc(hidden)]
    pub fn __join_query_method<D, F>(
        self,
        name: &'static str,
        _method: F,
        factory: impl Fn() -> D + Send + Sync + 'static,
    ) -> Self
    where
        D: NestedRelation<Parent = M> + ExistenceRelation,
        D::Output: RelatedModels<Model = D::Related>,
        F: Fn(&M) -> super::relations::ManyToMany<D> + Copy + Send + Sync + 'static,
    {
        let factory = Arc::new(factory);
        let named = factory.clone();
        let method = Arc::new(move || {
            Box::new(super::relations::ManyToMany::__new(factory())) as Box<dyn Any + Send + Sync>
        });
        self.nested(name, move || named())
            .bind_method_descriptor::<F>(name, method)
    }

    /// 注册多态反向关系及对应的模型方法。
    #[must_use]
    pub fn morph_to_method<F>(
        self,
        name: &'static str,
        _method: F,
        factory: impl Fn() -> super::relations::MorphTo<M> + Send + Sync + 'static,
    ) -> Self
    where
        F: Fn(&M) -> super::relations::MorphTo<M> + Copy + Send + Sync + 'static,
    {
        self.morph_to(name, factory).bind_method::<F>(name)
    }

    #[doc(hidden)]
    pub fn __declared_morph_to_method<E: super::Morph, F>(
        self,
        name: &'static str,
        _method: F,
        factory: impl Fn() -> super::relations::MorphTo<M> + Send + Sync + 'static,
    ) -> Self
    where
        F: Fn(&M) -> super::MorphQuery<M, E> + Copy + Send + Sync + 'static,
    {
        self.morph_to(name, factory).bind_method::<F>(name)
    }

    pub(super) async fn resolve_route_child(
        &self,
        parent: &M,
        child: TypeId,
        binding: BindingContext<'_>,
    ) -> Result<Option<Box<dyn Any + Send + Sync>>, HttpError> {
        let name = crate::support::Str::plural(&crate::support::Str::camel(binding.name), 2);
        let resolve = self
            .0
            .get(name.as_str())
            .and_then(|relation| relation.route_child.as_ref())
            .ok_or(DatabaseError::InvalidQuery("scoped route binding relation"))?;
        resolve(parent, child, binding).await
    }

    pub(super) fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.0.keys().copied()
    }

    pub(super) fn contains(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub(super) fn factory_descriptor<R: Relation<Parent = M>>(
        &self,
        name: &str,
    ) -> DatabaseResult<R> {
        let entry = self
            .0
            .get(name)
            .ok_or(DatabaseError::InvalidQuery("unknown factory relationship"))?;
        (entry.descriptor)()
            .downcast::<R>()
            .map(|relation| *relation)
            .map_err(|_| DatabaseError::InvalidQuery("factory relationship type mismatch"))
    }

    /// Registers a relation with a single related model type for nested paths.
    #[must_use]
    pub fn nested<R: NestedRelation<Parent = M> + ExistenceRelation>(
        mut self,
        name: &'static str,
        factory: impl Fn() -> R + Send + Sync + 'static,
    ) -> Self
    where
        R::Output: RelatedModels<Model = R::Related>,
    {
        let factory = std::sync::Arc::new(factory);
        let eager = factory.clone();
        let missing = factory.clone();
        let descriptor = factory.clone();
        let binding_factory = factory.clone();
        self.0.insert(
            name,
            NamedRelation {
                descriptor: Arc::new(move || Box::new(descriptor())),
                method: None,
                route_child: Some(Box::new(move |parent, child, binding| {
                    let relation = binding_factory();
                    Box::pin(async move {
                        if child != TypeId::of::<R::Related>() {
                            return Err(DatabaseError::InvalidQuery(
                                "scoped route binding child type",
                            )
                            .into());
                        }
                        Ok(relation
                            .resolve_route_child(parent, binding)
                            .await?
                            .map(|model| Box::new(model) as Box<dyn Any + Send + Sync>))
                    })
                })),
                prepare: Box::new(
                    move |loads, name, children, columns, constraint, discovered| {
                        let relation = select_columns(eager(), columns)?;
                        let relation = if children.is_empty() {
                            constrain_leaf(relation, constraint)?
                        } else {
                            relation.with_nested(NamedRelations::<R::Related>::prepare_constrained(
                                children, constraint, discovered,
                            )?)
                        };
                        Ok(loads.with(name, relation))
                    },
                ),
                load_missing: Box::new(move |models, name, path| {
                    let relation = missing();
                    Box::pin(async move {
                        let relation = select_columns(relation, path.columns.as_deref())?;
                        let relation = constrain_leaf(relation, path.constraint.as_ref())?;
                        load(models, name, &relation, true).await?;
                        if path.children.is_empty() {
                            return Ok(());
                        }
                        load_missing_children::<R, _>(
                            models,
                            name,
                            &path.children,
                            NamedRelations::<R::Related>::load_missing_nodes,
                        )
                        .await
                    })
                }),
                existence: Some(Box::new(
                    move |connection, parent, child, operator, count, discovered, constraint| {
                        let mut related = factory().get_relation_existence_query(
                            connection,
                            parent.relation_qualifier(),
                        )?;
                        if !child.is_empty() {
                            let terminal = (operator, count) == ("<", 1);
                            let (op, n) = if terminal {
                                (">=", 1)
                            } else {
                                (operator, count)
                            };
                            let predicate = NamedRelations::<R::Related>::filter(
                                connection,
                                &related,
                                child,
                                (op, n),
                                discovered,
                                constraint,
                            )?;
                            related = related.and_expression(predicate);
                            return parent.exists_expression(&mut related, terminal);
                        }
                        if let Some(constraint) = constraint {
                            let qualifier = related.relation_qualifier().to_owned();
                            related = related
                                .where_nested(|conditions| constraint(conditions, &qualifier));
                        }
                        match (operator, count) {
                            (">=", 1) => parent.exists_expression(&mut related, false),
                            ("<", 1) => parent.exists_expression(&mut related, true),
                            _ => {
                                let mut related = related.select_related_aggregate("count", "*")?;
                                parent.related_count_expression(&mut related, operator, count)
                            }
                        }
                    },
                )),
                discover: Some(Box::new(|connection, _, child, found| {
                    NamedRelations::<R::Related>::discover(connection, child, found)
                })),
            },
        );
        self
    }

    /// Registers a relation that can appear at the end of a path.
    #[must_use]
    pub fn leaf<R: Relation<Parent = M>>(
        mut self,
        name: &'static str,
        factory: impl Fn() -> R + Send + Sync + 'static,
    ) -> Self {
        let factory = Arc::new(factory);
        let eager = factory.clone();
        let descriptor = factory.clone();
        self.0.insert(
            name,
            NamedRelation {
                descriptor: Arc::new(move || Box::new(descriptor())),
                method: None,
                route_child: None,
                prepare: Box::new(move |loads, name, children, columns, constraint, _| {
                    if constraint.is_some() || columns.is_some() {
                        return Err(DatabaseError::InvalidQuery(
                            "relationship path does not support constraints",
                        ));
                    }
                    if !children.is_empty() {
                        return Err(DatabaseError::InvalidQuery(
                            "relationship path cannot be nested",
                        ));
                    }
                    Ok(loads.with(name, eager()))
                }),
                load_missing: Box::new(move |models, name, path| {
                    let relation = factory();
                    Box::pin(async move {
                        if path.constraint.is_some() {
                            return Err(DatabaseError::InvalidQuery(
                                "relationship path does not support constraints",
                            ));
                        }
                        if path.columns.is_some() {
                            return Err(DatabaseError::InvalidQuery(
                                "relationship path does not support column selection",
                            ));
                        }
                        if !path.children.is_empty() {
                            return Err(DatabaseError::InvalidQuery(
                                "relationship path cannot be nested",
                            ));
                        }
                        load(models, name, &relation, true).await
                    })
                }),
                existence: None,
                discover: None,
            },
        );
        self
    }

    /// Registers an inverse polymorphic relation and its typed target paths.
    #[must_use]
    pub fn morph_to(
        mut self,
        name: &'static str,
        factory: impl Fn() -> super::relations::MorphTo<M> + Send + Sync + 'static,
    ) -> Self {
        let factory = std::sync::Arc::new(factory);
        let eager = factory.clone();
        let missing = factory.clone();
        let discover = factory.clone();
        let descriptor = factory.clone();
        let binding_factory = factory.clone();
        self.0.insert(
            name,
            NamedRelation {
                descriptor: Arc::new(move || Box::new(descriptor())),
                method: None,
                route_child: Some(Box::new(move |parent, child, binding| {
                    let relation = binding_factory();
                    Box::pin(
                        async move { relation.resolve_route_child(parent, child, binding).await },
                    )
                })),
                prepare: Box::new(
                    move |loads, name, children, columns, constraint, discovered| {
                        let mut relation = eager();
                        relation.select_path_columns(columns);
                        relation.with_constrained_paths(name, children, constraint, discovered)?;
                        Ok(loads.with(name, relation))
                    },
                ),
                load_missing: Box::new(move |models, name, path| {
                    let mut relation = missing();
                    relation.select_path_columns(path.columns.as_deref());
                    Box::pin(async move {
                        if let Some(constraint) = &path.constraint {
                            relation.with_constrained_paths(name, &[], Some(constraint), None)?;
                        }
                        load(models, name, &relation, true).await?;
                        relation
                            .load_missing_paths(models, name, &path.children)
                            .await
                    })
                }),
                existence: Some(Box::new(
                    move |connection, parent, child, operator, count, discovered, constraint| {
                        factory().filter_path(
                            connection,
                            parent,
                            child,
                            (operator, count),
                            discovered.map(|found| (found, name)),
                            constraint,
                        )
                    },
                )),
                discover: Some(Box::new(move |connection, name, child, found| {
                    let relation = discover();
                    Box::pin(
                        async move { relation.discover_path(connection, name, child, found).await },
                    )
                })),
            },
        );
        self
    }

    pub(super) fn filter(
        connection: &Connection,
        parent: &query::Builder<'static>,
        path: &str,
        (operator, count): (&str, u64),
        discovered: Option<&DiscoveredMorphs>,
        constraint: Option<&PathConstraint>,
    ) -> DatabaseResult<query::Expression> {
        let (name, child) = path.split_once('.').unwrap_or((path, ""));
        let registered = M::named_relations();
        let relation = registered
            .0
            .get(name)
            .ok_or(DatabaseError::InvalidQuery("unknown relationship path"))?;
        let existence = relation
            .existence
            .as_ref()
            .ok_or(DatabaseError::InvalidQuery(
                "relationship path does not support existence queries",
            ))?;
        existence(
            connection, parent, child, operator, count, discovered, constraint,
        )
    }

    pub(super) fn check_filter_root(path: &str) -> DatabaseResult<()> {
        let name = path.split_once('.').map_or(path, |(name, _)| name);
        let registered = M::named_relations();
        let relation = registered
            .0
            .get(name)
            .ok_or(DatabaseError::InvalidQuery("unknown relationship path"))?;
        if relation.existence.is_none() {
            return Err(DatabaseError::InvalidQuery(
                "relationship path does not support existence queries",
            ));
        }
        Ok(())
    }

    pub(super) fn discover<'a>(
        connection: &'a Connection,
        path: &'a str,
        found: &'a mut DiscoveredMorphs,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if path.is_empty() {
                return Ok(());
            }
            let (name, child) = path.split_once('.').unwrap_or((path, ""));
            let registered = M::named_relations();
            let relation = registered
                .0
                .get(name)
                .ok_or(DatabaseError::InvalidQuery("unknown relationship path"))?;
            let discover = relation
                .discover
                .as_ref()
                .ok_or(DatabaseError::InvalidQuery(
                    "relationship path does not support existence queries",
                ))?;
            discover(connection, name, child, found).await
        })
    }

    pub(super) async fn load_missing(models: &mut [M], paths: &[&str]) -> DatabaseResult<()> {
        let paths = MissingPath::parse(paths.iter().map(|path| MissingRelation::new(path)))?;
        Self::load_missing_nodes(models, &paths).await
    }

    pub(super) async fn load_missing_with<'a>(
        models: &mut [M],
        paths: impl IntoIterator<Item = MissingRelation<'a>> + Send,
    ) -> DatabaseResult<()> {
        let paths = MissingPath::parse(paths)?;
        Self::load_missing_nodes(models, &paths).await
    }

    fn load_missing_nodes<'a>(
        models: &'a mut [M],
        paths: &'a MissingPaths<'_>,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let registered = M::named_relations();
            for (name, path) in paths {
                let relation = registered
                    .0
                    .get(name)
                    .ok_or(DatabaseError::InvalidQuery("unknown relationship path"))?;
                (relation.load_missing)(models, name, path).await?;
            }
            Ok(())
        })
    }

    pub(super) fn prepare(paths: &[&str]) -> DatabaseResult<EagerLoads<M>> {
        Self::prepare_constrained(paths, None, None)
    }

    pub(super) fn prepare_constrained(
        paths: &[&str],
        constraint: Option<&PathConstraint>,
        discovered: Option<&DiscoveredMorphs>,
    ) -> DatabaseResult<EagerLoads<M>> {
        let grouped = group_paths(paths)?;
        let registered = M::named_relations();
        let mut loads = EagerLoads::default();
        for (name, path) in grouped {
            let prepare = registered
                .0
                .get(name)
                .ok_or(DatabaseError::InvalidQuery("unknown relationship path"))?;
            loads = (prepare.prepare)(
                loads,
                name,
                &path.children,
                path.columns.as_deref(),
                constraint,
                discovered,
            )?;
        }
        Ok(loads)
    }
}

fn constrain_leaf<R: NestedRelation>(
    relation: R,
    constraint: Option<&PathConstraint>,
) -> DatabaseResult<R> {
    if let Some(constraint) = constraint.cloned() {
        relation
            .with_path_constraint(move |conditions, qualifier| constraint(conditions, qualifier))
    } else {
        Ok(relation)
    }
}

fn select_columns<R: NestedRelation>(relation: R, columns: Option<&[String]>) -> DatabaseResult<R> {
    match columns {
        Some(columns) => relation.with_path_columns(columns.to_vec()),
        None => Ok(relation),
    }
}

#[derive(Default)]
struct EagerPath<'a> {
    columns: Option<Vec<String>>,
    children: Vec<&'a str>,
}

fn group_paths<'a>(paths: &[&'a str]) -> DatabaseResult<IndexMap<&'a str, EagerPath<'a>>> {
    let mut grouped = IndexMap::<&str, EagerPath<'_>>::new();
    for path in paths {
        let (names, columns) = split_path(path)?;
        if let Some((name, _)) = names.split_once('.') {
            grouped
                .entry(name)
                .or_default()
                .children
                .push(&path[name.len() + 1..]);
        } else {
            let entry = grouped.entry(names).or_default();
            if let Some(columns) = columns {
                // the framework evaluates the first projection last when a path is repeated.
                entry.columns.get_or_insert(parse_columns(columns)?);
            }
        }
    }

    Ok(grouped)
}

fn split_path(path: &str) -> DatabaseResult<(&str, Option<&str>)> {
    let (names, columns) = path
        .split_once(':')
        .map_or((path, None), |(name, columns)| (name, Some(columns)));
    if names.split('.').any(str::is_empty) {
        return Err(DatabaseError::InvalidQuery("invalid relationship path"));
    }
    Ok((names, columns))
}

fn parse_columns(columns: &str) -> DatabaseResult<Vec<String>> {
    let columns = columns.split(',').map(str::trim).collect::<Vec<_>>();
    if columns
        .iter()
        .any(|column| column.is_empty() || column.contains(':'))
    {
        return Err(DatabaseError::InvalidQuery("invalid relationship columns"));
    }
    Ok(columns.into_iter().map(str::to_owned).collect())
}

type LoadMissingModels<M, C> =
    for<'a> fn(&'a mut [M], &'a C) -> DatabaseFuture<'a, DatabaseResult<()>>;

/// 按共享模型实例去重，只返回子关系或聚合属性发生变化的模型副本。
pub(super) async fn load_missing_models_using<'a, M: Model, C: Sync>(
    models: impl Iterator<Item = &'a M> + Send,
    context: &C,
    load_children: LoadMissingModels<M, C>,
) -> DatabaseResult<HashMap<usize, Arc<M>>> {
    let mut positions = IndexMap::new();
    for model in models {
        positions
            .entry(std::ptr::from_ref(model).addr())
            .or_insert(model);
    }
    let mut copies: Vec<_> = positions
        .values()
        .map(|model| M::from_state(model.state().clone()))
        .collect();
    load_children(&mut copies, context).await?;
    Ok(positions
        .into_iter()
        .zip(copies)
        .filter(|((_, original), copy)| {
            original.state().get_attributes() != copy.state().get_attributes()
                || !original
                    .state()
                    .relations
                    .shares_values(&copy.state().relations)
        })
        .map(|((key, _), copy)| (key, Arc::new(copy)))
        .collect())
}

pub(super) async fn load_missing_models<'a, M: Model>(
    models: impl Iterator<Item = &'a M> + Send,
    children: &MissingPaths<'_>,
) -> DatabaseResult<HashMap<usize, Arc<M>>> {
    load_missing_models_using(models, children, NamedRelations::<M>::load_missing_nodes).await
}

pub(super) async fn load_missing_children<R, C: Sync>(
    models: &mut [R::Parent],
    name: &str,
    context: &C,
    load_children: LoadMissingModels<R::Related, C>,
) -> DatabaseResult<()>
where
    R: NestedRelation,
    R::Output: RelatedModels<Model = R::Related>,
{
    let outputs = models
        .iter()
        .map(|model| {
            model
                .get_relation::<R::Output>(name)
                .ok_or(DatabaseError::InvalidQuery("relationship output type"))
        })
        .collect::<DatabaseResult<Vec<_>>>()?;
    let replacements = load_missing_models_using(
        outputs
            .iter()
            .flat_map(|output| output.models())
            .map(Arc::as_ref),
        context,
        load_children,
    )
    .await?;
    if replacements.is_empty() {
        return Ok(());
    }
    let outputs = outputs
        .into_iter()
        .map(|output| {
            if !output
                .models()
                .iter()
                .any(|model| replacements.contains_key(&Arc::as_ptr(model).addr()))
            {
                return Ok(None);
            }
            output
                .replace_models(|model| {
                    replacements
                        .get(&Arc::as_ptr(model).addr())
                        .unwrap_or(model)
                        .clone()
                })
                .map(Some)
        })
        .collect::<DatabaseResult<Vec<_>>>()?;
    for (model, output) in models.iter_mut().zip(outputs) {
        if let Some(output) = output {
            model
                .state_mut()
                .relations
                .insert_relation::<R>(name.to_owned(), output);
        }
    }
    Ok(())
}
