#[cfg(feature = "ai-gateway")]
pub(crate) mod ai_gateway;
#[cfg(feature = "ai")]
pub(crate) mod ai_providers;
#[cfg(feature = "activitylog")]
pub(crate) mod audit;

#[cfg(any(feature = "pay", feature = "cashier"))]
pub(crate) mod billing;

#[cfg(feature = "grpc")]
pub(crate) mod grpc_status;

pub(crate) mod heartbeat;
pub(crate) mod history;
#[cfg(any(feature = "search", feature = "scout"))]
pub(crate) mod indexes;
pub(crate) mod inspection;
pub(crate) mod jobs;
#[cfg(feature = "localization-database")]
pub(crate) mod language_lines;
#[cfg(feature = "pail")]
pub(crate) mod log_events;
#[cfg(any(
    feature = "pulse",
    feature = "horizon",
    feature = "telescope",
    feature = "chat"
))]
pub(crate) mod monitoring;
pub(crate) mod operations;
#[cfg(feature = "pennant")]
pub(crate) mod pennant;
#[cfg(feature = "reverb")]
pub(crate) mod realtime;
#[cfg(any(feature = "inertia", feature = "minijinja"))]
pub(crate) mod rendering;
#[cfg(any(feature = "tinker", feature = "evm-wallet-vanity"))]
pub(crate) mod runtime_commands;
#[cfg(any(feature = "opentelemetry", feature = "new-relic"))]
pub(crate) mod telemetry;
#[cfg(feature = "translate")]
pub(crate) mod translation_preview;
#[cfg(feature = "web3")]
pub(crate) mod web3_status;
#[cfg(any(feature = "webhook-client", feature = "webhook-server"))]
pub(crate) mod webhooks;

/// 从请求读取 UTC 秒数，统一转成毫秒边界。
fn time_bound(
    request: &openrust::http::Request,
    name: &str,
) -> Result<Option<i64>, openrust::http::HttpError> {
    request
        .query(Some(name))?
        .map(|v| {
            v.as_str()
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|n| (0..=253_402_300_799).contains(n))
                .map(|seconds| seconds * 1000)
                .ok_or_else(|| openrust::abort(422).into())
        })
        .transpose()
}
