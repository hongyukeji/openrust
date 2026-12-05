use std::{future::IntoFuture, panic::Location};

use crate::database::{DatabaseError, DatabaseFuture, DatabaseResult, events::with_query_caller};

use super::{Assignments, Attributes, Column, Fill, FillValue, Model, persistence};

struct Pending<M> {
    assignments: DatabaseResult<Assignments<M>>,
    quietly: bool,
    caller: &'static Location<'static>,
}

impl<M: Model> Pending<M> {
    fn new(caller: &'static Location<'static>) -> Self {
        Self {
            assignments: Ok(Assignments::new()),
            quietly: false,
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
}

impl<M: Model> CreateBuilder<M> {
    #[track_caller]
    pub fn __new(columns: &'static [&'static str], required: &'static [&'static str]) -> Self {
        Self {
            pending: Pending::new(Location::caller()),
            columns,
            required,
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
        self.pending.quietly = true;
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
        } = self;
        let work = with_query_caller(pending.caller, async move {
            persistence::create_declared(pending.assignments?.__attributes(), columns, required)
                .await
        });
        if pending.quietly {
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
}

impl<'a, M: Model> UpdateBuilder<'a, M> {
    #[track_caller]
    pub fn __new(model: &'a mut M) -> Self {
        Self {
            model,
            pending: Pending::new(Location::caller()),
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
        self.pending.quietly = true;
        self
    }
}

impl<'a, M: Model> IntoFuture for UpdateBuilder<'a, M> {
    type Output = DatabaseResult<()>;
    type IntoFuture = DatabaseFuture<'a, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let Self { model, pending } = self;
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
        if pending.quietly {
            Box::pin(M::without_events(work))
        } else {
            Box::pin(work)
        }
    }
}
