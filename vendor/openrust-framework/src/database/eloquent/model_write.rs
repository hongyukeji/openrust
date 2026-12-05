use std::{
    future::IntoFuture,
    ops::{Add, Sub},
    panic::Location,
};

use crate::database::{
    DatabaseError, DatabaseFuture, DatabaseResult, QueryDecode, Value, Values,
    events::with_query_caller,
    query::{ArithmeticOperator, ColumnArithmetic},
};

use super::{
    Assignments, Attributes, Builder, Column, Columns, Fill, FillValue, Model, persistence,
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
    columns: &'static [&'static str],
    required: &'static [&'static str],
    quietly: bool,
}

impl<M: Model> CreateBuilder<M> {
    #[track_caller]
    pub fn __new(columns: &'static [&'static str], required: &'static [&'static str]) -> Self {
        Self {
            pending: Pending::new(Location::caller()),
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

    pub fn fill(mut self, input: impl Fill<M>) -> Self {
        self.pending.assign(|assignments| input.__fill(assignments));
        self
    }

    pub fn quietly(mut self) -> Self {
        self.quietly = true;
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
            persistence::create_declared(attributes, columns, required),
        ))
    }
}

impl<M: Model> IntoFuture for CreateBuilder<M> {
    type Output = DatabaseResult<M>;
    type IntoFuture = DatabaseFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let Self {
            pending,
            columns,
            required,
            quietly,
        } = self;
        let work = with_query_caller(pending.caller, async move {
            persistence::create_declared(pending.assignments?.__attributes(), columns, required)
                .await
        });
        if quietly {
            Box::pin(M::without_events(work))
        } else {
            Box::pin(work)
        }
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
