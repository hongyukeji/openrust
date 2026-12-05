use std::{
    fmt,
    future::IntoFuture,
    ops::{Add, Sub},
    panic::Location,
};

use crate::database::{
    DatabaseError, DatabaseFuture, DatabaseResult, QueryDecode, Transaction, Value, Values,
    events::with_query_caller,
    query::{ArithmeticOperator, ColumnArithmetic},
};

use super::{
    Assignments, Attributes, Builder, Column, Columns, Fill, FillValue, Model, ModelState,
    persistence,
};

struct Pending<M> {
    assignments: DatabaseResult<Assignments<M>>,
    caller: &'static Location<'static>,
}

impl<M: Model> Pending<M> {
    fn new(caller: &'static Location<'static>) -> Self {
        Self {
            assignments: Ok(Assignments::new()),
            caller,
        }
    }

    fn assign(&mut self, write: impl FnOnce(&mut Assignments<M>) -> DatabaseResult<()>) {
        if let Ok(assignments) = &mut self.assignments
            && let Err(error) = write(assignments)
        {
            self.assignments = Err(error);
        }
    }
}

/// 一个写入字段的值。更新还接受类型化的增减操作。
#[diagnostic::on_unimplemented(message = "输入类型 `{Self}` 无法更新 `{T}` 列")]
pub trait UpdateValue<T>: Send {
    #[doc(hidden)]
    fn __update<M: Model, U: Updates<M>>(self, column: Column<M, T>, update: U) -> U;
}

#[doc(hidden)]
pub trait Updates<M: Model>: Sized {
    fn __set<T>(self, column: Column<M, T>, value: impl FillValue<T>) -> Self;
    fn __increment<T: Add<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self;
    fn __decrement<T: Sub<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self;
}

impl<T, V: FillValue<T>> UpdateValue<T> for V {
    fn __update<M: Model, U: Updates<M>>(self, column: Column<M, T>, update: U) -> U {
        update.__set(column, self)
    }
}

#[doc(hidden)]
pub struct Null;

impl<T> FillValue<Option<T>> for Null {
    fn fill_value(self) -> DatabaseResult<crate::database::Value> {
        Ok(crate::database::Value::Null)
    }
}

#[doc(hidden)]
pub struct Increment<T>(pub T);

#[doc(hidden)]
pub struct Decrement<T>(pub T);

macro_rules! arithmetic_values {
    ($($number:ty),+ $(,)?) => {$(
        impl UpdateValue<$number> for Increment<$number> {
            fn __update<M: Model, U: Updates<M>>(self, column: Column<M, $number>, update: U) -> U {
                update.__increment(column, self.0)
            }
        }

        impl UpdateValue<$number> for Decrement<$number> {
            fn __update<M: Model, U: Updates<M>>(self, column: Column<M, $number>, update: U) -> U {
                update.__decrement(column, self.0)
            }
        }
    )+};
}

arithmetic_values!(
    i8,
    i16,
    i32,
    i64,
    u8,
    u16,
    u32,
    u64,
    f32,
    f64,
    crate::numeric::Decimal
);

struct Changes<M> {
    pending: Pending<M>,
    arithmetic: Vec<ColumnArithmetic>,
}

impl<M: Model> Changes<M> {
    fn new(caller: &'static Location<'static>) -> Self {
        Self {
            pending: Pending::new(caller),
            arithmetic: Vec::new(),
        }
    }

    fn arithmetic<T: FillValue<T>>(
        &mut self,
        column: Column<M, T>,
        operator: ArithmeticOperator,
        amount: T,
    ) {
        self.pending.assign(|_| {
            let column = column.name();
            T::__validate_column::<M>(column)?;
            self.arithmetic.push(ColumnArithmetic {
                column,
                operator,
                amount: amount.fill_value()?,
            });
            Ok(())
        });
    }
}

/// 声明式模型的创建操作，在等待时解析当前连接并写入。
#[doc(hidden)]
pub struct CreateBuilder<M: Model> {
    pending: Pending<M>,
    context: Option<CreateContext<M>>,
    attachments: Vec<CreateAttachment<M>>,
    columns: &'static [&'static str],
    required: &'static [&'static str],
    quietly: bool,
}

#[doc(hidden)]
pub trait CreateModel: Model {
    type Builder: From<CreateBuilder<Self>> + IntoFuture<Output = DatabaseResult<Self>>;

    #[track_caller]
    fn __create_builder() -> CreateBuilder<Self>;
}

type CreateContext<M> = Box<dyn FnOnce(Attributes) -> DatabaseResult<(M, Attributes)> + Send>;

type CreateAttachment<M> = Box<
    dyn for<'a> FnOnce(&'a M, &'a mut Transaction) -> DatabaseFuture<'a, DatabaseResult<()>> + Send,
>;

/// 将查询或关系的写入上下文传给 `create!`。
#[doc(hidden)]
pub trait CreateTarget: Sized {
    type Related: CreateModel;

    #[track_caller]
    fn __create_target(self) -> <Self::Related as CreateModel>::Builder;
}

impl<M: Model> CreateBuilder<M> {
    #[track_caller]
    pub fn __new(columns: &'static [&'static str], required: &'static [&'static str]) -> Self {
        Self {
            pending: Pending::new(Location::caller()),
            context: None,
            attachments: Vec::new(),
            columns,
            required,
            quietly: false,
        }
    }

    pub fn __set<T>(mut self, column: Column<M, T>, value: impl FillValue<T>) -> Self {
        self.pending
            .assign(|assignments| assignments.__set(column, value));
        self
    }

    pub fn __with_assignments(mut self, assignments: DatabaseResult<Assignments<M>>) -> Self {
        self.pending.assignments = assignments;
        self
    }

    pub fn fill(mut self, input: impl Fill<M>) -> Self {
        self.pending.assign(|assignments| input.__fill(assignments));
        self
    }

    pub fn quietly(mut self) -> Self {
        self.quietly = true;
        self
    }

    pub(super) fn in_context(
        mut self,
        context: impl FnOnce(Attributes) -> DatabaseResult<(M, Attributes)> + Send + 'static,
    ) -> Self {
        self.context = Some(Box::new(context));
        self
    }

    pub(super) fn attaching(
        mut self,
        attach: impl for<'a> FnOnce(
            &'a M,
            &'a mut Transaction,
        ) -> DatabaseFuture<'a, DatabaseResult<()>>
        + Send
        + 'static,
    ) -> Self {
        self.attachments.push(Box::new(attach));
        self
    }

    #[track_caller]
    pub fn __save_attributes(
        attributes: Attributes,
        columns: &'static [&'static str],
        required: &'static [&'static str],
    ) -> DatabaseFuture<'static, DatabaseResult<M>> {
        Box::pin(with_query_caller(
            Location::caller(),
            persistence::create_declared(
                M::from_state(ModelState::default()),
                attributes,
                columns,
                required,
                None,
                true,
            ),
        ))
    }

    fn prepare(self) -> DatabaseResult<PreparedCreate<M>> {
        let attributes = self.pending.assignments?.__attributes();
        let (mut model, attributes) = match self.context {
            Some(context) => context(attributes)?,
            None => (M::from_state(ModelState::default()), attributes),
        };
        model.state_mut().connection = Some(model.get_connection()?);
        Ok(PreparedCreate {
            model,
            attributes,
            attachments: self.attachments,
            columns: self.columns,
            required: self.required,
            quietly: self.quietly,
            caller: self.pending.caller,
        })
    }
}

struct PreparedCreate<M> {
    model: M,
    attributes: Attributes,
    attachments: Vec<CreateAttachment<M>>,
    columns: &'static [&'static str],
    required: &'static [&'static str],
    quietly: bool,
    caller: &'static Location<'static>,
}

impl<M: Model> PreparedCreate<M> {
    fn run(self, transaction: Option<&mut Transaction>) -> DatabaseFuture<'_, DatabaseResult<M>> {
        let quietly = self.quietly;
        let work = with_query_caller(self.caller, async move {
            if self.attachments.is_empty() || transaction.is_some() {
                return self.persist(transaction).await;
            }
            let mut transaction = self.model.get_connection()?.begin_transaction().await?;
            let result = self.persist(Some(&mut transaction)).await;
            persistence::finish_transaction(&mut transaction, result).await
        });
        if quietly {
            Box::pin(M::without_events(work))
        } else {
            Box::pin(work)
        }
    }

    async fn persist(self, mut transaction: Option<&mut Transaction>) -> DatabaseResult<M> {
        let model = persistence::create_declared(
            self.model,
            self.attributes,
            self.columns,
            self.required,
            transaction.as_deref_mut(),
            self.attachments.is_empty(),
        )
        .await?;
        for attach in self.attachments {
            let transaction = transaction
                .as_deref_mut()
                .ok_or(DatabaseError::TransactionClosed)?;
            attach(&model, transaction).await?;
        }
        Ok(model)
    }
}

impl<M: Model> IntoFuture for CreateBuilder<M> {
    type Output = DatabaseResult<M>;
    type IntoFuture = DatabaseFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move { self.prepare()?.run(None).await })
    }
}

/// 可以创建某个声明式模型的输入或构建器。
#[diagnostic::on_unimplemented(message = "`{Self}` 不能创建 `{M}` 模型")]
pub trait IntoCreate<M: Model>: Send {
    #[doc(hidden)]
    fn __into_create(self, location: &'static Location<'static>) -> CreateBuilder<M>;
}

impl<M: CreateModel, F: Fill<M>> IntoCreate<M> for F {
    fn __into_create(self, location: &'static Location<'static>) -> CreateBuilder<M> {
        let mut create = M::__create_builder().fill(self);
        create.pending.caller = location;
        create
    }
}

/// 在一个事务中按输入顺序创建并回读多个模型。
#[must_use = "批量创建在等待构建器时执行"]
pub struct CreateMany<M: Model> {
    creates: Vec<CreateBuilder<M>>,
    quietly: bool,
}

impl<M: Model> CreateMany<M> {
    /// 沿用模型的静默保存规则。
    pub fn quietly(mut self) -> Self {
        self.quietly = true;
        self
    }
}

impl<M: Model> fmt::Debug for CreateMany<M> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CreateMany")
            .field("model", &std::any::type_name::<M>())
            .field("count", &self.creates.len())
            .field("quietly", &self.quietly)
            .finish()
    }
}

impl<M: Model> IntoFuture for CreateMany<M> {
    type Output = DatabaseResult<Vec<M>>;
    type IntoFuture = DatabaseFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let Self { creates, quietly } = self;
        let work = async move {
            let mut pending = creates.into_iter();
            let Some(first) = pending.next() else {
                return Ok(Vec::new());
            };
            let first = first.prepare()?;
            let connection = first.model.get_connection()?;
            let mut pending = Some((first, pending));
            connection
                .transaction(
                    move |transaction| {
                        let (first, creates) = pending.take().expect("创建事务只尝试一次");
                        Box::pin(async move {
                            let mut models = Vec::with_capacity(creates.len() + 1);
                            models.push(first.run(Some(transaction)).await?);
                            for create in creates {
                                models.push(create.prepare()?.run(Some(transaction)).await?);
                            }
                            Ok(models)
                        })
                    },
                    1,
                )
                .await
        };
        if quietly {
            Box::pin(M::without_events(work))
        } else {
            Box::pin(work)
        }
    }
}

#[track_caller]
pub fn __create_many<M: Model, V: IntoCreate<M>>(
    creates: impl IntoIterator<Item = V>,
) -> CreateMany<M> {
    let location = Location::caller();
    CreateMany {
        creates: creates
            .into_iter()
            .map(|input| input.__into_create(location))
            .collect(),
        quietly: false,
    }
}

impl<M: CreateModel> CreateMany<M> {
    pub(super) fn through(
        mut self,
        configure: impl FnMut(CreateBuilder<M>) -> CreateBuilder<M>,
    ) -> Self {
        self.creates = self.creates.into_iter().map(configure).collect();
        self
    }

    pub(super) fn through_query(mut self, query: DatabaseResult<Builder<'static, M>>) -> Self {
        let query = match query {
            Ok(query) => std::sync::Arc::new(query),
            Err(error) => {
                if let Some(create) = self.creates.first_mut() {
                    create.pending.assignments = Err(error);
                }
                return self;
            }
        };
        for create in &mut self.creates {
            let query = query.clone();
            let previous = create.context.take();
            create.context = Some(Box::new(move |attributes| {
                let (draft, attributes) = query.prepare_declared_create(attributes)?;
                let Some(previous) = previous else {
                    return Ok((draft, attributes));
                };
                let (mut model, attributes) = previous(attributes)?;
                if !draft
                    .get_connection()?
                    .same_query_source(&model.get_connection()?)
                {
                    return Err(DatabaseError::InvalidQuery(
                        "批量创建的连接与关系连接不一致",
                    ));
                }
                model.state_mut().casts.merge_from(&draft.state().casts);
                Ok((model, attributes))
            }));
        }
        self
    }
}

/// 声明式模型的批量记录。可使用 `row!` 或为该模型派生 `Fill` 的输入。
#[diagnostic::on_unimplemented(message = "`{Self}` 不是 `{M}` 的批量写入记录")]
pub trait IntoRow<M: Model>: Send {
    #[doc(hidden)]
    fn __into_row(self) -> DatabaseResult<Attributes>;
}

impl<M: Model, F: Fill<M>> IntoRow<M> for F {
    fn __into_row(self) -> DatabaseResult<Attributes> {
        let mut assignments = Assignments::new();
        self.__fill(&mut assignments)?;
        Ok(assignments.__attributes())
    }
}

#[track_caller]
pub fn __insert_rows<M: Model, V: IntoRow<M>>(
    rows: impl IntoIterator<Item = V>,
    required: &'static [&'static str],
) -> DatabaseFuture<'static, DatabaseResult<u64>> {
    write_rows::<M, V>(rows, required, persistence::BatchWrite::Insert)
}

#[track_caller]
pub fn __upsert_rows<M: Model, V: IntoRow<M>>(
    rows: impl IntoIterator<Item = V>,
    unique_by: impl Columns<M>,
    updates: impl Columns<M>,
    required: &'static [&'static str],
) -> DatabaseFuture<'static, DatabaseResult<u64>> {
    write_rows::<M, V>(
        rows,
        required,
        persistence::BatchWrite::Upsert {
            unique_by: unique_by.names(),
            updates: updates.names(),
        },
    )
}

#[track_caller]
fn write_rows<M: Model, V: IntoRow<M>>(
    rows: impl IntoIterator<Item = V>,
    required: &'static [&'static str],
    write: persistence::BatchWrite,
) -> DatabaseFuture<'static, DatabaseResult<u64>> {
    let rows = rows
        .into_iter()
        .map(IntoRow::__into_row)
        .collect::<DatabaseResult<Vec<_>>>();
    Box::pin(with_query_caller(Location::caller(), async move {
        persistence::write_declared_rows::<M>(rows?, required, write).await
    }))
}

/// 声明式模型的实例更新，等待时将字段写入模型及其连接。
#[doc(hidden)]
pub struct UpdateBuilder<'a, M: Model> {
    model: &'a mut M,
    pending: Pending<M>,
    arithmetic: Vec<InstanceArithmetic>,
    quietly: bool,
}

pub(super) struct InstanceArithmetic {
    pub(super) sql: ColumnArithmetic,
    pub(super) apply: Box<dyn FnOnce(Value) -> DatabaseResult<Value> + Send>,
}

impl<'a, M: Model> UpdateBuilder<'a, M> {
    #[track_caller]
    pub fn __new(model: &'a mut M) -> Self {
        Self {
            model,
            pending: Pending::new(Location::caller()),
            arithmetic: Vec::new(),
            quietly: false,
        }
    }

    pub fn fill(mut self, input: impl Fill<M>) -> Self {
        self.pending.assign(|assignments| input.__fill(assignments));
        self
    }

    pub fn increment<T: Add<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.arithmetic(column, ArithmeticOperator::Add, amount, T::add)
    }

    pub fn decrement<T: Sub<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.arithmetic(column, ArithmeticOperator::Subtract, amount, T::sub)
    }

    fn arithmetic<T: FillValue<T> + QueryDecode + Clone + 'static>(
        mut self,
        column: Column<M, T>,
        operator: ArithmeticOperator,
        amount: T,
        apply: fn(T, T) -> T,
    ) -> Self {
        self.pending.assign(|_| {
            let column = column.name();
            T::__validate_column::<M>(column)?;
            let sql = ColumnArithmetic {
                column,
                operator,
                amount: amount.clone().fill_value()?,
            };
            let apply =
                Box::new(move |value| apply(T::decode_query_value(value)?, amount).fill_value());
            self.arithmetic.push(InstanceArithmetic { sql, apply });
            Ok(())
        });
        self
    }

    pub fn quietly(mut self) -> Self {
        self.quietly = true;
        self
    }
}

impl<M: Model> Updates<M> for UpdateBuilder<'_, M> {
    fn __set<T>(mut self, column: Column<M, T>, value: impl FillValue<T>) -> Self {
        self.pending
            .assign(|assignments| assignments.__set(column, value));
        self
    }

    fn __increment<T: Add<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.increment(column, amount)
    }

    fn __decrement<T: Sub<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.decrement(column, amount)
    }
}

impl<'a, M: Model> IntoFuture for UpdateBuilder<'a, M> {
    type Output = DatabaseResult<()>;
    type IntoFuture = DatabaseFuture<'a, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let Self {
            model,
            pending,
            arithmetic,
            quietly,
        } = self;
        let work = with_query_caller(pending.caller, async move {
            let attributes = pending.assignments?.__attributes();
            if !model.state().exists() {
                return Err(DatabaseError::ModelNotFound(model.get_table()));
            }
            if attributes.is_empty() && arithmetic.is_empty() {
                return Ok(());
            }
            let saved = if arithmetic.is_empty() {
                model.force_fill_async(attributes).await?;
                model.save().await?
            } else {
                Box::pin(persistence::update_declared_arithmetic(
                    model, attributes, arithmetic,
                ))
                .await?
            };
            if !saved {
                return Err(DatabaseError::InvalidQuery("模型更新已被取消"));
            }
            Ok(())
        });
        if quietly {
            Box::pin(M::without_events(work))
        } else {
            Box::pin(work)
        }
    }
}

/// 将通用批量执行器连接到宏生成的字段方法。
#[doc(hidden)]
pub trait MassUpdateModel: Model {
    type MassUpdate: From<MassUpdateBuilder<Self>> + IntoFuture<Output = DatabaseResult<u64>>;
}

#[doc(hidden)]
pub struct MassUpdateBuilder<M: Model> {
    query: DatabaseResult<Option<Builder<'static, M>>>,
    changes: Changes<M>,
}

impl<M: Model> MassUpdateBuilder<M> {
    #[track_caller]
    pub(super) fn new(query: DatabaseResult<Builder<'static, M>>) -> Self {
        Self::for_relation(query.map(Some))
    }

    #[track_caller]
    pub(super) fn for_relation(query: DatabaseResult<Option<Builder<'static, M>>>) -> Self {
        Self {
            query,
            changes: Changes::new(Location::caller()),
        }
    }

    pub fn fill(mut self, input: impl Fill<M>) -> Self {
        self.changes
            .pending
            .assign(|assignments| input.__fill(assignments));
        self
    }

    pub fn increment<T: Add<Output = T> + FillValue<T>>(
        mut self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.changes
            .arithmetic(column, ArithmeticOperator::Add, amount);
        self
    }

    pub fn decrement<T: Sub<Output = T> + FillValue<T>>(
        mut self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.changes
            .arithmetic(column, ArithmeticOperator::Subtract, amount);
        self
    }
}

impl<M: Model> Updates<M> for MassUpdateBuilder<M> {
    fn __set<T>(mut self, column: Column<M, T>, value: impl FillValue<T>) -> Self {
        self.changes
            .pending
            .assign(|assignments| assignments.__set(column, value));
        self
    }

    fn __increment<T: Add<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.increment(column, amount)
    }

    fn __decrement<T: Sub<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.decrement(column, amount)
    }
}

impl<M: Model> IntoFuture for MassUpdateBuilder<M> {
    type Output = DatabaseResult<u64>;
    type IntoFuture = DatabaseFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let Self {
            query,
            changes: Changes {
                pending,
                arithmetic,
            },
        } = self;
        Box::pin(with_query_caller(pending.caller, async move {
            let values = Values::from(pending.assignments?.__attributes());
            if values.is_empty() && arithmetic.is_empty() {
                return Ok(0);
            }
            match query? {
                Some(query) => query.update_value_assignments(values, arithmetic).await,
                None => Ok(0),
            }
        }))
    }
}
