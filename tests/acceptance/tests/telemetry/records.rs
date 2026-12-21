//! 解码实际出站的三类 OTLP 消息，失败响应也要检查敏感字段。
use opentelemetry_proto::tonic::{
    collector::{logs::v1::*, metrics::v1::*, trace::v1::*},
    common::v1::{AnyValue, KeyValue, any_value},
    resource::v1::Resource,
};
pub(super) use opentelemetry_proto::tonic::{
    logs::v1::LogRecord,
    metrics::v1::{Metric, metric},
    trace::v1::Span,
};
use prost::Message;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) const PRIVATE: &[&str] = &[
    "private-command-input",
    "private-job-input",
    "private-url-id",
    "private-job-error",
    "private-exception-message",
    "private-explicit-report",
    "private-explicit-source",
    "private-log-context",
    "private-sql-literal",
    "private_missing_table",
    "private-cookie",
    "private-query",
    "private-license",
    "private-otel-header",
    "private-response-body",
];

pub(super) fn partial(path: &str) -> Vec<u8> {
    let error_message = "fixture partial success".to_owned();
    match path {
        "/v1/logs" => ExportLogsServiceResponse {
            partial_success: Some(ExportLogsPartialSuccess {
                rejected_log_records: 1,
                error_message,
            }),
        }
        .encode_to_vec(),
        "/v1/metrics" => ExportMetricsServiceResponse {
            partial_success: Some(ExportMetricsPartialSuccess {
                rejected_data_points: 2,
                error_message,
            }),
        }
        .encode_to_vec(),
        "/v1/traces" => ExportTraceServiceResponse {
            partial_success: Some(ExportTracePartialSuccess {
                rejected_spans: 3,
                error_message,
            }),
        }
        .encode_to_vec(),
        _ => panic!("未知路径 {path}"),
    }
}

fn value(v: &AnyValue) -> Value {
    use any_value::Value::*;
    match v.value.as_ref().unwrap() {
        StringValue(s) => json!(s),
        IntValue(n) => json!(n),
        BoolValue(b) => json!(b),
        DoubleValue(d) => json!(d),
        ArrayValue(a) => Value::Array(a.values.iter().map(value).collect()),
        KvlistValue(o) => attrs(&o.values),
        BytesValue(b) => json!(b),
        StringValueStrindex(_) => panic!("OTLP 导出不应包含尚未展开的字符串索引"),
    }
}
pub(super) fn attrs(fields: &[KeyValue]) -> Value {
    Value::Object(
        fields
            .iter()
            .map(|kv| (kv.key.clone(), value(kv.value.as_ref().unwrap())))
            .collect(),
    )
}
pub(super) fn body(log: &LogRecord) -> Value {
    value(log.body.as_ref().unwrap())
}
pub(super) fn code(span: &Span) -> i32 {
    span.status.as_ref().map_or(0, |v| v.code)
}
pub(super) fn histogram(metric: &Metric) -> Vec<Value> {
    let Some(metric::Data::Histogram(h)) = metric.data.as_ref() else {
        panic!("非直方图 {}", metric.name)
    };
    h.data_points
        .iter()
        .map(|pt| attrs(&pt.attributes))
        .collect()
}
fn service(resource: Option<Resource>) -> String {
    attrs(&resource.unwrap().attributes)["service.name"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[derive(Default)]
pub(super) struct Signals {
    pub spans: Vec<(String, Span)>,
    pub metrics: Vec<(String, Metric)>,
    pub logs: Vec<(String, LogRecord)>,
}
pub(super) struct Record {
    pub path: String,
    pub headers: BTreeMap<String, String>,
    pub bytes: Vec<u8>,
    pub status: u16,
}

pub(super) fn decode(records: &[Record]) -> Signals {
    decode_signals(records, &["sentry.name", "sentry.op"])
}

pub(super) fn decode_native(records: &[Record]) -> Signals {
    decode_signals(records, &[])
}

fn decode_signals(records: &[Record], exporter_specific_fields: &[&str]) -> Signals {
    let mut out = Signals::default();
    for Record {
        path,
        headers,
        bytes,
        status,
    } in records
    {
        assert_eq!(headers["content-type"], "application/x-protobuf");
        assert!(!headers.contains_key("api-key") && !headers.contains_key("x-private"));
        assert!(bytes.len() <= 999_999);
        for pattern in PRIVATE.iter().chain(exporter_specific_fields) {
            assert!(
                !bytes
                    .windows(pattern.len())
                    .any(|part| part == pattern.as_bytes()),
                "遥测泄露 {pattern}"
            );
        }
        if *status != 200 {
            continue;
        }
        match path.as_str() {
            "/v1/traces" => {
                for resource in ExportTraceServiceRequest::decode(bytes.as_slice())
                    .unwrap()
                    .resource_spans
                {
                    let name = service(resource.resource);
                    for scope in resource.scope_spans {
                        out.spans
                            .extend(scope.spans.into_iter().map(|s| (name.clone(), s)));
                    }
                }
            }
            "/v1/metrics" => {
                for resource in ExportMetricsServiceRequest::decode(bytes.as_slice())
                    .unwrap()
                    .resource_metrics
                {
                    let name = service(resource.resource);
                    for scope in resource.scope_metrics {
                        out.metrics
                            .extend(scope.metrics.into_iter().map(|m| (name.clone(), m)));
                    }
                }
            }
            "/v1/logs" => {
                for resource in ExportLogsServiceRequest::decode(bytes.as_slice())
                    .unwrap()
                    .resource_logs
                {
                    let name = service(resource.resource);
                    for scope in resource.scope_logs {
                        out.logs
                            .extend(scope.log_records.into_iter().map(|l| (name.clone(), l)));
                    }
                }
            }
            _ => panic!("未知 OTLP 路径 {path}"),
        }
    }
    out
}
