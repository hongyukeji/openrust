use std::{marker::PhantomData, ops::Deref, sync::Arc};

use crate::database::{Connection, DatabaseFuture, DatabaseResult, Transaction, Value, query};

use super::{
    super::{
        Attributes, Builder, CreateBuilder, CreateMany, CreateModel, CreateTarget, DeclaredBuilder,
        EagerLoads, IntoCreate, JoinMorphColumns, JoinMorphField, JoinRow, JoinValues, Joined,
        MassUpdateModel, Model, MorphModel, RelatedCollection, RelatedModels, Variant,
        join_row::read_join_row,
    },
    BelongsToMany, ConstrainableRelation, ExistenceRelation, JoinedQuery, NestedRelation, Relation,
    RelationCountQuery, SyncChanges, ToggleChanges,
};

/// 多对多关系的关联模型和各自的类型化中间表行。
pub struct JoinedCollection<R: Model, J: JoinRow> {
    models: RelatedCollection<R>,
    rows: Vec<Joined<Arc<R>, J>>,
    accessor: &'static str,
}

impl<R: Model, J: JoinRow> JoinedCollection<R, J> {
    fn new(models: RelatedCollection<R>, accessor: &'static str) -> DatabaseResult<Self> {
        let rows = models
            .iter()
            .map(|model| {
                Ok(Joined {
                    model: model.clone(),
                    join: read_join_row(model.as_ref(), accessor)?,
                })
            })
            .collect::<DatabaseResult<_>>()?;
        Ok(Self {
            models,
            rows,
            accessor,
        })
    }

    fn with_models(&self, models: RelatedCollection<R>) -> Self {
        let rows = self
            .rows
            .iter()
            .zip(models.iter())
            .map(|(row, model)| Joined {
                model: model.clone(),
                join: row.join.clone(),
            })
            .collect();
        Self {
            models,
            rows,
            accessor: self.accessor,
        }
    }

    /// 使用关联模型的序列化规则，并在 `join` 下输出中间表字段。
    pub fn to_array(&self) -> DatabaseResult<Vec<serde_json::Value>> {
        self.rows
            .iter()
            .map(|row| {
                let mut object = row.model.to_array()?;
                object.remove(self.accessor);
                let join = serde_json::to_value(&row.join).map_err(|error| {
                    crate::database::DatabaseError::Decode {
                        operation: "序列化中间表记录",
                        source: error.into(),
                        query: None,
                    }
                })?;
                object.insert("join".into(), join);
                Ok(serde_json::Value::Object(object))
            })
            .collect()
    }
}

impl<R: Model, J: JoinRow> Deref for JoinedCollection<R, J> {
    type Target = [Joined<Arc<R>, J>];

    fn deref(&self) -> &Self::Target {
        &self.rows
    }
}

impl<R: Model, J: JoinRow> Clone for JoinedCollection<R, J> {
    fn clone(&self) -> Self {
        self.with_models(self.models.clone())
    }
}

impl<R: Model, J: JoinRow> IntoIterator for JoinedCollection<R, J> {
    type Item = Joined<Arc<R>, J>;
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.rows.into_iter()
    }
}

impl<'a, R: Model, J: JoinRow> IntoIterator for &'a JoinedCollection<R, J> {
    type Item = &'a Joined<Arc<R>, J>;
    type IntoIter = std::slice::Iter<'a, Joined<Arc<R>, J>>;

    fn into_iter(self) -> Self::IntoIter {
        self.rows.iter()
    }
}

impl<R: Model, J: JoinRow> RelatedModels for JoinedCollection<R, J> {
    type Model = R;

    fn models(&self) -> &[Arc<R>] {
        &self.models
    }

    fn replace_models(&self, replace: impl FnMut(&Arc<R>) -> Arc<R>) -> DatabaseResult<Self> {
        Ok(self.with_models(self.models.replace_models(replace)?))
    }
}

/// 由 `BelongsToMany::with_join_row` 声明的类型化多对多关系。
pub struct JoinRelation<P: Model, R: Model, J: JoinRow, const READ: bool = true> {
    relation: BelongsToMany<P, R>,
    accessor: &'static str,
    row: PhantomData<fn() -> J>,
}

impl<P: Model, R: Model, J: JoinRow, const READ: bool> Clone for JoinRelation<P, R, J, READ> {
    fn clone(&self) -> Self {
        Self::new(self.relation.clone(), self.accessor)
    }
}

impl<P: Model, R: Model, J: JoinRow, const READ: bool> Deref for JoinRelation<P, R, J, READ> {
    type Target = BelongsToMany<P, R>;

    fn deref(&self) -> &Self::Target {
        &self.relation
    }
}

impl<P: Model, R: Model, J: JoinRow, const READ: bool> JoinRelation<P, R, J, READ> {
    pub(super) fn new(relation: BelongsToMany<P, R>, accessor: &'static str) -> Self {
        Self {
            relation,
            accessor,
            row: PhantomData,
        }
    }

    #[doc(hidden)]
    pub fn __morph_to_many<F: JoinMorphField<Row = J>>(
        _columns: JoinMorphColumns<F>,
        name: &'static str,
        related: &'static str,
    ) -> Self
    where
        P: MorphModel,
        F::Enum: Variant<P>,
    {
        Self::from_morph(name, F::ID, related, F::TYPE, P::__MORPH_NAME)
    }

    #[doc(hidden)]
    pub fn __morphed_by_many<F: JoinMorphField<Row = J>>(
        _columns: JoinMorphColumns<F>,
        name: &'static str,
        foreign: &'static str,
    ) -> Self
    where
        R: MorphModel,
        F::Enum: Variant<R>,
    {
        Self::from_morph(name, foreign, F::ID, F::TYPE, R::__MORPH_NAME)
    }

    fn from_morph(
        name: &'static str,
        foreign: &'static str,
        related: &'static str,
        kind: &'static str,
        alias: &'static str,
    ) -> Self {
        let relation = BelongsToMany::new(
            J::TABLE,
            foreign,
            related,
            P::__primary_key(),
            R::__primary_key(),
        )
        .morph(kind, alias)
        .__named_factory(name)
        .configure_join_row::<J>(READ)
        .expect("多态中间表声明不匹配");
        Self::new(relation, "pivot")
    }

    #[doc(hidden)]
    pub fn __bind_model(self, parent: &P) -> Self {
        Self {
            relation: self.relation.__bind_model(parent),
            ..self
        }
    }

    pub(in crate::database::eloquent) fn create_nested<'a>(
        self,
        parent: &P,
        builder: CreateBuilder<R>,
        transaction: &'a mut Transaction,
    ) -> DatabaseFuture<'a, DatabaseResult<R>> {
        self.relation.create_nested(parent, builder, transaction)
    }

    pub(in crate::database::eloquent) fn factory_relation(&self) -> &BelongsToMany<P, R> {
        &self.relation
    }

    /// 返回用于筛选和更新关联模型的查询。
    pub fn query(self) -> DeclaredBuilder<R> {
        self.relation.query()
    }

    /// 查询关联模型及对应的类型化中间表行。
    pub fn joined(self) -> JoinedQuery<R, J> {
        self.relation.joined_query()
    }

    /// 为新增的中间表记录指定类型化默认值。
    pub fn with_create_values(self, values: impl Into<JoinValues<J>>) -> DatabaseResult<Self> {
        let relation = self
            .relation
            .with_pivot_defaults(values.into().attributes()?)?;
        Ok(Self { relation, ..self })
    }

    /// 更新通过类型化中间表选中的关联模型。
    #[track_caller]
    pub fn update(&self) -> R::MassUpdate
    where
        R: MassUpdateModel,
    {
        self.relation.update()
    }

    /// 读取此父模型的关联模型及中间表字段。
    #[track_caller]
    pub fn get<'a>(
        &'a self,
        parent: &'a P,
    ) -> DatabaseFuture<'a, DatabaseResult<<Self as Relation>::Output>>
    where
        Self: Relation<Parent = P>,
    {
        self.get_results(parent)
    }

    /// 为这些关联键插入具有相同列值的中间表记录。
    #[track_caller]
    pub fn attach<'a>(
        &'a self,
        parent: &'a P,
        keys: &'a [Value],
        values: impl Into<JoinValues<J>>,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        match values.into().attributes() {
            Ok(values) => self.relation.attach_with(parent, keys, values),
            Err(error) => Box::pin(async move { Err(error) }),
        }
    }

    /// 更新给定关联键的中间表字段。
    #[track_caller]
    pub fn update_join_row<'a>(
        &'a self,
        parent: &'a P,
        key: &'a Value,
        values: impl Into<JoinValues<J>>,
    ) -> DatabaseFuture<'a, DatabaseResult<u64>> {
        match values.into().attributes() {
            Ok(values) => self.relation.update_existing_pivot(parent, key, values),
            Err(error) => Box::pin(async move { Err(error) }),
        }
    }

    query_callers! {
    /// 在同一事务中同步关联键及其各自的中间表列值。
    pub async fn sync<V: Into<JoinValues<J>>>(
        &self,
        parent: &P,
        records: impl IntoIterator<Item = (Value, V)>,
        detach: bool,
    ) -> DatabaseResult<SyncChanges> {
        let records = Self::records(records)?;
        self.relation
            .sync_with_pivot_attributes(parent, &records, detach)
            .await
    }

    /// 切换是否存在关联，插入时使用给定的中间表列值。
    pub async fn toggle<V: Into<JoinValues<J>>>(
        &self,
        parent: &P,
        records: impl IntoIterator<Item = (Value, V)>,
    ) -> DatabaseResult<ToggleChanges> {
        let records = Self::records(records)?;
        self.relation
            .toggle_with_pivot_attributes(parent, &records)
            .await
    }
    }

    /// 删除指定的中间表链接，传入 `None` 时删除此关系的全部链接。
    #[track_caller]
    pub fn detach<'a>(
        &'a self,
        parent: &'a P,
        keys: Option<&'a [Value]>,
    ) -> DatabaseFuture<'a, DatabaseResult<u64>> {
        self.relation.detach(parent, keys)
    }

    fn records<V: Into<JoinValues<J>>>(
        records: impl IntoIterator<Item = (Value, V)>,
    ) -> DatabaseResult<Vec<(Value, Attributes)>> {
        records
            .into_iter()
            .map(|(key, values)| Ok((key, values.into().attributes()?)))
            .collect()
    }
}

impl<P: Model, R: CreateModel, J: JoinRow, const READ: bool> JoinRelation<P, R, J, READ> {
    /// 创建关联模型，并在同一事务中写入中间表。
    #[track_caller]
    pub fn create(self) -> R::Builder {
        self.relation.__create_target()
    }

    /// 为此次创建提供类型化的中间表列值。
    #[track_caller]
    pub fn create_with(self, values: impl Into<JoinValues<J>>) -> R::Builder {
        Arc::new(self.relation)
            .create_related(R::__create_builder(), values.into().attributes())
            .into()
    }

    /// 在一个事务中创建关联模型并写入各自的中间表记录。
    #[track_caller]
    pub fn create_many<V: IntoCreate<R>>(
        self,
        creates: impl IntoIterator<Item = V>,
    ) -> CreateMany<R> {
        let relation = Arc::new(self.relation);
        CreateMany::through(creates, |create| {
            relation.create_related(create, Ok(Attributes::new()))
        })
    }
}

impl<P: Model, R: CreateModel, J: JoinRow, const READ: bool> CreateTarget
    for JoinRelation<P, R, J, READ>
{
    type Related = R;

    #[track_caller]
    fn __create_target(self) -> R::Builder {
        self.create()
    }
}

impl<P: Model, R: Model, J: JoinRow> JoinRelation<P, R, J> {
    pub(in crate::database::eloquent) fn hold_empty(
        &self,
        parent: &mut P,
        name: &str,
    ) -> DatabaseResult<()> {
        let result =
            JoinedCollection::new(RelatedCollection::from_models(Vec::new()), self.accessor)?;
        parent.set_relation::<Self>(name, result);
        Ok(())
    }
}

impl<P: Model, R: Model, J: JoinRow> Relation for JoinRelation<P, R, J> {
    type Parent = P;
    type Output = JoinedCollection<R, J>;

    fn is_empty_collection(output: &Self::Output) -> bool {
        output.is_empty()
    }

    fn serialize(output: &Self::Output) -> DatabaseResult<Option<serde_json::Value>> {
        output
            .to_array()
            .map(|rows| Some(serde_json::Value::Array(rows)))
    }

    fn queueable_relations(output: &Self::Output) -> Vec<String> {
        BelongsToMany::<P, R>::queueable_relations(&output.models)
    }

    fn autoload_output(output: &Self::Output) -> Option<Self::Output> {
        Some(output.with_models(output.models.clone()))
    }

    fn attach_autoload(outputs: &mut [Self::Output]) {
        let mut groups: Vec<_> = outputs.iter().map(|output| output.models.clone()).collect();
        BelongsToMany::<P, R>::attach_autoload(&mut groups);
        for (output, models) in outputs.iter_mut().zip(groups) {
            *output = output.with_models(models);
        }
    }

    fn push_loaded<'a>(
        output: &'a Self::Output,
        context: &'a mut super::PushContext,
    ) -> DatabaseFuture<'a, (Option<Self::Output>, DatabaseResult<bool>)> {
        Box::pin(async move {
            let (models, result) =
                BelongsToMany::<P, R>::push_loaded(&output.models, context).await;
            (models.map(|models| output.with_models(models)), result)
        })
    }

    #[track_caller]
    fn match_results<'a>(
        &'a self,
        parents: &'a [&'a P],
    ) -> DatabaseFuture<'a, DatabaseResult<Vec<Self::Output>>> {
        let matches = Relation::match_results(&self.relation, parents);
        Box::pin(async move {
            matches
                .await?
                .into_iter()
                .map(|models| JoinedCollection::new(models, self.accessor))
                .collect()
        })
    }

    #[track_caller]
    fn match_results_in_transaction<'a>(
        &'a self,
        parents: &'a [&'a P],
        transaction: &'a mut Transaction,
    ) -> DatabaseFuture<'a, DatabaseResult<Vec<Self::Output>>> {
        let matches = self
            .relation
            .match_results_in_transaction(parents, transaction);
        Box::pin(async move {
            matches
                .await?
                .into_iter()
                .map(|models| JoinedCollection::new(models, self.accessor))
                .collect()
        })
    }
}

impl<P: Model, R: Model, J: JoinRow> Relation for JoinRelation<P, R, J, false> {
    type Parent = P;
    type Output = RelatedCollection<R>;

    fn is_empty_collection(output: &Self::Output) -> bool {
        output.is_empty()
    }

    fn serialize(output: &Self::Output) -> DatabaseResult<Option<serde_json::Value>> {
        BelongsToMany::<P, R>::serialize(output)
    }

    fn queueable_relations(output: &Self::Output) -> Vec<String> {
        BelongsToMany::<P, R>::queueable_relations(output)
    }

    fn autoload_output(output: &Self::Output) -> Option<Self::Output> {
        BelongsToMany::<P, R>::autoload_output(output)
    }

    fn attach_autoload(outputs: &mut [Self::Output]) {
        BelongsToMany::<P, R>::attach_autoload(outputs);
    }

    fn push_loaded<'a>(
        output: &'a Self::Output,
        context: &'a mut super::PushContext,
    ) -> DatabaseFuture<'a, (Option<Self::Output>, DatabaseResult<bool>)> {
        BelongsToMany::<P, R>::push_loaded(output, context)
    }

    #[track_caller]
    fn match_results<'a>(
        &'a self,
        parents: &'a [&'a P],
    ) -> DatabaseFuture<'a, DatabaseResult<Vec<Self::Output>>> {
        self.relation.match_results(parents)
    }

    #[track_caller]
    fn match_results_in_transaction<'a>(
        &'a self,
        parents: &'a [&'a P],
        transaction: &'a mut Transaction,
    ) -> DatabaseFuture<'a, DatabaseResult<Vec<Self::Output>>> {
        self.relation
            .match_results_in_transaction(parents, transaction)
    }
}

impl<P: Model, R: Model, J: JoinRow, const READ: bool> ExistenceRelation
    for JoinRelation<P, R, J, READ>
where
    Self: Relation<Parent = P>,
{
    fn get_relation_existence_query(
        &self,
        connection: &Connection,
        parent_table: &str,
    ) -> DatabaseResult<query::Builder<'static>> {
        self.relation
            .get_relation_existence_query(connection, parent_table)
    }
}

impl<P: Model, R: Model, J: JoinRow, const READ: bool> NestedRelation
    for JoinRelation<P, R, J, READ>
where
    Self: Relation<Parent = P>,
{
    type Related = R;

    fn aggregate_source(&self, parents: &[&P]) -> DatabaseResult<RelationCountQuery> {
        self.relation.aggregate_source(parents)
    }

    fn __aggregate_subquery(
        &self,
        connection: &crate::database::Connection,
        parent_table: &str,
        operation: super::super::RelationAggregate<'_>,
    ) -> DatabaseResult<Option<crate::database::query::Builder<'static>>> {
        super::NestedRelation::__aggregate_subquery(
            &self.relation,
            connection,
            parent_table,
            operation,
        )
    }

    fn resolve_route_child<'a>(
        &'a self,
        parent: &'a P,
        binding: crate::routing::BindingContext<'a>,
    ) -> crate::http::HttpFuture<'a, Result<Option<R>, crate::http::HttpError>> {
        self.relation.resolve_route_child(parent, binding)
    }

    fn with_nested(self, nested: EagerLoads<R>) -> Self {
        Self::new(self.relation.with_nested(nested), self.accessor)
    }

    fn with_eager_query(self, query: Arc<Builder<'static, R>>) -> DatabaseResult<Self> {
        Ok(Self::new(
            self.relation.with_eager_query(query)?,
            self.accessor,
        ))
    }

    fn with_path_columns(self, columns: Vec<String>) -> DatabaseResult<Self> {
        Ok(Self::new(
            self.relation.with_path_columns(columns)?,
            self.accessor,
        ))
    }

    fn with_path_constraint(
        self,
        constraint: impl Fn(query::Conditions, &str) -> query::Conditions + Send + Sync + 'static,
    ) -> DatabaseResult<Self> {
        Ok(Self::new(
            self.relation.with_path_constraint(constraint)?,
            self.accessor,
        ))
    }
}

impl<P: Model, R: Model, J: JoinRow, const READ: bool> ConstrainableRelation
    for JoinRelation<P, R, J, READ>
where
    Self: Relation<Parent = P>,
{
    type Related = R;

    fn constrain_query(
        self,
        configure: impl Fn(Builder<'static, R>) -> Builder<'static, R> + Send + Sync + 'static,
    ) -> Self {
        Self::new(self.relation.constrain_query(configure), self.accessor)
    }

    fn __apply_declared_conditions(self, conditions: crate::database::query::Conditions) -> Self {
        Self::new(
            self.relation.__apply_declared_conditions(conditions),
            self.accessor,
        )
    }
}
