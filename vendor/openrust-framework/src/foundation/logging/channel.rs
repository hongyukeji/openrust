use std::{
    fmt,
    io::Write,
    sync::{Arc, RwLock, Weak},
};

use serde_json::Value;
use tracing::{
    Event,
    field::{Field, Visit},
    span::{Attributes, Id, Record},
};
use tracing_log::NormalizeEvent;
use tracing_subscriber::{
    EnvFilter, Layer, Registry,
    layer::{Context, Filter},
};

use crate::{
    config::LogLevel,
    log::{Level, LogContext, LogManager},
};

pub(super) struct Channel {
    manager: Weak<LogManager>,
    fallback: LogLevel,
    outputs: RwLock<(u64, Outputs)>,
}

type Outputs = Arc<[(Arc<LogLevel>, Arc<EnvFilter>)]>;

impl Channel {
    pub(super) fn new(manager: &Arc<LogManager>, level: LogLevel) -> Self {
        let revision = manager.tracing_revision();
        let outputs = manager
            .tracing_levels(level.clone())
            .into_iter()
            .map(|rule| {
                let filter = Arc::new(rule.filter());
                (Arc::new(rule), filter)
            })
            .collect();
        Self {
            manager: Arc::downgrade(manager),
            fallback: level,
            outputs: RwLock::new((revision, outputs)),
        }
    }

    fn outputs(&self) -> Outputs {
        let (revision, outputs) = self
            .outputs
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let Some(manager) = self.manager.upgrade() else {
            return outputs;
        };
        let next = manager.tracing_revision();
        if next == revision {
            return outputs;
        }
        let updated: Outputs = manager
            .tracing_levels(self.fallback.clone())
            .into_iter()
            .map(|rule| {
                // 保留未变指令的 span 匹配状态。
                outputs
                    .iter()
                    .find(|(prior, _)| **prior == rule)
                    .cloned()
                    .unwrap_or_else(|| {
                        let filter = Arc::new(rule.filter());
                        (Arc::new(rule), filter)
                    })
            })
            .collect();
        let mut current = self
            .outputs
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if current.0 == revision {
            *current = (next, updated);
        }
        current.1.clone()
    }
}

#[derive(Default)]
struct Fields(LogContext);

impl Fields {
    fn insert(&mut self, field: &Field, value: impl Into<Value>) {
        let name = field.name();
        if !matches!(
            name,
            "otel.name"
                | "otel.kind"
                | "otel.status_code"
                | "http.request.method"
                | "http.request.method_original"
                | "http.route"
                | "http.response.status_code"
                | "http.request.resend_count"
                | "url.path"
                | "url.scheme"
                | "url.full"
                | "server.address"
                | "server.port"
                | "process.exit.code"
                | "messaging.system"
                | "messaging.operation.name"
                | "messaging.operation.type"
                | "messaging.destination.name"
                | "messaging.message.id"
        ) {
            self.0.insert(name.to_owned(), value.into());
        }
    }
}

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.insert(field, value);
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.insert(field, value);
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.insert(field, value);
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.insert(field, value);
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.insert(field, value);
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.insert(field, format!("{value:?}"));
    }
}

impl Layer<Registry> for Channel {
    fn on_enter(&self, id: &Id, ctx: Context<'_, Registry>) {
        for (_, filter) in self.outputs().iter() {
            filter.as_ref().on_enter(id, ctx.clone());
        }
    }

    fn on_exit(&self, id: &Id, ctx: Context<'_, Registry>) {
        for (_, filter) in self.outputs().iter() {
            filter.as_ref().on_exit(id, ctx.clone());
        }
    }

    fn on_close(&self, id: Id, ctx: Context<'_, Registry>) {
        for (_, filter) in self.outputs().iter() {
            filter.as_ref().on_close(id.clone(), ctx.clone());
        }
    }

    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, Registry>) {
        for (_, filter) in self.outputs().iter() {
            // 运行期新增规则也必须识别已经注册过的调用点。
            let _ = <EnvFilter as Filter<Registry>>::callsite_enabled(filter, attrs.metadata());
            filter.as_ref().on_new_span(attrs, id, ctx.clone());
        }
        if let Some(span) = ctx.span(id) {
            let mut fields = Fields::default();
            attrs.record(&mut fields);
            span.extensions_mut().insert(fields);
        }
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: Context<'_, Registry>) {
        for (_, filter) in self.outputs().iter() {
            filter.as_ref().on_record(id, values, ctx.clone());
        }
        if let Some(span) = ctx.span(id) {
            // 在扩展锁外格式化用户字段，避免 Debug 回调重入。
            let mut updates = Fields::default();
            values.record(&mut updates);
            if let Some(fields) = span.extensions_mut().get_mut::<Fields>() {
                fields.0.extend(updates.0);
            }
        }
    }

    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, Registry>) {
        let Some(manager) = self.manager.upgrade() else {
            return;
        };
        let normalized = event.normalized_metadata();
        let meta = normalized.as_ref().unwrap_or_else(|| event.metadata());
        let mut matches = Vec::new();
        for (rule, filter) in self.outputs().iter() {
            if filter.as_ref().enabled(meta, ctx.clone()) {
                matches.push(rule.clone());
            }
        }
        if matches.is_empty() {
            return;
        }
        let level = match *meta.level() {
            tracing::Level::ERROR => Level::Error,
            tracing::Level::WARN => Level::Warning,
            tracing::Level::INFO => Level::Info,
            _ => Level::Debug,
        };
        let mut fields = Fields::default();
        event.record(&mut fields);
        let message = fields.0.remove("message");
        let message = message
            .as_ref()
            .and_then(Value::as_str)
            .unwrap_or(meta.name());
        fields.0.insert("target".into(), meta.target().into());
        if *meta.level() == tracing::Level::TRACE {
            fields.0.insert("tracing.level".into(), "TRACE".into());
        }
        if let Some(scope) = ctx.event_scope(event) {
            let spans: Vec<_> = scope
                .from_root()
                .map(|span| {
                    let mut values = span
                        .extensions()
                        .get::<Fields>()
                        .map(|fields| fields.0.clone())
                        .unwrap_or_default();
                    values.insert("name".into(), span.name().into());
                    Value::Object(values)
                })
                .collect();
            fields.0.insert("spans".into(), spans.into());
        }
        if let Err(error) = manager.log_tracing(level, message, &fields.0, matches) {
            let _ = writeln!(std::io::stderr(), "tracing 日志写入失败：{error}");
        }
    }
}
