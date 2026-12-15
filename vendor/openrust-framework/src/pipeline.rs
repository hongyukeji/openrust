//! Typed asynchronous pipelines shared by HTTP handlers and Artisan commands.

use std::{future::Future, pin::Pin, sync::Arc};

use crate::{
    container::Container,
    database::{DatabaseError, DatabaseResult, Db, Transaction},
    support::facades::scope,
};

pub type PipelineFuture<'a, R, E> = Pin<Box<dyn Future<Output = Result<R, E>> + Send + 'a>>;
pub type PipelinePipe<T, R, E, C = ()> =
    Box<dyn for<'a> FnOnce(T, Next<'a, T, R, E, C>) -> PipelineFuture<'a, R, E> + Send>;
type Destination<T, R, E, C> =
    Box<dyn for<'a> FnOnce(T, &'a mut C) -> PipelineFuture<'a, R, E> + Send>;

struct Finalizer(Option<Box<dyn FnOnce() + Send>>);

impl Drop for Finalizer {
    fn drop(&mut self) {
        if let Some(callback) = self.0.take() {
            callback();
        }
    }
}

/// A single-use continuation. Returning without calling it short-circuits the remaining stages.
pub struct Next<'a, T, R, E, C = ()> {
    remaining: std::vec::IntoIter<PipelinePipe<T, R, E, C>>,
    destination: Destination<T, R, E, C>,
    context: &'a mut C,
    method: &'a str,
}

impl<'a, T, R, E, C> Next<'a, T, R, E, C> {
    pub fn context(&mut self) -> &mut C {
        self.context
    }

    /// 返回管道为支持方法选择的阶段指定的方法名。
    pub fn method(&self) -> &str {
        self.method
    }

    pub fn run(mut self, value: T) -> PipelineFuture<'a, R, E> {
        match self.remaining.next() {
            Some(pipe) => pipe(value, self),
            None => (self.destination)(value, self.context),
        }
    }
}

pub struct Pipeline<T, E, R = T, C = ()> {
    value: T,
    pipes: Vec<PipelinePipe<T, R, E, C>>,
    finalizer: Option<Box<dyn FnOnce() + Send>>,
    container: Option<Arc<Container>>,
    method: Box<str>,
}

impl<T, E, R, C> Pipeline<T, E, R, C> {
    pub fn send(value: T) -> Self {
        Self {
            value,
            pipes: Vec::new(),
            finalizer: None,
            container: None,
            method: "handle".into(),
        }
    }

    /// 指定执行阶段、终点和回调所用的应用容器。
    pub fn set_container(mut self, container: Arc<Container>) -> Self {
        self.container = Some(container);
        self
    }

    /// 指定阶段通过 `Next::method` 读取的方法名。
    pub fn via(mut self, method: impl Into<Box<str>>) -> Self {
        self.method = method.into();
        self
    }

    /// Replaces the configured stages.
    pub fn through(mut self, pipes: impl IntoIterator<Item = PipelinePipe<T, R, E, C>>) -> Self {
        self.pipes = pipes.into_iter().collect();
        self
    }

    /// Appends a stage to the pipeline.
    pub fn pipe(
        mut self,
        pipe: impl for<'a> FnOnce(T, Next<'a, T, R, E, C>) -> PipelineFuture<'a, R, E> + Send + 'static,
    ) -> Self {
        self.pipes.push(Box::new(pipe));
        self
    }

    /// Runs after the pipeline completes, with a snapshot of the original input.
    pub fn finally(mut self, callback: impl FnOnce(T) + Send + 'static) -> Self
    where
        T: Clone + Send + 'static,
    {
        let original = self.value.clone();
        self.finalizer = Some(Box::new(move || callback(original)));
        self
    }

    pub async fn then_with(
        self,
        context: &mut C,
        destination: impl for<'a> FnOnce(T, &'a mut C) -> PipelineFuture<'a, R, E> + Send + 'static,
    ) -> Result<R, E> {
        let Self {
            value,
            pipes,
            finalizer,
            container,
            method,
        } = self;
        let run = async {
            let _finalizer = Finalizer(finalizer);
            Next {
                remaining: pipes.into_iter(),
                destination: Box::new(destination),
                context,
                method: &method,
            }
            .run(value)
            .await
        };
        match container {
            Some(container) => scope(container, run).await,
            None => run.await,
        }
    }
}

impl<T, R: Send + 'static, E: Send + 'static> Pipeline<T, E, R> {
    pub async fn then(
        self,
        destination: impl FnOnce(T) -> Result<R, E> + Send + 'static,
    ) -> Result<R, E> {
        self.then_with(&mut (), |value, _| {
            Box::pin(std::future::ready(destination(value)))
        })
        .await
    }
}

impl<T: Send + 'static, E: Send + 'static> Pipeline<T, E> {
    pub async fn then_return(self) -> Result<T, E> {
        self.then(Ok).await
    }
}

impl<T: Send + 'static, R: Send + 'static> Pipeline<T, DatabaseError, R, Transaction> {
    /// 仅配置事务；直到 then/thenReturn 才解析连接、开启事务并执行管道。
    pub fn within_transaction(self, connection: Option<&str>) -> TransactionalPipeline<T, R> {
        TransactionalPipeline {
            pipeline: self,
            connection: connection.map(str::to_owned),
        }
    }
}

/// 事务管道保留 Transaction 上下文，阶段和终点使用同一个事务。
pub struct TransactionalPipeline<T, R = T> {
    pipeline: Pipeline<T, DatabaseError, R, Transaction>,
    connection: Option<String>,
}

impl<T: Send + 'static, R: Send + 'static> TransactionalPipeline<T, R> {
    pub fn via(mut self, method: impl Into<Box<str>>) -> Self {
        self.pipeline = self.pipeline.via(method);
        self
    }

    pub fn set_container(mut self, container: Arc<Container>) -> Self {
        self.pipeline = self.pipeline.set_container(container);
        self
    }

    pub fn through(
        mut self,
        pipes: impl IntoIterator<Item = PipelinePipe<T, R, DatabaseError, Transaction>>,
    ) -> Self {
        self.pipeline = self.pipeline.through(pipes);
        self
    }

    pub fn pipe(
        mut self,
        pipe: impl for<'a> FnOnce(
            T,
            Next<'a, T, R, DatabaseError, Transaction>,
        ) -> PipelineFuture<'a, R, DatabaseError>
        + Send
        + 'static,
    ) -> Self {
        self.pipeline = self.pipeline.pipe(pipe);
        self
    }

    pub fn finally(mut self, callback: impl FnOnce(T) + Send + 'static) -> Self
    where
        T: Clone,
    {
        self.pipeline = self.pipeline.finally(callback);
        self
    }

    pub async fn then(
        mut self,
        destination: impl for<'a> FnOnce(T, &'a mut Transaction) -> PipelineFuture<'a, R, DatabaseError>
        + Send
        + 'static,
    ) -> DatabaseResult<R> {
        match self.pipeline.container.take() {
            Some(container) => scope(container, self.run_transaction(destination)).await,
            None => self.run_transaction(destination).await,
        }
    }

    async fn run_transaction(
        mut self,
        destination: impl for<'a> FnOnce(T, &'a mut Transaction) -> PipelineFuture<'a, R, DatabaseError>
        + Send
        + 'static,
    ) -> DatabaseResult<R> {
        let _finalizer = Finalizer(self.pipeline.finalizer.take());
        match Db::connection(self.connection.as_deref()) {
            Ok(connection) => {
                let mut run = Some((self.pipeline, destination));
                connection
                    .transaction_boxed(
                        move |transaction| {
                            let (pipeline, destination) = run.take().expect("事务管道仅执行一次");
                            Box::pin(pipeline.then_with(transaction, destination))
                        },
                        1,
                    )
                    .await
            }
            Err(error) => Err(error),
        }
    }
}

impl<T: Send + 'static> TransactionalPipeline<T> {
    pub async fn then_return(self) -> DatabaseResult<T> {
        self.then(|value, _| Box::pin(async move { Ok(value) }))
            .await
    }
}

impl<T: Send + 'static> Pipeline<T, DatabaseError, T, Transaction> {
    pub async fn then_return_within_transaction(
        self,
        connection: Option<&str>,
    ) -> DatabaseResult<T> {
        self.within_transaction(connection).then_return().await
    }
}
