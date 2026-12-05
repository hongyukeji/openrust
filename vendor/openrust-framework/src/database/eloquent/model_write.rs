use std::{
    future::IntoFuture,
    ops::{Add, Sub},
    panic::Location,
};

use crate::database::{
    DatabaseError, DatabaseFuture, DatabaseResult, Values,
    events::with_query_caller,
    query::{ArithmeticOperator, ColumnArithmetic},
};

use super::{Assignments, Attributes, Builder, Column, Fill, FillValue, Model, persistence};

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

/// 声明式模型的实例更新，等待时将字段写入模型及其连接。
#[doc(hidden)]
pub struct UpdateBuilder<'a, M: Model> {
    model: &'a mut M,
    pending: Pending<M>,
    quietly: bool,
}

impl<'a, M: Model> UpdateBuilder<'a, M> {
    #[track_caller]
    pub fn __new(model: &'a mut M) -> Self {
        Self {
            model,
            pending: Pending::new(Location::caller()),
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
}

impl<'a, M: Model> IntoFuture for UpdateBuilder<'a, M> {
    type Output = DatabaseResult<()>;
    type IntoFuture = DatabaseFuture<'a, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let Self {
            model,
            pending,
            quietly,
        } = self;
        let work = with_query_caller(pending.caller, async move {
            let attributes = pending.assignments?.__attributes();
            if !model.state().exists() {
                return Err(DatabaseError::ModelNotFound(model.get_table()));
            }
            model.force_fill_async(attributes).await?;
            if !model.save().await? {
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
    query: DatabaseResult<Builder<'static, M>>,
    pending: Pending<M>,
    arithmetic: Vec<ColumnArithmetic>,
}

impl<M: Model> MassUpdateBuilder<M> {
    #[track_caller]
    pub(super) fn new(query: DatabaseResult<Builder<'static, M>>) -> Self {
        Self {
            query,
            pending: Pending::new(Location::caller()),
            arithmetic: Vec::new(),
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

    pub fn increment<T: Add<Output = T> + FillValue<T>>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.apply_arithmetic(column, ArithmeticOperator::Add, amount)
    }

    pub fn decrement<T: Sub<Output = T> + FillValue<T>>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.apply_arithmetic(column, ArithmeticOperator::Subtract, amount)
    }

    fn apply_arithmetic<T: FillValue<T>>(
        mut self,
        column: Column<M, T>,
        operator: ArithmeticOperator,
        amount: T,
    ) -> Self {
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
        self
    }
}

impl<M: Model> IntoFuture for MassUpdateBuilder<M> {
    type Output = DatabaseResult<u64>;
    type IntoFuture = DatabaseFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let Self {
            query,
            pending,
            arithmetic,
        } = self;
        Box::pin(with_query_caller(pending.caller, async move {
            let values = Values::from(pending.assignments?.__attributes());
            if values.is_empty() && arithmetic.is_empty() {
                return Ok(0);
            }
            query?.update_value_assignments(values, arithmetic).await
        }))
    }
}
