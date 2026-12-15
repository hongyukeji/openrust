//! 可选扩展观测执行作用域的接缝。

#[cfg(feature = "opentelemetry")]
pub(crate) mod failure;
#[cfg(feature = "opentelemetry")]
mod sql_sanitize;
mod sql_target;

use std::{
    error::Error,
    future::Future,
    sync::{Arc, Weak},
    task::Poll,
};

use futures_util::Stream;

use crate::{
    container::Container,
    contracts::container::{BindingResolutionError, Container as _},
};

#[cfg(feature = "opentelemetry")]
tokio::task_local! {
    static REJECTION: std::cell::Cell<Option<(&'static str, u16)>>;
}

#[cfg(feature = "opentelemetry")]
pub(crate) fn notification_rejected(provider: &'static str, status: u16) {
    let _ = REJECTION.try_with(|slot| slot.set(Some((provider, status))));
}

pub(crate) async fn trace_notification<T, E: Error + 'static>(
    span: tracing::Span,
    operation: impl Future<Output = Result<T, E>>,
) -> Result<T, E> {
    use tracing::Instrument as _;
    #[cfg(feature = "opentelemetry")]
    let operation = REJECTION.scope(std::cell::Cell::new(None), async {
        let result = operation.await;
        if let Err(error) = &result {
            if let Some((provider, status)) = REJECTION.with(std::cell::Cell::get) {
                let kind = if provider == "Resend" { "email" } else { "SMS" };
                failure::record(
                    &span,
                    &status.to_string(),
                    format!("{provider} rejected the {kind} with HTTP {status}"),
                );
            } else {
                failure::error(&span, error, "notification failed");
            }
        }
        result
    });
    let result = operation.instrument(span.clone()).await;
    if result.is_err() {
        span.record("otel.status_code", "ERROR");
    }
    result
}

#[cfg(feature = "opentelemetry")]
pub(crate) fn continue_http_trace(span: &tracing::Span, headers: &http::HeaderMap, health: bool) {
    use opentelemetry::{
        propagation::{Extractor, TextMapPropagator},
        trace::TraceContextExt,
    };
    use opentelemetry_sdk::propagation::TraceContextPropagator;
    use tracing_opentelemetry::OpenTelemetrySpanExt;

    struct Headers<'a>(&'a http::HeaderMap);
    impl Extractor for Headers<'_> {
        fn get(&self, key: &str) -> Option<&str> {
            self.0.get(key)?.to_str().ok()
        }

        fn keys(&self) -> Vec<&str> {
            self.0.keys().map(|name| name.as_str()).collect()
        }
    }

    if health {
        let _ = span.set_parent(opentelemetry::Context::new().with_telemetry_suppressed());
        return;
    }
    let parent = TraceContextPropagator::new()
        .extract_with_context(&opentelemetry::Context::new(), &Headers(headers));
    if parent.span().span_context().is_valid() {
        let _ = span.set_parent(parent);
    }
}

pub(crate) fn http_span_method(method: &http::Method) -> &str {
    use http::Method;
    match *method {
        Method::GET
        | Method::HEAD
        | Method::POST
        | Method::PUT
        | Method::PATCH
        | Method::DELETE
        | Method::OPTIONS
        | Method::CONNECT
        | Method::TRACE => method.as_str(),
        _ => "HTTP",
    }
}

/// 框架开始执行的操作。只传递埋点所需的元数据。
#[non_exhaustive]
pub enum Operation<'a> {
    Http {
        method: &'a http::Method,
        headers: &'a http::HeaderMap,
    },
    HttpClient {
        method: &'a http::Method,
        origin: &'a url::Origin,
        headers: &'a mut http::HeaderMap,
    },
    Command {
        name: &'a str,
    },
    CommandWithParent {
        name: &'a str,
        parent: &'a TraceContext,
    },
    ScheduledTask {
        name: &'a str,
    },
    Sql {
        system: &'static str,
        operation: Option<&'static str>,
    },
    JobDispatch {
        destination: &'a str,
        trace: &'a mut Option<TraceContext>,
    },
    JobCreate {
        destination: &'a str,
        trace: &'a mut Option<TraceContext>,
    },
    Job {
        name: &'a str,
        attempt: u32,
        trace: Option<&'a TraceContext>,
    },
    JobExecution {
        name: &'a str,
        parent: Option<&'a TraceContext>,
    },
}

/// 跨进程携带的 W3C 消息创建上下文。
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct TraceContext {
    traceparent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tracestate: Option<String>,
}

impl TraceContext {
    #[cfg(feature = "opentelemetry")]
    pub(crate) fn current_job_trace() -> Option<Self> {
        use opentelemetry::propagation::TextMapPropagator;
        use opentelemetry_sdk::propagation::TraceContextPropagator;
        use tracing_opentelemetry::OpenTelemetrySpanExt;

        let mut carrier = std::collections::HashMap::<String, String>::new();
        TraceContextPropagator::new()
            .inject_context(&tracing::Span::current().context(), &mut carrier);
        Some(Self {
            traceparent: carrier.remove("traceparent")?,
            tracestate: carrier
                .remove("tracestate")
                .filter(|state| !state.is_empty() && state.len() <= 512),
        })
    }

    pub(crate) fn from_environment() -> Option<Self> {
        let mut headers = http::HeaderMap::new();
        for (variable, header) in [("TRACEPARENT", "traceparent"), ("TRACESTATE", "tracestate")] {
            if let Ok(value) = std::env::var(variable)
                && let Ok(value) = http::HeaderValue::from_str(&value)
            {
                headers.insert(header, value);
            }
        }
        Self::from_headers(&headers)
    }

    pub(crate) fn environment(&self) -> Vec<(String, String)> {
        self.headers()
            .iter()
            .filter_map(|(name, value)| {
                Some((
                    name.as_str().to_ascii_uppercase(),
                    value.to_str().ok()?.to_owned(),
                ))
            })
            .collect()
    }

    pub fn from_headers(headers: &http::HeaderMap) -> Option<Self> {
        let traceparent = headers.get("traceparent")?.to_str().ok()?;
        if traceparent.len() > 512 {
            return None;
        }
        let tracestate = headers
            .get("tracestate")
            .and_then(|value| value.to_str().ok())
            .filter(|value| value.len() <= 512)
            .map(str::to_owned);
        Some(Self {
            traceparent: traceparent.to_owned(),
            tracestate,
        })
    }

    pub fn headers(&self) -> http::HeaderMap {
        let mut headers = http::HeaderMap::new();
        if self.traceparent.len() <= 512
            && let Ok(value) = http::HeaderValue::from_str(&self.traceparent)
        {
            headers.insert("traceparent", value);
        }
        if let Some(state) = &self.tracestate
            && state.len() <= 512
            && let Ok(value) = http::HeaderValue::from_str(state)
        {
            headers.insert("tracestate", value);
        }
        headers
    }
}

pub(crate) fn deserialize_trace<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<TraceContext>, D::Error> {
    let value = <serde_json::Value as serde::Deserialize>::deserialize(deserializer)?;
    // 旧版本或第三方生产者携带不认识的字段时，任务仍然可执行。
    let trace = serde_json::from_value::<TraceContext>(value).ok();
    Ok(trace.filter(|trace| trace.headers().contains_key("traceparent")))
}

/// 操作的终态。错误文案由单独的异常报告管线处理。
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum Outcome {
    Http(http::StatusCode),
    /// 正文发送失败，状态码仍为已生成的响应状态。
    HttpBodyFailed(http::StatusCode),
    /// 响应正文在完成前被丢弃。
    HttpBodyCancelled(http::StatusCode),
    Command(i32),
    HttpClient(Result<http::StatusCode, &'static str>),
    HttpClientBodyFailed {
        status: http::StatusCode,
        category: &'static str,
    },
    HttpClientBodyCancelled(http::StatusCode),
    Job(JobOutcome),
    JobDispatch {
        failed: bool,
    },
    Sql {
        failed: bool,
    },
    Failed,
    Cancelled,
}

/// 队列执行的终态。
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum JobOutcome {
    Processed,
    Deleted,
    Debounced,
    MissingModels,
    Retrying,
    Released,
    TimedOut,
    Failed,
    Idle,
}

/// 共享异常的稳定身份。持有它不会保留异常内容，也不会复用已经报告的地址。
pub struct ExceptionIdentity(Weak<dyn Error + Send + Sync>);

impl ExceptionIdentity {
    pub(crate) fn new(identity: Weak<dyn Error + Send + Sync>) -> Self {
        Self(identity)
    }
}

impl PartialEq for ExceptionIdentity {
    fn eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
}

impl Eq for ExceptionIdentity {}

/// 一个应用的观测扩展。
pub trait Observer: Send + Sync + 'static {
    fn begin(&self, operation: Operation<'_>) -> Option<Box<dyn Observation>>;

    /// 接收通过框架报告策略的异常。
    fn report(&self, _identity: Option<ExceptionIdentity>, _snapshot: &serde_json::Value) {}

    fn current_trace(&self) -> Option<TraceContext> {
        None
    }
}

/// 对一次执行建立上下文，且在结束或取消时收尾。
pub trait Observation: Send + Sync {
    /// 同步调用一次 poll。上下文守卫应在返回前退出。
    fn in_scope(&self, poll: &mut dyn FnMut());
    fn finish(&mut self, outcome: Outcome);
}

struct Registered(Arc<dyn Observer>);

/// 为当前应用登记观察者。
pub fn register(
    container: &Container,
    observer: Arc<dyn Observer>,
) -> Result<(), BindingResolutionError> {
    container.instance(Arc::new(Registered(observer)))?;
    Ok(())
}

pub(crate) fn begin_sql(
    owner: Option<Arc<Container>>,
    system: &'static str,
    sql: &str,
) -> Execution {
    // 只映射固定操作词。不会向观察者传递 SQL、绑定值或标识符。
    const OPERATIONS: [&str; 12] = [
        "SELECT", "INSERT", "UPDATE", "DELETE", "REPLACE", "MERGE", "CREATE", "ALTER", "DROP",
        "TRUNCATE", "PRAGMA", "CALL",
    ];
    let operation = sql.split_ascii_whitespace().next().and_then(|first| {
        OPERATIONS
            .into_iter()
            .find(|operation| first.eq_ignore_ascii_case(operation))
    });
    let observer = owner
        .as_ref()
        .and_then(|owner| registered(owner))
        .and_then(|registration| registration.0.begin(Operation::Sql { system, operation }));
    let database = match system {
        "pgsql" => "postgresql",
        "sqlsrv" => "microsoft.sql_server",
        driver => driver,
    };
    let span = tracing::debug_span!(
        target: "database",
        "db_query",
        otel.name = database,
        otel.kind = "client",
        otel.status_code = tracing::field::Empty,
        sentry.name = database,
        sentry.op = "db",
        db.system.name = database,
        db.operation.name = tracing::field::Empty,
        db.collection.name = tracing::field::Empty,
        db.query.text = tracing::field::Empty,
        db.response.status_code = tracing::field::Empty,
        error.type = tracing::field::Empty,
    );
    if span.is_disabled() {
        return Execution(observer);
    }
    #[cfg(feature = "opentelemetry")]
    if let Some(text) = sql_sanitize::sanitize(sql, system) {
        span.record("db.query.text", text.as_str());
    }
    if let Some((operation, table)) = sql_target::statement_target(sql) {
        span.record("db.operation.name", operation.as_str());
        if let Some(table) = table {
            span.record("db.collection.name", table.as_str());
            let name = format!("{operation} {table}");
            span.record("otel.name", name.as_str());
            span.record("sentry.name", name.as_str());
        } else {
            span.record("otel.name", operation.as_str());
            span.record("sentry.name", operation.as_str());
        }
    }
    Execution(Some(Box::new(SqlObservation { span, observer })))
}

struct SqlObservation {
    span: tracing::Span,
    observer: Option<Box<dyn Observation>>,
}

impl Observation for SqlObservation {
    fn in_scope(&self, poll: &mut dyn FnMut()) {
        let _entered = self.span.enter();
        if let Some(observer) = &self.observer {
            observer.in_scope(poll);
        } else {
            poll();
        }
    }

    fn finish(&mut self, outcome: Outcome) {
        if matches!(outcome, Outcome::Sql { failed: true }) {
            self.span.record("otel.status_code", "ERROR");
        }
        if let Some(observer) = self.observer.take() {
            let mut observer = observer;
            observer.finish(outcome);
        }
    }
}

fn registered(container: &Container) -> Option<Arc<Registered>> {
    if !container.has(crate::container::ServiceKey::typed::<Registered>()) {
        return None;
    }
    container.make::<Registered>().ok()
}

pub(crate) fn begin(container: &Container, operation: Operation<'_>) -> Execution {
    Execution(registered(container).and_then(|registration| registration.0.begin(operation)))
}

pub(crate) fn report(
    container: &Container,
    identity: Option<ExceptionIdentity>,
    snapshot: &serde_json::Value,
) {
    if let Some(registration) = registered(container) {
        registration.0.report(identity, snapshot);
    }
}

pub(crate) fn current_trace(container: &Container) -> Option<TraceContext> {
    registered(container).and_then(|registration| registration.0.current_trace())
}

#[derive(Default)]
pub(crate) struct Execution(Option<Box<dyn Observation>>);

impl Execution {
    pub(crate) fn is_disabled(&self) -> bool {
        self.0.is_none()
    }

    pub(crate) fn in_scope(&self, run: &mut dyn FnMut()) {
        if let Some(observation) = &self.0 {
            observation.in_scope(run);
        } else {
            run();
        }
    }

    pub(crate) async fn scope<T>(&self, future: impl Future<Output = T>) -> T {
        if self.is_disabled() {
            return future.await;
        }
        let mut future = std::pin::pin!(future);
        std::future::poll_fn(|cx| {
            let mut result = Poll::Pending;
            self.in_scope(&mut || result = future.as_mut().poll(cx));
            result
        })
        .await
    }

    pub(crate) fn finish(&mut self, outcome: Outcome) {
        if let Some(mut observation) = self.0.take() {
            observation.finish(outcome);
        }
    }

    pub(crate) async fn run<T>(
        mut self,
        future: impl Future<Output = T>,
        outcome: impl FnOnce(&T) -> Outcome,
    ) -> T {
        if self.is_disabled() {
            return future.await;
        }
        let result = self.scope(future).await;
        self.finish(outcome(&result));
        result
    }
    // SQL执行状态机已保证Send；在这里擦除具体类型，阻止调用者继续展开整个驱动Future布局。
    pub(crate) fn run_boxed<'a, T: 'a>(
        self,
        future: impl Future<Output = crate::database::DatabaseResult<T>> + Send + 'a,
        outcome: impl FnOnce(&crate::database::DatabaseResult<T>) -> Outcome + Send + 'a,
    ) -> std::pin::Pin<Box<dyn Future<Output = crate::database::DatabaseResult<T>> + Send + 'a>>
    {
        #[cfg(feature = "opentelemetry")]
        let future = async move { future.await.inspect_err(record_sql_error) };
        let future: std::pin::Pin<
            Box<dyn Future<Output = crate::database::DatabaseResult<T>> + Send + 'a>,
        > = Box::pin(future);
        Box::pin(self.run(future, outcome))
    }
}

#[cfg(feature = "opentelemetry")]
fn record_sql_error(error: &crate::database::DatabaseError) {
    let span = tracing::Span::current();
    if span
        .metadata()
        .is_none_or(|meta| meta.target() != "database" || meta.name() != "db_query")
    {
        return;
    }
    let code = sql_sanitize::error_code(error).unwrap_or_else(|| "_OTHER".to_owned());
    span.record("db.response.status_code", code.as_str());
    span.record("error.type", code.as_str());
    use tracing_opentelemetry::OpenTelemetrySpanExt;
    span.set_status(opentelemetry::trace::Status::error(format!(
        "database error {code}"
    )));
}

pub(crate) fn sql_stream<T>(
    start: impl FnOnce() -> Execution,
    stream: impl Stream<Item = crate::database::DatabaseResult<T>>,
) -> impl Stream<Item = crate::database::DatabaseResult<T>> {
    let mut start = Some(start);
    let mut execution = Execution::default();
    let mut stream = Box::pin(stream);
    futures_util::stream::poll_fn(move |cx| {
        if let Some(start) = start.take() {
            execution = start();
        }
        let mut result = Poll::Pending;
        if let Some(observation) = execution.0.as_ref() {
            observation.in_scope(&mut || {
                result = stream.as_mut().poll_next(cx);
                #[cfg(feature = "opentelemetry")]
                if let Poll::Ready(Some(Err(error))) = &result {
                    record_sql_error(error);
                }
            });
        } else {
            result = stream.as_mut().poll_next(cx);
        }
        let outcome = match &result {
            Poll::Ready(None) => Some(Outcome::Sql { failed: false }),
            Poll::Ready(Some(Err(_))) => Some(Outcome::Sql { failed: true }),
            _ => None,
        };
        if let Some(outcome) = outcome
            && let Some(mut observation) = execution.0.take()
        {
            observation.finish(outcome);
        }
        result
    })
}

impl Drop for Execution {
    fn drop(&mut self) {
        self.finish(Outcome::Cancelled);
    }
}
