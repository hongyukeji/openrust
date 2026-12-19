use std::{collections::BTreeMap, future::Future, panic::Location};

use crate::database::{
    Connection, DatabaseError, DatabaseResult, Transaction, Value, Values,
    events::with_query_caller,
};

use super::{
    Attributes, Builder, Changes, Key, Model, ModelState, NamedRelations,
    casts::{self, AttributeCast, CastOverrides, EncryptedCast},
    concerns::{
        has_events::{ModelEvent::*, fire_declared_updated, fire_with_transaction},
        has_relationships::load_eager_with_transaction,
        has_timestamps::timestamp,
    },
    model_write::InstanceArithmetic,
    soft_deletes, touches,
};

fn connection<M: Model>(model: &M) -> DatabaseResult<Connection> {
    model.get_connection()
}

fn transaction_connection<M: Model>(
    model: &M,
    transaction: &Transaction,
) -> DatabaseResult<Connection> {
    if transaction.transaction_level() == 0 {
        return Err(DatabaseError::TransactionClosed);
    }
    let connection = transaction.query_connection();
    let mismatch = match &model.state().connection {
        Some(source) => !transaction.belongs_to(source),
        None => model
            .resolve_connection_name()?
            .as_deref()
            .is_some_and(|name| name != connection.get_name()),
    };
    if mismatch {
        return Err(DatabaseError::InvalidQuery("model transaction connection"));
    }
    Ok(connection.clone())
}

fn operation_connection<M: Model>(
    model: &M,
    transaction: Option<&Transaction>,
) -> DatabaseResult<Connection> {
    match transaction {
        Some(transaction) => transaction_connection(model, transaction),
        None => connection(model),
    }
}

fn table<'a>(
    connection: &Connection,
    transaction: Option<&'a mut Transaction>,
    name: &str,
) -> crate::database::query::Builder<'a> {
    match transaction {
        Some(transaction) => transaction.table(name),
        None => connection.table(name),
    }
}

fn persisted_key<M: Model>(model: &M) -> DatabaseResult<Value> {
    let state = model.state();
    state
        .original
        .get(M::metadata().primary_key)
        .or_else(|| model.get_key())
        .filter(|value| !matches!(value, Value::Null))
        .cloned()
        .ok_or(DatabaseError::InvalidQuery("model primary key"))
}

fn persistence_table<M: Model>(model: &M) -> &'static str {
    model.get_table()
}

pub(super) fn check_update_columns<'a, M: Model>(
    columns: impl IntoIterator<Item = &'a str>,
    overrides: &CastOverrides,
) -> DatabaseResult<()> {
    for column in columns {
        let name = column.split_once("->").map_or(column, |(name, _)| name);
        let name = name.rsplit_once('.').map_or(name, |(_, field)| field);
        if matches!(
            casts::cast_for::<M>(name, overrides),
            Some(AttributeCast::Encrypted(EncryptedCast::Typed(_)))
        ) {
            return Err(DatabaseError::InvalidQuery(
                "类型化加密列须使用模型的整列赋值",
            ));
        }
    }
    Ok(())
}

pub(super) fn scoped_model<'a, M: Model>(
    model: &M,
    query: crate::database::query::Builder<'a>,
) -> DatabaseResult<crate::database::query::Builder<'a>> {
    let state = model.state();
    if let Some(identity) = state.pivot_identity {
        let query = identity.constrain(query, &state.original)?;
        if let Some(key) = state.original.get(M::metadata().primary_key)
            && *key != Value::Null
            && !identity
                .columns()
                .any(|column| column == M::metadata().primary_key)
        {
            return Ok(query.r#where(M::metadata().primary_key, "=", key.clone()));
        }
        Ok(query)
    } else {
        Ok(query.r#where(M::metadata().primary_key, "=", persisted_key(model)?))
    }
}

pub(super) fn reload_query<M: Model>(model: &M) -> DatabaseResult<Builder<'static, M>> {
    reload_query_on(model, &connection(model)?)
}

fn reload_query_on<M: Model>(
    model: &M,
    connection: &Connection,
) -> DatabaseResult<Builder<'static, M>> {
    let query = Builder::for_model(model, connection)
        .with_only(M::with_default_relations)
        .enable_default_counts()
        .without_global_scopes()
        .use_write_pdo();
    query.for_persisted_model(model)
}

#[doc(hidden)]
pub struct __DeclaredKey<'a, K>(pub &'a K);

#[doc(hidden)]
pub trait __BindDeclaredKey {
    fn __bind_declared_key(self) -> DatabaseResult<Value>;
}

// 宏优先选用与类型化查询相同的数据库转换，保留其绑定错误。
impl<'a, K> __BindDeclaredKey for &&__DeclaredKey<'a, K>
where
    &'a K: TryInto<Value>,
    <&'a K as TryInto<Value>>::Error: Into<DatabaseError>,
{
    fn __bind_declared_key(self) -> DatabaseResult<Value> {
        self.0.try_into().map_err(Into::into)
    }
}

impl<K: serde::Serialize> __BindDeclaredKey for &__DeclaredKey<'_, K> {
    fn __bind_declared_key(self) -> DatabaseResult<Value> {
        super::column_aggregate::encode(self.0)
    }
}

#[doc(hidden)]
pub trait __CompareDeclaredKey<K> {
    fn __compare_declared_key(self, other: &K) -> bool;
}

impl<K: PartialEq> __CompareDeclaredKey<K> for &&__DeclaredKey<'_, K> {
    fn __compare_declared_key(self, other: &K) -> bool {
        self.0 == other
    }
}

impl<K: serde::Serialize> __CompareDeclaredKey<K> for &__DeclaredKey<'_, K> {
    fn __compare_declared_key(self, other: &K) -> bool {
        let encode = super::column_aggregate::encode;
        matches!((encode(self.0), encode(other)), (Ok(key), Ok(other)) if key == other)
    }
}

#[doc(hidden)]
pub fn __same_declared_connection<M: Model>(model: &M, other: &M) -> bool {
    match (model.get_connection_name(), other.get_connection_name()) {
        (Some(name), Some(other)) => name == other,
        (None, None) => true,
        (Some(name), None) | (None, Some(name)) => {
            crate::database::Db::default_connection_name().is_ok_and(|default| name == default)
        }
    }
}

#[doc(hidden)]
#[track_caller]
pub fn __fresh_declared<M: Model>(
    model: &M,
    key: DatabaseResult<Value>,
) -> impl Future<Output = DatabaseResult<Option<M>>> + Send + use<M> {
    let read = declared_key_query(model, key).map(|query| query.use_write_connection().first());
    async move { read?.await }
}

fn declared_key_query<M: Model>(
    model: &M,
    key: DatabaseResult<Value>,
) -> DatabaseResult<Builder<'static, M>> {
    let key = key?;
    let query = model.new_query()?;
    let column = query.qualify_query_column(M::metadata().primary_key);
    Ok(query.filter(crate::database::query::col(column).eq(key)))
}

#[doc(hidden)]
#[track_caller]
pub fn __update_declared_values<M: Model>(
    model: &M,
    key: DatabaseResult<Value>,
    values: Values,
) -> impl Future<Output = DatabaseResult<u64>> + Send + use<M> {
    let write = declared_key_query(model, key).and_then(|mut query| {
        query.bind_source_connection()?;
        Ok(query.update_values(values))
    });
    async move { write?.await }
}

#[doc(hidden)]
#[track_caller]
pub fn __update_declared_version<M: Model>(
    model: &M,
    key: DatabaseResult<Value>,
    column: &str,
    expected: i64,
    values: Values,
) -> impl Future<Output = DatabaseResult<u64>> + Send + use<M> {
    let write = declared_key_query(model, key).and_then(|mut query| {
        let metadata = M::metadata();
        let simple =
            |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if !simple(column)
            || expected < 0
            || expected == i64::MAX
            || column.eq_ignore_ascii_case(metadata.primary_key)
            || [
                metadata.created_at,
                metadata.updated_at,
                metadata.deleted_at,
            ]
            .into_iter()
            .flatten()
            .any(|name| column.eq_ignore_ascii_case(name))
            || values.columns().any(|name| {
                !simple(name)
                    || name.eq_ignore_ascii_case(column)
                    || name.eq_ignore_ascii_case(metadata.primary_key)
            })
        {
            return Err(DatabaseError::InvalidQuery("乐观更新的版本或写入列无效"));
        }
        query.bind_source_connection()?;
        let version = query.qualify_query_column(column);
        query.r#where(&version, "=", expected);
        Ok(query.update_values(values.set(column, expected + 1)))
    });
    async move { write?.await }
}

#[doc(hidden)]
#[track_caller]
pub fn __refresh_declared<'a, M: Model, F>(
    model: &'a mut M,
    read: F,
    loaded: &[Option<&str>],
) -> impl Future<Output = DatabaseResult<()>> + Send + use<'a, M, F>
where
    F: Future<Output = DatabaseResult<Option<M>>> + Send + 'a,
{
    let names = loaded.iter().flatten().copied().collect::<Vec<_>>();
    let relations = NamedRelations::<M>::prepare(&names);
    with_query_caller(Location::caller(), async move {
        let mut current = read
            .await?
            .ok_or(DatabaseError::ModelNotFound(model.get_table()))?;
        load_eager_with_transaction(
            relations?.on_writer(),
            std::slice::from_mut(&mut current),
            None,
        )
        .await?;
        *model = current;
        Ok(())
    })
}

pub(super) async fn refresh<'a, M: Model>(
    model: &'a mut M,
    mut transaction: Option<&mut Transaction>,
) -> DatabaseResult<&'a mut M> {
    if !model.state().exists {
        return Ok(model);
    }

    let loaded = if let Some(tx) = transaction.as_deref_mut() {
        let connection = transaction_connection(model, tx)?;
        reload_query_on(model, &connection)?
            .lock_for_update()
            .limit(1)
            .get_with_transaction(Some(tx))
            .await?
            .into_iter()
            .next()
    } else {
        Box::pin(reload_query(model)?.first()).await?
    }
    .ok_or(DatabaseError::ModelNotFound(model.get_table()))?;
    let state = model.state_mut();
    if let Some(link) = state.detached_autoload.take() {
        state.relations = link.visible_relations(state, |_| true);
    }
    let names = state.relations.reloadable_names();
    let paths: Vec<_> = names.iter().map(String::as_str).collect();
    state.attributes = loaded.state().attributes.clone();
    state.invalidate_value_objects();
    model.__refresh_declared_columns();
    let loads = NamedRelations::<M>::prepare(&paths)?;
    load_eager_with_transaction(loads.on_writer(), std::slice::from_mut(model), transaction)
        .await?;
    let state = model.state_mut();
    state.original.clone_from(&state.attributes);
    Ok(model)
}

pub(super) async fn update_values<M: Model>(
    model: &mut M,
    mut values: Values,
) -> DatabaseResult<()> {
    if !model.state().exists {
        return Err(DatabaseError::ModelNotFound(model.get_table()));
    }
    if values.is_empty() {
        let mut refreshing = M::from_state(model.state().clone());
        M::without_events(refresh(&mut refreshing, None)).await?;
        *model.state_mut() = refreshing.state().clone();
        model.__refresh_declared_columns();
        model.__sync_declared_relations();
        return Ok(());
    }
    check_update_columns::<M>(values.columns(), &model.state().casts)?;
    let connection = connection(model)?;
    if let Some(column) = M::metadata().updated_at {
        let qualified = format!("{}.{}", model.get_table(), column);
        if !values
            .columns()
            .any(|name| name == column || name == qualified)
        {
            let query = Builder::for_model(model, &connection);
            values = values.set(column, query.update_timestamp(column).await?);
        }
    }

    let state = model.state().clone();
    let saved = connection
        .transaction_boxed(
            move |transaction| {
                let mut updating = M::from_state(state.clone());
                let values = values.clone();
                Box::pin(async move {
                    let query = transaction.table(persistence_table(&updating));
                    scoped_model(&updating, query)?
                        .update_values(values)
                        .await?;
                    M::without_events(refresh(&mut updating, Some(transaction))).await?;
                    Ok(updating.state().clone())
                })
            },
            1,
        )
        .await?;
    *model.state_mut() = saved;
    model.__refresh_declared_columns();
    model.__sync_declared_relations();
    Ok(())
}

pub(super) async fn save<M: Model>(
    model: &mut M,
    transaction: Option<&mut Transaction>,
) -> DatabaseResult<bool> {
    save_with_touch(model, transaction, true).await
}

enum WriteMode<'a> {
    Normal,
    UpdateDeclared(&'a mut bool, Option<UpdateGuard<'a>>),
    Ignore(Option<&'a [&'a str]>),
    CreateDeclared {
        columns: &'static [&'static str],
        required: &'static [&'static str],
    },
    Arithmetic(&'a BTreeMap<&'static str, Value>, &'a Values),
}

pub(super) async fn create_declared<M: Model>(
    mut model: M,
    mut attributes: super::model_write::CreateAttributes,
    columns: &'static [&'static str],
    required: &'static [&'static str],
    transaction: Option<&mut Transaction>,
    touch: bool,
) -> DatabaseResult<M> {
    let connection = operation_connection(&model, transaction.as_deref())?;
    model.state_mut().connection = Some(connection);
    let changes = M::__creating(&attributes.values, &attributes.untyped, None).await?;
    attributes.values.extend(changes);
    model.force_fill_async(attributes.values).await?;
    save_declared(&mut model, columns, required, transaction, touch).await?;
    Ok(model)
}

pub(super) async fn save_declared<M: Model>(
    model: &mut M,
    columns: &'static [&'static str],
    required: &'static [&'static str],
    transaction: Option<&mut Transaction>,
    touch: bool,
) -> DatabaseResult<()> {
    if !save_model(
        model,
        transaction,
        touch,
        WriteMode::CreateDeclared { columns, required },
        None,
    )
    .await?
    {
        return Err(DatabaseError::InvalidQuery("模型创建已被取消"));
    }
    Ok(())
}

pub(super) enum BatchWrite {
    Insert,
    Upsert {
        unique_by: Vec<&'static str>,
        updates: Vec<&'static str>,
    },
}

impl BatchWrite {
    async fn run(
        &self,
        query: crate::database::query::Builder<'_>,
        rows: &[Attributes],
    ) -> DatabaseResult<u64> {
        match self {
            Self::Insert => query.insert_count(rows).await,
            Self::Upsert { unique_by, updates } => {
                query.upsert_declared(rows, unique_by, updates).await
            }
        }
    }
}

pub(super) async fn write_declared_rows<M: Model>(
    rows: Vec<super::Assignments<M>>,
    required: &[&'static str],
    mut write: BatchWrite,
) -> DatabaseResult<u64> {
    if rows.is_empty() {
        return Ok(0);
    }
    let draft = M::from_state(ModelState::default());
    let connection = draft.get_connection()?;
    let table = draft.get_table();
    let time = declared_insert_timestamp::<M>(&connection)?;
    if let BatchWrite::Upsert { updates, .. } = &mut write
        && let Some(column) = M::metadata().updated_at
        && !updates.contains(&column)
    {
        updates.push(column);
    }
    let mut prepared = Vec::with_capacity(rows.len());
    for fields in rows {
        let mut model = M::from_state(ModelState::default());
        model.state_mut().connection = Some(connection.clone());
        model
            .force_fill_async(fields.resolve(Some(&connection)).await?)
            .await?;
        prepared.push(prepare_declared_model(&connection, model, required, time.as_ref()).await?);
    }

    // 不同列形状需要单独写入，以保留每行省略列的数据库默认值。
    let mut runs =
        prepared.chunk_by(|left, right| !left.is_empty() && left.keys().eq(right.keys()));
    let first = runs.next().expect("批量写入已检查至少有一行");
    let Some(second) = runs.next() else {
        return write.run(connection.table(table), first).await;
    };
    let mut transaction = connection.begin_transaction().await?;
    let result = async {
        let mut written = 0;
        for rows in [first, second].into_iter().chain(runs) {
            written += write.run(transaction.table(table), rows).await?;
        }
        Ok(written)
    }
    .await;
    finish_transaction(&mut transaction, result).await
}

pub(super) fn declared_insert_timestamp<M: Model>(
    connection: &Connection,
) -> DatabaseResult<Option<Value>> {
    let metadata = M::metadata();
    (metadata.created_at.is_some() || metadata.updated_at.is_some())
        .then(|| timestamp(connection, metadata.date_format))
        .transpose()
}

pub(super) async fn prepare_declared_model<M: Model>(
    connection: &Connection,
    mut model: M,
    required: &[&'static str],
    time: Option<&Value>,
) -> DatabaseResult<Attributes> {
    if model.uses_unique_ids_for_instance() {
        model.set_unique_ids().await?;
    }
    let mut attributes = std::mem::take(&mut model.state_mut().attributes);
    if let Some(time) = time {
        let metadata = M::metadata();
        for column in [metadata.created_at, metadata.updated_at]
            .into_iter()
            .flatten()
        {
            attributes
                .entry(column.into())
                .or_insert_with(|| time.clone());
        }
    }
    require_declared_columns(model.get_table(), required, &attributes)?;
    casts::normalize_dates_for_storage::<M>(&mut attributes, &model.state().casts, connection)?;
    casts::validate_encrypted_values::<M>(&attributes, &model.state().casts, Some(connection))?;
    Ok(attributes)
}

fn require_declared_columns(
    table: &'static str,
    required: &[&'static str],
    attributes: &Attributes,
) -> DatabaseResult<()> {
    let columns: Vec<_> = required
        .iter()
        .copied()
        .filter(|column| !attributes.contains_key(*column))
        .collect();
    if columns.is_empty() {
        Ok(())
    } else {
        Err(DatabaseError::MissingModelColumns {
            model: table,
            columns,
        })
    }
}

pub(super) async fn run_declared_update_hook<M: Model>(
    model: &mut M,
    before: &mut Option<M>,
) -> DatabaseResult<bool> {
    if !M::__has_update_hook() {
        return Ok(true);
    }
    let previous = before.take().expect("声明式更新必须提供模型快照");
    let after = model
        .__update_snapshot()
        .expect("声明式更新必须提供模型快照");
    let changes = Changes::between(previous, after)?;
    if changes.is_empty() {
        return Ok(false);
    }
    model.__updating(&changes).await?;
    let pending = model.__declared_column_changes()?;
    model.state_mut().apply_attributes(pending);
    let changed = changes.remains_changed(model)?;
    *before = Some(changes.into_before());
    Ok(changed)
}

pub(super) async fn save_declared_update<M: Model>(
    model: &mut M,
    before: Option<M>,
    written: &mut bool,
) -> DatabaseResult<bool> {
    let connection = connection(model)?;
    let mut transaction = crate::database::transaction::joined(Some(&connection))?;
    save_model(
        model,
        transaction.as_mut(),
        true,
        WriteMode::UpdateDeclared(written, None),
        before,
    )
    .await
}

pub(crate) struct UpdateGuard<'a> {
    pub expected: &'a Attributes,
    pub exact_text: Option<(&'a str, &'a str)>,
    pub required_change: &'a str,
}

/// 保留声明式更新生命周期，将旧值校验合并到同一条更新语句。
pub(crate) async fn save_guarded_update<M: Model>(
    model: &mut M,
    before: M,
    expected: UpdateGuard<'_>,
) -> DatabaseResult<bool> {
    let mut before = Some(before);
    if !model.state().exists || !run_declared_update_hook(model, &mut before).await? {
        return Ok(false);
    }
    let connection = connection(model)?;
    let mut transaction = crate::database::transaction::joined(Some(&connection))?;
    let mut written = false;
    save_model(
        model,
        transaction.as_mut(),
        true,
        WriteMode::UpdateDeclared(&mut written, Some(expected)),
        before,
    )
    .await?;
    Ok(written)
}

pub(super) async fn update_declared_arithmetic<M: Model>(
    model: &mut M,
    attributes: super::Attributes,
    arithmetic: Vec<InstanceArithmetic>,
    hold: impl FnOnce(&mut M) + Send,
    mut before: Option<M>,
) -> DatabaseResult<bool> {
    check_update_columns::<M>(
        arithmetic.iter().map(|step| step.sql.column),
        &model.state().casts,
    )?;
    let previous = model.state().original.clone();
    let connection = connection(model)?;
    let mut transaction = connection.begin_transaction().await?;
    let updating = &mut *model;
    let result = transaction
        .scope_work(|transaction| {
            Box::pin(async move {
                let model = updating;
                let explicit: Vec<_> = arithmetic
                    .iter()
                    .map(|step| step.sql.column)
                    .filter(|column| attributes.contains_key(*column))
                    .collect();
                let changes = model.__declared_column_changes()?;
                model.state_mut().apply_attributes(changes);
                model.force_fill_async(attributes).await?;

                let mut computed = BTreeMap::new();
                let mut expressions = Vec::new();
                for step in arithmetic {
                    let column = step.sql.column;
                    let current = model.get_attribute(column).cloned().ok_or_else(|| {
                        DatabaseError::MissingAttribute {
                            model: model.get_table(),
                            attribute: column.to_owned(),
                        }
                    })?;
                    let value = (step.apply)(current)?;
                    model.set_attribute(column, value.clone());
                    if !explicit.contains(&column) {
                        computed.insert(column, value);
                        expressions.push(step.sql);
                    }
                }
                let expressions = Values::new().with_arithmetic(&connection, expressions)?;
                hold(model);
                if !run_declared_update_hook(model, &mut before).await? {
                    return Ok(true);
                }
                save_model(
                    model,
                    Some(transaction),
                    true,
                    WriteMode::Arithmetic(&computed, &expressions),
                    before,
                )
                .await
            })
        })
        .await;
    let result = finish_transaction(&mut transaction, result).await;
    if result.is_err() {
        model.state_mut().original = previous;
    }
    result
}

async fn insert_declared_row<M: Model>(
    model: &M,
    connection: &Connection,
    transaction: Option<&mut Transaction>,
    mut attributes: super::Attributes,
    columns: &'static [&'static str],
) -> DatabaseResult<super::Attributes> {
    let table_name = model.get_table();
    let incrementing = model.get_incrementing_for_instance();
    let casts = model.state().casts.clone();
    if let Some(transaction) = transaction {
        return read_inserted_row::<M>(
            transaction,
            table_name,
            incrementing,
            casts,
            attributes,
            columns,
        )
        .await;
    }
    connection
        .transaction_boxed(
            move |transaction| {
                let attributes = std::mem::take(&mut attributes);
                Box::pin(read_inserted_row::<M>(
                    transaction,
                    table_name,
                    incrementing,
                    casts.clone(),
                    attributes,
                    columns,
                ))
            },
            1,
        )
        .await
}

async fn read_inserted_row<M: Model>(
    transaction: &mut Transaction,
    table_name: &'static str,
    incrementing: bool,
    casts: CastOverrides,
    attributes: Attributes,
    columns: &'static [&'static str],
) -> DatabaseResult<Attributes> {
    let key = M::metadata().primary_key;
    let returning = matches!(
        transaction.get_connection().get_driver_name(),
        "pgsql" | "sqlite"
    );
    let query = transaction.table(table_name);
    let row = if returning {
        query.insert_returning_row(attributes, columns).await?
    } else {
        let pk = if let Some(pk) = attributes.get(key).cloned() {
            query.insert(std::slice::from_ref(&attributes)).await?;
            pk
        } else if incrementing {
            query.insert_get_id_for(attributes, key).await?
        } else {
            return Err(DatabaseError::InvalidQuery("读取新模型需要主键"));
        };
        transaction
            .table(table_name)
            .r#where(key, "=", pk)
            .select(columns.iter().copied())
            .first_row()
            .await?
            .ok_or(DatabaseError::ModelNotFound(table_name))?
    };
    let attributes: Attributes = row.into_columns()?.into_iter().collect();
    // 在提交插入前用公开字段类型检验数据库返回值。
    M::__hydrate(ModelState::hydrated_attributes(
        attributes.clone(),
        transaction.get_connection().clone(),
        casts,
    ))?;
    Ok(attributes)
}

pub(super) async fn save_or_ignore<M: Model>(
    model: &mut M,
    unique_by: Option<&[&str]>,
) -> DatabaseResult<bool> {
    if model.state().exists {
        return Err(DatabaseError::InvalidQuery(
            "已存在的模型不能使用 saveOrIgnore",
        ));
    }
    save_model(model, None, true, WriteMode::Ignore(unique_by), None).await
}

pub(super) async fn finish_transaction<T>(
    transaction: &mut Transaction,
    result: DatabaseResult<T>,
) -> DatabaseResult<T> {
    match result {
        Ok(saved) => {
            transaction.commit().await?;
            Ok(saved)
        }
        Err(error) => {
            transaction.roll_back(None).await?;
            Err(error)
        }
    }
}

pub(super) async fn save_or_fail<M: Model>(model: &mut M) -> DatabaseResult<bool> {
    let mut transaction = connection(model)?.begin_transaction().await?;
    let result = model.save_in_transaction(&mut transaction).await;
    finish_transaction(&mut transaction, result).await
}

pub(super) async fn delete_or_fail<M: Model>(model: &mut M) -> DatabaseResult<bool> {
    if !model.state().exists {
        return Ok(false);
    }
    let mut transaction = connection(model)?.begin_transaction().await?;
    let result = model.delete_in_transaction(&mut transaction).await;
    finish_transaction(&mut transaction, result).await
}

pub(in crate::database::eloquent) async fn save_with_touch<M: Model>(
    model: &mut M,
    transaction: Option<&mut Transaction>,
    touch: bool,
) -> DatabaseResult<bool> {
    save_model(model, transaction, touch, WriteMode::Normal, None).await
}

fn update_attributes<M: Model>(model: &M, before: Option<&M>) -> DatabaseResult<Attributes> {
    match before {
        Some(before) => Ok(Changes::differences(before, model)?
            .into_iter()
            .map(|change| (change.column.into(), change.new))
            .collect()),
        None => model.get_dirty(),
    }
}

async fn save_model<M: Model>(
    model: &mut M,
    mut transaction: Option<&mut Transaction>,
    touch: bool,
    mut mode: WriteMode<'_>,
    update_before: Option<M>,
) -> DatabaseResult<bool> {
    let metadata = M::metadata();
    let changes = model.__declared_column_changes()?;
    model.state_mut().apply_attributes(changes);
    if update_before.is_some() && update_attributes(model, update_before.as_ref())?.is_empty() {
        return Ok(true);
    }
    let connection = operation_connection(model, transaction.as_deref())?;
    if !fire_with_transaction(model, &connection, Saving, true, transaction.as_deref_mut()).await? {
        return Ok(false);
    }
    let exists = model.state().exists;
    if !exists && model.uses_unique_ids_for_instance() {
        model.set_unique_ids().await?;
    }
    if exists && update_before.is_none() && model.get_dirty()?.is_empty() {
        return finish_save(model, &connection, transaction).await;
    }
    if !fire_with_transaction(
        model,
        &connection,
        if exists { Updating } else { Creating },
        true,
        transaction.as_deref_mut(),
    )
    .await?
    {
        return Ok(false);
    }
    let mut attributes = if exists {
        update_attributes(model, update_before.as_ref())?
    } else {
        let mut attributes = model.state().attributes.clone();
        attributes.extend(model.__declared_column_changes()?);
        attributes
    };
    if update_before.is_some() && attributes.is_empty() {
        return Ok(true);
    }

    let (created_at, updated_at) = model
        .state()
        .pivot_identity
        .map_or((metadata.created_at, metadata.updated_at), |identity| {
            identity.timestamps
        });
    let timestamp_columns = [updated_at, if exists { None } else { created_at }];
    let missing =
        timestamp_columns.map(|column| column.filter(|column| !attributes.contains_key(*column)));
    if missing.iter().any(Option::is_some) {
        let time = timestamp(&connection, metadata.date_format)?;
        attributes.extend(
            missing
                .into_iter()
                .flatten()
                .map(|column| (column.into(), time.clone())),
        );
    }

    if let WriteMode::CreateDeclared { required, .. } = mode {
        require_declared_columns(model.get_table(), required, &attributes)?;
    }

    if exists && attributes.is_empty() {
        return finish_save(model, &connection, transaction).await;
    }
    casts::normalize_dates_for_storage::<M>(&mut attributes, &model.state().casts, &connection)?;
    super::casts::validate_encrypted_values::<M>(
        &attributes,
        &model.state().casts,
        Some(&connection),
    )?;
    if let Some(identity) = model.state().pivot_identity {
        for column in identity.columns() {
            if attributes
                .keys()
                .any(|name| name != column && name.eq_ignore_ascii_case(column))
            {
                return Err(DatabaseError::InvalidQuery(
                    "pivot model cannot replace relationship keys",
                ));
            }
            if attributes
                .get(column)
                .or_else(|| model.state().attributes.get(column))
                != model.state().original.get(column)
            {
                return Err(DatabaseError::InvalidQuery(
                    "pivot model cannot replace relationship keys",
                ));
            }
        }
    }
    let mut update_key = None;
    if let WriteMode::CreateDeclared { columns, .. } = mode {
        attributes = Box::pin(insert_declared_row(
            model,
            &connection,
            transaction.as_deref_mut(),
            attributes,
            columns,
        ))
        .await?;
    } else {
        let query = table(
            &connection,
            transaction.as_deref_mut(),
            persistence_table(model),
        );
        if let WriteMode::Ignore(unique_by) = mode {
            // 上游在插入前将时间戳合并到实例，忽略冲突时仍保留待保存属性。
            model.state_mut().apply_attributes(attributes.clone());
            if attributes.is_empty() {
                model.state_mut().connection = Some(connection.clone());
                return finish_save(model, &connection, transaction).await;
            }
            // 将驱动插入分支置于堆上，避免其 Future 扩大所有普通模型保存的调用栈。
            let rows = Box::pin(query.insert_or_ignore_returning(
                std::slice::from_ref(&attributes),
                &["*"],
                unique_by,
            ))
            .await?;
            model.state_mut().connection = Some(connection.clone());
            let Some(row) = rows.first() else {
                return Ok(false);
            };
            if model.get_incrementing_for_instance() {
                let id = row
                    .get(metadata.primary_key)
                    .cloned()
                    .ok_or(DatabaseError::InvalidQuery("插入结果缺少主键"))?;
                attributes.insert(metadata.primary_key.into(), id);
            }
        } else if exists {
            let query = match update_before.as_ref() {
                Some(before) if model.state().pivot_identity.is_none() => {
                    let key = before.__update_key()?;
                    if key == Value::Null {
                        return Err(DatabaseError::InvalidQuery("模型缺少主键"));
                    }
                    let query = query.r#where(metadata.primary_key, "=", key.clone());
                    update_key = Some(key);
                    query
                }
                _ => scoped_model(model, query)?,
            };
            if let WriteMode::UpdateDeclared(_, Some(expected)) = &mode {
                // 钩子可以附加修改，但不能撤销目标字段后仅凭附加修改报告成功。
                if matches!(
                    attributes.get(expected.required_change),
                    None | Some(Value::Null)
                ) || attributes.contains_key(metadata.primary_key)
                {
                    return Ok(false);
                }
                let mut query = query;
                if let Some((column, text)) = expected.exact_text {
                    if attributes.contains_key(column) {
                        return Ok(false);
                    }
                    query = query.where_exact_text(column, text);
                }
                for (column, value) in expected.expected {
                    query = if value == &Value::Null {
                        query.where_null(column)
                    } else {
                        query.r#where(column, "=", value.clone())
                    };
                }
                if query.update(attributes.clone()).await? == 0 {
                    return Ok(false);
                }
            } else if let WriteMode::Arithmetic(computed, expressions) = mode {
                let mut values = Values::from(attributes.clone());
                for (column, operand) in expressions.assignments() {
                    // 事件若改写了值，直接保存事件决定的值。
                    if attributes.contains_key(column)
                        && attributes.get(column) == computed.get(column.as_str())
                    {
                        values = values.set(column, operand.clone());
                    }
                }
                Box::pin(query.update_values(values)).await?;
            } else {
                query.update(attributes.clone()).await?;
            }
        } else if model.get_incrementing_for_instance() {
            let id = query
                .insert_get_id_for(attributes.clone(), metadata.primary_key)
                .await?;
            // MySQL 驱动用空值或零表示数据库没有生成主键。
            if !matches!(id, Value::Null | Value::Integer(0) | Value::Unsigned(0))
                || !attributes.contains_key(metadata.primary_key)
            {
                attributes.insert(metadata.primary_key.into(), id);
            }
        } else if attributes.is_empty() {
            return finish_save(model, &connection, transaction).await;
        } else {
            query.insert(std::slice::from_ref(&attributes)).await?;
        }
    }

    let declared_write = if let WriteMode::UpdateDeclared(written, _) = &mut mode {
        **written = true;
        true
    } else {
        false
    };
    let mut written = update_before.as_ref().map(|_| attributes.clone());
    let state = model.state_mut();
    state.apply_attributes(attributes.clone());
    if exists {
        state.changes.clone_from(&attributes);
    } else {
        state.was_recently_created = true;
    }
    state.exists = true;
    state.connection = Some(connection.clone());
    if !metadata.refreshes.is_empty() {
        let refreshed =
            refresh_saved_attributes(model, &connection, transaction.as_deref_mut()).await;
        match refreshed {
            Ok(mut refreshed) => {
                let state = model.state_mut();
                if let Some(written) = &mut written {
                    // 回读仍同步数据库快照，保留未被本次更新写入的本地编辑。
                    let pending: Vec<_> = refreshed
                        .keys()
                        .filter(|name| {
                            !written.contains_key(*name)
                                && state.attributes.get(*name) != state.original.get(*name)
                        })
                        .cloned()
                        .collect();
                    written.extend(refreshed.clone());
                    for name in pending {
                        refreshed.remove(&name);
                    }
                }
                if exists {
                    for (column, value) in &refreshed {
                        if state.original.get(column) == Some(value) {
                            state.changes.remove(column);
                        } else {
                            state.changes.insert(column.clone(), value.clone());
                        }
                    }
                }
                state.apply_attributes(refreshed);
            }
            Err(error) => return Err(error),
        }
    }
    if let (Some(written), Some(key)) = (&mut written, update_key) {
        written.entry(metadata.primary_key.into()).or_insert(key);
    }
    let persisted = match &written {
        Some(written) => {
            let mut persisted = model.state().original.clone();
            persisted.extend(written.clone());
            persisted
        }
        None => model.state().attributes.clone(),
    };
    model.__refresh_declared_columns();
    let updated = exists
        .then(|| update_snapshots(model, update_before))
        .flatten();
    let result = async {
        fire_with_transaction(
            model,
            &connection,
            if exists { Updated } else { Created },
            false,
            transaction.as_deref_mut(),
        )
        .await?;
        if let Some((before, after)) = updated {
            fire_declared_updated(before, after, &connection, transaction.as_deref_mut()).await?;
        }
        fire_with_transaction(model, &connection, Saved, false, transaction.as_deref_mut()).await?;
        if touch {
            touches::touch_owners(model, &persisted, &connection, transaction).await?;
        }
        Ok(true)
    }
    .await;
    // 声明式更新在写入后同步快照，保存后事件报错也保留已写入的值。
    if declared_write || result.is_ok() {
        let state = model.state_mut();
        if written.is_some() {
            state.original = persisted;
        } else {
            state.original.clone_from(&state.attributes);
        }
    }
    result
}

pub(super) fn is_unique_violation(error: &DatabaseError) -> bool {
    error.is_unique_violation()
}

fn numeric_counter(value: &Value) -> bool {
    match value {
        Value::Integer(_) | Value::Unsigned(_) => true,
        Value::Real(value) => value.is_finite(),
        _ => false,
    }
}

pub(super) fn validate_counter<M: Model>(
    column: &str,
    default: &Value,
    step: &Value,
    extra: &super::Attributes,
) -> DatabaseResult<()> {
    let key = M::metadata().primary_key;
    if column.is_empty()
        || column.contains(['.', '*'])
        || column.eq_ignore_ascii_case(key)
        || extra.keys().any(|name| name.eq_ignore_ascii_case(key))
        || !numeric_counter(default)
        || !numeric_counter(step)
    {
        return Err(DatabaseError::InvalidQuery("related model counter"));
    }
    Ok(())
}

pub(super) async fn increment_related<M: Model>(
    mut model: M,
    column: &str,
    step: Value,
    extra: super::Attributes,
) -> DatabaseResult<M> {
    change_counters(
        &mut model,
        super::Attributes::from([(column.into(), step)]),
        extra,
        false,
    )
    .await?;
    Ok(model)
}

pub(super) async fn change_counters<M: Model>(
    model: &mut M,
    columns: super::Attributes,
    mut extra: super::Attributes,
    decrement: bool,
) -> DatabaseResult<u64> {
    if columns.is_empty() {
        return Ok(0);
    }
    let connection = connection(model)?;
    for (column, step) in &columns {
        validate_counter::<M>(column, step, step, &extra)?;
        extra.remove(column);
    }

    if !model.state().exists {
        add_counter_timestamp::<M>(&connection, &mut extra)?;
        let query = M::query_on(&connection).scoped()?.0;
        return write_counters(query, columns, extra, decrement).await;
    }

    let original = model.state().clone();
    let (next, affected) = connection
        .transaction_boxed(
            |transaction| {
                let model = M::from_state(original.clone());
                let connection = connection.clone();
                let columns = columns.clone();
                let extra = extra.clone();
                Box::pin(async move {
                    change_counters_in_transaction(
                        model,
                        &connection,
                        transaction,
                        columns,
                        extra,
                        decrement,
                    )
                    .await
                })
            },
            3,
        )
        .await?;
    *model.state_mut() = next;
    Ok(affected)
}

async fn write_counters(
    query: crate::database::query::Builder<'_>,
    columns: super::Attributes,
    extra: super::Attributes,
    decrement: bool,
) -> DatabaseResult<u64> {
    if decrement {
        query.decrement_each(columns, extra).await
    } else {
        query.increment_each(columns, extra).await
    }
}

pub(super) async fn increment_related_in_transaction<M: Model>(
    mut model: M,
    transaction: &mut Transaction,
    column: &str,
    step: Value,
    extra: super::Attributes,
) -> DatabaseResult<M> {
    let connection = connection(&model)?;
    let columns = super::Attributes::from([(column.into(), step)]);
    let original = M::from_state(model.state().clone());
    let (state, _) = transaction
        .transaction(move |transaction| {
            Box::pin(async move {
                change_counters_in_transaction(
                    original,
                    &connection,
                    transaction,
                    columns,
                    extra,
                    false,
                )
                .await
            })
        })
        .await?;
    *model.state_mut() = state;
    Ok(model)
}

fn add_counter_timestamp<M: Model>(
    connection: &Connection,
    assignments: &mut super::Attributes,
) -> DatabaseResult<()> {
    if let Some(column) = M::metadata().updated_at
        && !assignments.contains_key(column)
    {
        assignments.insert(
            column.into(),
            timestamp(connection, M::metadata().date_format)?,
        );
    }
    Ok(())
}

async fn change_counters_in_transaction<M: Model>(
    mut model: M,
    connection: &Connection,
    transaction: &mut Transaction,
    mut columns: super::Attributes,
    extra: super::Attributes,
    decrement: bool,
) -> DatabaseResult<(ModelState, u64)> {
    let table = persistence_table(&model);
    let operator = if decrement { "-" } else { "+" };
    let mut projection = scoped_model(&model, transaction.table(table))?.lock_for_update();
    let needs_cast = columns
        .keys()
        .any(|column| super::casts::has_increment_caster(&model, column));
    if needs_cast {
        projection = projection.select(["*"]);
    }
    for (index, (column, step)) in columns.iter().enumerate() {
        let quoted = connection.grammar.column(column)?;
        projection = projection.select_raw(
            &format!("{quoted} {operator} ? as orm_counter_{index}"),
            vec![step.clone()],
        );
    }
    let row = projection
        .first_row()
        .await?
        .ok_or(DatabaseError::ModelNotFound(table))?
        .into_columns()?;
    let (raw, computed) = row.split_at(row.len() - columns.len());
    let attributes = raw.iter().cloned().collect();
    let mut assignments = super::Attributes::new();
    for ((column, step), (_, next)) in columns.iter_mut().zip(computed) {
        let cast = super::casts::counter_cast(&model, column, step, &attributes, decrement)?;
        if let Some((write, encoded_step)) = cast {
            if !numeric_counter(&encoded_step) {
                return Err(DatabaseError::InvalidQuery("related model counter"));
            }
            let mut patch = super::Attributes::new();
            write.apply(&mut patch, column.clone());
            if !patch.contains_key(column) {
                return Err(DatabaseError::InvalidQuery(
                    "counter cast must store its column",
                ));
            }
            model.state_mut().apply_attributes(patch.clone());
            assignments.extend(patch);
            *step = encoded_step;
        } else {
            model.set_attribute(column, next.clone());
        }
    }

    let before_extra = model.state().attributes.clone();
    for (name, value) in extra {
        model.set_attribute_value_async(&name, value).await?;
    }
    assignments.extend(
        model
            .state()
            .attributes
            .iter()
            .filter(|(name, value)| before_extra.get(*name) != Some(*value))
            .map(|(name, value)| (name.clone(), value.clone())),
    );
    for column in columns.keys() {
        assignments.remove(column);
    }
    let identity_column = |name: &str| {
        name.eq_ignore_ascii_case(M::metadata().primary_key)
            || model.state().pivot_identity.is_some_and(|identity| {
                identity
                    .columns()
                    .any(|column| column.eq_ignore_ascii_case(name))
            })
    };
    if assignments
        .keys()
        .chain(columns.keys())
        .any(|name| identity_column(name))
    {
        return Err(DatabaseError::InvalidQuery(
            "counter cannot change model identity",
        ));
    }
    if !fire_with_transaction(&mut model, connection, Updating, true, Some(transaction)).await? {
        return Ok((model.state().clone(), 0));
    }

    add_counter_timestamp::<M>(connection, &mut assignments)?;
    let mut readback: Vec<_> = assignments
        .keys()
        .chain(columns.keys())
        .cloned()
        .chain(M::metadata().refreshes.iter().map(|name| (*name).into()))
        .collect();
    readback.sort_unstable();
    readback.dedup();
    let affected = write_counters(
        scoped_model(&model, transaction.table(table))?,
        columns,
        assignments,
        decrement,
    )
    .await?;
    let persisted: super::Attributes = scoped_model(&model, transaction.table(table))?
        .select(readback.iter().map(String::as_str))
        .first_row()
        .await?
        .ok_or(DatabaseError::ModelNotFound(table))?
        .into_columns()?
        .into_iter()
        .collect();
    let state = model.state_mut();
    state.apply_attributes(persisted.clone());
    state.changes = state.get_dirty();
    model.__refresh_declared_columns();
    let updated = update_snapshots(&model, None);
    fire_with_transaction(&mut model, connection, Updated, false, Some(transaction)).await?;
    if let Some((before, after)) = updated {
        fire_declared_updated(before, after, connection, Some(transaction)).await?;
    }
    model.state_mut().original.extend(persisted);
    Ok((model.state().clone(), affected))
}

// 普通 save 和计数器写入没有显式的更新前实例，按持久化原值还原快照。
fn update_snapshots<M: Model>(model: &M, before: Option<M>) -> Option<(M, M)> {
    let after = model.__update_snapshot()?;
    let before = before.or_else(|| {
        let mut original = model.__update_snapshot()?;
        original
            .state_mut()
            .apply_attributes(model.state().get_original().clone());
        original.__refresh_declared_columns();
        Some(original)
    })?;
    Some((before, after))
}

async fn refresh_saved_attributes<M: Model>(
    model: &M,
    connection: &Connection,
    transaction: Option<&mut Transaction>,
) -> DatabaseResult<super::Attributes> {
    let metadata = M::metadata();
    let query = table(connection, transaction, persistence_table(model))
        .use_write_pdo()
        .select(metadata.refreshes.iter().copied());
    let state = model.state();
    let query = if let Some(identity) = state.pivot_identity {
        let query = identity.constrain(query, &state.original)?;
        match model.get_key().filter(|key| **key != Value::Null) {
            Some(key)
                if !identity
                    .columns()
                    .any(|column| column == metadata.primary_key) =>
            {
                query.r#where(metadata.primary_key, "=", key.clone())
            }
            _ => query,
        }
    } else {
        let key = model
            .get_key()
            .filter(|key| !matches!(key, Value::Null))
            .ok_or(DatabaseError::InvalidQuery("model primary key"))?;
        query.r#where(metadata.primary_key, "=", key.clone())
    };
    query
        .first_row()
        .await?
        .ok_or(DatabaseError::ModelNotFound(persistence_table(model)))?
        .into_columns()
        .map(|columns| columns.into_iter().collect())
}

async fn finish_save<M: Model>(
    model: &mut M,
    connection: &Connection,
    transaction: Option<&mut Transaction>,
) -> DatabaseResult<bool> {
    fire_with_transaction(model, connection, Saved, false, transaction).await?;
    let state = model.state_mut();
    state.original.clone_from(&state.attributes);
    Ok(true)
}

pub(super) async fn update<M: Model>(
    model: &mut M,
    attributes: super::Attributes,
    transaction: Option<&mut Transaction>,
) -> DatabaseResult<bool> {
    if !model.state().exists {
        return Ok(false);
    }
    if let Some(transaction) = transaction.as_deref() {
        transaction_connection(model, transaction)?;
    }
    model.fill_async(attributes).await?;
    save(model, transaction).await
}

pub(super) async fn destroy<M: Model>(keys: Key, force: bool) -> DatabaseResult<u64> {
    let keys = match keys {
        Key::Scalar(key) => vec![key],
        Key::Many(keys) => keys,
    };
    if keys.is_empty() {
        return Ok(0);
    }
    let mut query = M::query()?;
    if force && M::metadata().deleted_at.is_some() {
        query = query.with_trashed();
    }
    query.where_in(M::metadata().primary_key, keys);
    destroy_models(query.get_collection().await?.into_iter(), force).await
}

#[doc(hidden)]
#[track_caller]
pub fn __destroy<M: Model>(
    models: impl Future<Output = DatabaseResult<Vec<M>>> + Send,
    key: fn(&M) -> DatabaseResult<Value>,
) -> impl Future<Output = DatabaseResult<u64>> + Send {
    with_query_caller(Location::caller(), async move {
        let mut deleted = 0;
        for model in models.await? {
            deleted += delete_declared(model, key).await?;
        }
        Ok(deleted)
    })
}

#[doc(hidden)]
#[track_caller]
pub fn __delete_declared<M: Model>(
    model: M,
    key: fn(&M) -> DatabaseResult<Value>,
) -> impl Future<Output = DatabaseResult<()>> + Send {
    with_query_caller(Location::caller(), async move {
        delete_declared(model, key).await?;
        Ok(())
    })
}

async fn delete_declared<M: Model>(
    mut model: M,
    key: fn(&M) -> DatabaseResult<Value>,
) -> DatabaseResult<u64> {
    if model.state().pivot_identity.is_some() || M::metadata().deleted_at.is_some() {
        return Ok(delete_model(&mut model, false, None).await?.unwrap_or(0));
    }
    model.__deleting().await?;
    let mut query = declared_key_query(&model, key(&model))?;
    let connection = query.bind_source_connection()?;
    if !fire_with_transaction(&mut model, &connection, Deleting, true, None).await? {
        return Ok(0);
    }
    let affected = query.delete().await?;
    model.state_mut().exists = false;
    fire_with_transaction(&mut model, &connection, Deleted, false, None).await?;
    Ok(affected)
}

async fn destroy_models<M: Model>(
    models: impl Iterator<Item = M> + Send,
    force: bool,
) -> DatabaseResult<u64> {
    let mut deleted = 0;
    for mut model in models {
        let success = if force {
            model.force_delete().await?
        } else {
            model.delete().await?
        };
        deleted += u64::from(success);
    }
    Ok(deleted)
}

pub(super) async fn delete<M: Model>(
    model: &mut M,
    force: bool,
    transaction: Option<&mut Transaction>,
) -> DatabaseResult<bool> {
    Ok(delete_model(model, force, transaction).await?.is_some())
}

async fn delete_model<M: Model>(
    model: &mut M,
    force: bool,
    mut transaction: Option<&mut Transaction>,
) -> DatabaseResult<Option<u64>> {
    if !model.state().exists {
        return Ok(None);
    }
    model.__deleting().await?;
    let metadata = M::metadata();
    let connection = operation_connection(model, transaction.as_deref())?;
    let force = force && metadata.deleted_at.is_some();
    if force
        && !fire_with_transaction(
            model,
            &connection,
            ForceDeleting,
            true,
            transaction.as_deref_mut(),
        )
        .await?
    {
        return Ok(None);
    }
    if !fire_with_transaction(
        model,
        &connection,
        Deleting,
        true,
        transaction.as_deref_mut(),
    )
    .await?
    {
        return Ok(None);
    }
    let query = scoped_model(
        model,
        table(
            &connection,
            transaction.as_deref_mut(),
            persistence_table(model),
        ),
    )?;
    let affected = if let Some(column) = metadata.deleted_at.filter(|_| !force) {
        let attributes = soft_deletes::deletion_attributes(metadata, column, &connection)?;
        let affected = query.update(attributes.clone()).await?;
        sync_columns(model.state_mut(), attributes);
        model.__refresh_declared_column(column);
        fire_with_transaction(
            model,
            &connection,
            Trashed,
            false,
            transaction.as_deref_mut(),
        )
        .await?;
        affected
    } else {
        let affected = query.delete().await?;
        model.state_mut().exists = false;
        affected
    };
    fire_with_transaction(
        model,
        &connection,
        Deleted,
        false,
        transaction.as_deref_mut(),
    )
    .await?;
    if force {
        fire_with_transaction(model, &connection, ForceDeleted, false, transaction).await?;
    }
    Ok(Some(affected))
}

pub(super) async fn restore<M: Model>(
    model: &mut M,
    mut transaction: Option<&mut Transaction>,
) -> DatabaseResult<bool> {
    let column = M::metadata()
        .deleted_at
        .ok_or_else(soft_deletes::unsupported)?;
    if !model.state().exists {
        return Ok(false);
    }
    let connection = operation_connection(model, transaction.as_deref())?;
    if !fire_with_transaction(
        model,
        &connection,
        Restoring,
        true,
        transaction.as_deref_mut(),
    )
    .await?
    {
        return Ok(false);
    }
    let previous = model.get_attribute(column).cloned();
    model.state_mut().set_attribute(column, Value::Null);
    model.__refresh_declared_column(column);
    let result = save(model, transaction.as_deref_mut()).await;
    if matches!(result, Ok(true)) {
        fire_with_transaction(model, &connection, Restored, false, transaction).await?;
    } else if model.state().original.get(column) != Some(&Value::Null) {
        model.state_mut().invalidate_value_objects();
        let attributes = &mut model.state_mut().attributes;
        match previous {
            Some(value) => {
                attributes.insert(column.into(), value);
            }
            None => {
                attributes.remove(column);
            }
        }
        model.__refresh_declared_column(column);
    }
    result
}

fn sync_columns(state: &mut ModelState, attributes: super::Attributes) {
    state.apply_attributes(attributes.clone());
    state.original.extend(attributes);
}
