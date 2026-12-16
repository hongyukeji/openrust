use std::error::Error;

use tracing::Span;
use tracing_opentelemetry::OpenTelemetrySpanExt;

pub(crate) fn record(span: &Span, kind: &str, description: impl Into<String>) {
    span.record("error.type", kind);
    span.set_status(opentelemetry::trace::Status::error(description.into()));
}

pub(crate) fn exit(span: &Span, code: i32) {
    record(span, &code.to_string(), format!("exited with code {code}"));
}

pub(crate) fn transport(span: &Span, error: &reqwest::Error) {
    let mut source: Option<&(dyn Error + 'static)> = Some(error);
    let mut kind = "_OTHER";
    if error.is_timeout() {
        kind = "timeout";
    } else {
        while let Some(cause) = source {
            if cause.is::<rustls::Error>() {
                kind = "tls";
                break;
            }
            if let Some(io) = cause.downcast_ref::<std::io::Error>() {
                match io.kind() {
                    std::io::ErrorKind::ConnectionRefused => {
                        kind = "connection_refused";
                        break;
                    }
                    std::io::ErrorKind::TimedOut => {
                        kind = "timeout";
                        break;
                    }
                    _ => {}
                }
            }
            // Hyper 只在消息前缀标明 DNS 解析失败。
            if cause.to_string().starts_with("dns error") {
                kind = "dns";
                break;
            }
            source = cause.source();
        }
    }
    record(span, kind, kind);
}

pub(crate) fn http(span: &Span, status: http::StatusCode, server: bool) {
    let description = if server {
        status
            .canonical_reason()
            .unwrap_or("Server Error")
            .to_owned()
    } else {
        format!("HTTP {}", status.as_u16())
    };
    record(span, status.as_str(), description);
}

// 只从结构化错误中读取类型和状态，不格式化外部服务返回的原始消息。
pub(crate) fn error(span: &Span, mut source: &(dyn Error + 'static), fallback: &'static str) {
    use crate::http::client::Error as ClientError;
    #[cfg(feature = "redis")]
    let mut redis = false;
    for _ in 0..32 {
        if let Some(error) = source.downcast_ref::<ClientError>() {
            match error {
                ClientError::Timeout => return record(span, "timeout", "timeout"),
                ClientError::Decode(_) => {
                    return record(span, "decode", "HTTP response decode failed");
                }
                ClientError::InvalidJson(_) => {
                    return record(span, "encode", "HTTP request encode failed");
                }
                ClientError::Status(response) => return http(span, response.status(), false),
                _ => {}
            }
        }
        if let Some(error) = source.downcast_ref::<std::io::Error>() {
            match error.kind() {
                std::io::ErrorKind::TimedOut => return record(span, "timeout", "timeout"),
                std::io::ErrorKind::ConnectionRefused => {
                    return record(span, "connection_refused", "connection_refused");
                }
                _ => {}
            }
        }
        if let Some(error) = source.downcast_ref::<crate::database::DatabaseError>() {
            let code = super::sql_sanitize::error_code(error).unwrap_or_else(|| "_OTHER".into());
            return record(span, &code, format!("database error {code}"));
        }
        #[cfg(feature = "redis")]
        {
            redis |= source.is::<crate::redis::RedisError>();
        }
        #[cfg(feature = "redis")]
        if let Some(error) = source.downcast_ref::<::redis::RedisError>() {
            let code = crate::redis::diagnostic_code(error.code().unwrap_or("_OTHER"));
            span.record("db.response.status_code", code);
            return record(span, code, format!("redis error {code}"));
        }
        if source.is::<serde_json::Error>() {
            return record(span, "json", "JSON error");
        }
        let Some(next) = source.source() else { break };
        source = next;
    }
    #[cfg(feature = "redis")]
    if redis {
        span.record("db.response.status_code", "_OTHER");
        return record(span, "_OTHER", "redis error _OTHER");
    }
    record(span, "_OTHER", fallback);
}
