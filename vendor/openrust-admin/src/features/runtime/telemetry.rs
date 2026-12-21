//! 后台展示宿主的遥测配置和本进程出口计数。
use crate::{Block, Page};
use openrust::http::{HttpError, HttpFuture, Request};

pub struct TelemetryStatus;

impl Page for TelemetryStatus {
    const PATH: &'static str = "telemetry-status";
    const LABEL: &'static str = "遥测状态";

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async {
            Ok(vec![
                #[cfg(feature = "opentelemetry")]
                tracing_status()?,
                #[cfg(feature = "new-relic")]
                new_relic_status().await?,
            ])
        })
    }
}

#[cfg(feature = "opentelemetry")]
fn tracing_status() -> Result<Block, HttpError> {
    use openrust::support::facades::Config;

    let state = if Config::get("opentelemetry.endpoint")?.is_some_and(|value| value.is_string()) {
        "已配置追踪导出，请在收集端核对接收结果"
    } else {
        "未配置追踪导出"
    };
    Ok(Block::Text {
        title: "OpenTelemetry".into(),
        body: state.into(),
    })
}

#[cfg(feature = "new-relic")]
async fn new_relic_status() -> Result<Block, HttpError> {
    use openrust::support::facades::{App, Config};

    let title = "New Relic".into();
    if !Config::get("new_relic.enabled")?.is_some_and(|value| value.as_bool() == Some(true)) {
        return Ok(Block::Text {
            title,
            body: "未启用遥测采集".into(),
        });
    }
    let recorder = App::make::<openrust_new_relic::NewRelic>().await?;
    let stats = recorder.export_stats();
    Ok(Block::Details {
        title,
        items: [
            ("本进程尝试导出", stats.attempts),
            ("本进程导出失败", stats.failures),
            ("收集端拒绝的记录", stats.rejected_items),
            ("队列已满丢弃的追踪", stats.dropped_spans),
            ("队列已满丢弃的日志", stats.dropped_logs),
        ]
        .map(|(label, count)| (label.into(), count.to_string()))
        .into(),
    })
}
