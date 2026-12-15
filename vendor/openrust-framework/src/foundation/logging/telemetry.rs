use std::io::Write as _;

use opentelemetry::trace::TracerProvider as _;
use opentelemetry_sdk::trace::SdkTracerProvider;
use tracing_subscriber::{
    Layer, Registry,
    filter::{FilterExt, filter_fn},
};

use crate::config::LogLevel;

pub(super) fn exporter(
    settings: crate::config::opentelemetry::OpenTelemetry,
    app_name: String,
) -> Result<Option<SdkTracerProvider>, super::LoggingError> {
    use crate::config::opentelemetry::Sampler as Policy;
    use opentelemetry_otlp::{WithExportConfig, WithHttpConfig};
    use opentelemetry_sdk::{Resource, resource::TelemetryResourceDetector, trace::Sampler};

    let Some(endpoint) = settings.endpoint else {
        return Ok(None);
    };
    let name = settings
        .service_name
        .or_else(|| {
            settings
                .resource_attributes
                .get("service.name")
                .filter(|s| !s.is_empty())
                .cloned()
        })
        .unwrap_or(app_name);
    let resource = Resource::builder_empty()
        .with_detector(Box::new(TelemetryResourceDetector))
        .with_attributes(
            settings
                .resource_attributes
                .into_iter()
                .map(|(key, value)| opentelemetry::KeyValue::new(key, value)),
        )
        .with_service_name(name)
        .build();
    let sampler = match settings.sampler {
        Policy::AlwaysOn => Sampler::AlwaysOn,
        Policy::AlwaysOff => Sampler::AlwaysOff,
        Policy::TraceIdRatio(ratio) => Sampler::TraceIdRatioBased(ratio),
        Policy::ParentBasedAlwaysOn => Sampler::ParentBased(Box::new(Sampler::AlwaysOn)),
        Policy::ParentBasedAlwaysOff => Sampler::ParentBased(Box::new(Sampler::AlwaysOff)),
        Policy::ParentBasedTraceIdRatio(ratio) => {
            Sampler::ParentBased(Box::new(Sampler::TraceIdRatioBased(ratio)))
        }
    };
    // SDK 会再次解码请求头；保留环境配置中已经解码的百分号。
    let headers = settings
        .headers
        .into_iter()
        .map(|(key, value)| (key, value.replace('%', "%25")))
        .collect();
    let exporter = opentelemetry_otlp::SpanExporter::builder()
        .with_http()
        .with_endpoint(endpoint)
        .with_headers(headers)
        .build()
        .map_err(|_| super::LoggingError::OpenTelemetry)?;
    Ok(Some(
        SdkTracerProvider::builder()
            .with_resource(resource)
            .with_sampler(sampler)
            .with_batch_exporter(exporter)
            .build(),
    ))
}

pub(super) fn layer(
    provider: &SdkTracerProvider,
    level: &LogLevel,
) -> Box<dyn Layer<Registry> + Send + Sync> {
    let spans = filter_fn(|meta| meta.is_span() && *meta.level() <= tracing::Level::DEBUG);
    let events = level
        .filter()
        .and(filter_fn(|meta| meta.is_event() && application_event(meta)));
    let external = filter_fn(|meta| !meta.target().starts_with("opentelemetry"));
    let framework = level
        .filter()
        .and(filter_fn(|meta| meta.is_event() && framework_event(meta)));
    let parents = filter_fn(|meta| meta.is_span() && *meta.level() <= tracing::Level::DEBUG);
    tracing_opentelemetry::layer()
        .with_tracer(provider.tracer(env!("CARGO_PKG_NAME")))
        .with_threads(false)
        .with_tracked_inactivity(false)
        .with_filter(spans.or(events).and(external))
        .and_then(FrameworkEvents.with_filter(parents.or(framework)))
        .boxed()
}

// 依赖日志可能包含 SQL 字面量，框架事件须单独筛选字段后才能导出。
fn application_event(meta: &tracing::Metadata<'_>) -> bool {
    let target = meta.target();
    if target == "log" || framework_event(meta) {
        return false;
    }
    !meta.file().is_some_and(|file| {
        let file = file.replace('\\', "/");
        file.contains("/registry/src/")
            || file.contains("/git/checkouts/")
            || file.starts_with("/rustc/")
    })
}

fn framework_event(meta: &tracing::Metadata<'_>) -> bool {
    meta.target() == env!("CARGO_CRATE_NAME")
        || meta
            .target()
            .starts_with(concat!(env!("CARGO_CRATE_NAME"), "::"))
        || meta.file().is_some_and(|path| {
            path.replace('\\', "/")
                .contains("vendor/openrust-framework/")
        })
}

struct FrameworkEvents;

impl Layer<Registry> for FrameworkEvents {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        ctx: tracing_subscriber::layer::Context<'_, Registry>,
    ) {
        use opentelemetry::trace::TraceContextExt;
        let meta = event.metadata();
        if meta.fields().iter().any(|field| {
            matches!(
                field.name(),
                "to" | "from" | "cc" | "bcc" | "subject" | "html" | "text"
            )
        }) {
            return;
        }
        let Some(span) = ctx.event_span(event) else {
            return;
        };
        let Some(context) = tracing::dispatcher::get_default(|dispatch| {
            tracing_opentelemetry::get_otel_context(&span.id(), dispatch)
        }) else {
            return;
        };
        let mut fields = EventFields(vec![
            opentelemetry::KeyValue::new("level", meta.level().as_str()),
            opentelemetry::KeyValue::new("target", meta.target()),
        ]);
        event.record(&mut fields);
        context.span().add_event(meta.name(), fields.0);
    }
}

struct EventFields(Vec<opentelemetry::KeyValue>);

impl EventFields {
    fn push(&mut self, field: &tracing::field::Field, value: impl Into<opentelemetry::Value>) {
        // 错误、SQL 和插值消息可能包含业务数据，不能直接导出。
        if matches!(
            field.name(),
            "action"
                | "asset"
                | "attachments"
                | "attempt"
                | "batch"
                | "callback"
                | "channel"
                | "channels"
                | "dialect"
                | "duration_ms"
                | "event"
                | "exit_code"
                | "id"
                | "job"
                | "key"
                | "location"
                | "mailable"
                | "mailer"
                | "method"
                | "path"
                | "program"
                | "queue"
                | "reason"
                | "route"
                | "sender"
                | "socket"
                | "socket_id"
                | "spans"
                | "stack"
                | "status"
                | "step"
                | "store"
        ) {
            self.0
                .push(opentelemetry::KeyValue::new(field.name(), value));
        }
    }
}

impl tracing::field::Visit for EventFields {
    fn record_bool(&mut self, field: &tracing::field::Field, value: bool) {
        self.push(field, value);
    }
    fn record_i64(&mut self, field: &tracing::field::Field, value: i64) {
        self.push(field, value);
    }
    fn record_u64(&mut self, field: &tracing::field::Field, value: u64) {
        self.push(field, i64::try_from(value).unwrap_or(i64::MAX));
    }
    fn record_f64(&mut self, field: &tracing::field::Field, value: f64) {
        self.push(field, value);
    }
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        self.push(field, value.to_owned());
    }
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.push(field, format!("{value:?}"));
    }
}

pub(super) fn shutdown(provider: SdkTracerProvider) {
    if let Err(error) = provider.shutdown() {
        let _ = writeln!(std::io::stderr(), "退出前导出追踪数据失败：{error}");
    }
}
