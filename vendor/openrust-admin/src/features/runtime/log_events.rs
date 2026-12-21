//! 展示 Pail 捕获的执行元数据。日志正文和异常详情保留在受控运维终端。
use super::operations::unavailable;
use crate::{Block, Page};
use openrust::{
    http::{HttpError, HttpFuture, Request},
    support::facades::App,
};
use openrust_pail::{
    Files,
    value_objects::{MessageLogged, Origin},
};

pub struct LogEvents;

impl Page for LogEvents {
    const PATH: &'static str = "log-events";
    const LABEL: &'static str = "运行日志";

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async {
            let files = App::make::<Files>().await?;
            let records = tokio::task::spawn_blocking(move || files.recent())
                .await
                .map_err(unavailable)?
                .map_err(unavailable)?;
            let Some(records) = records else {
                return Ok(vec![Block::Text {
                    title: "Pail".into(),
                    body: "当前没有活动的 Pail 捕获".into(),
                }]);
            };
            Ok(vec![Block::Timeline {
                title: "近期 Pail 事件".into(),
                items: records.iter().filter_map(summary).collect(),
            }])
        })
    }
}

fn summary(record: &MessageLogged) -> Option<(String, String)> {
    let origin = match record.origin().ok()? {
        Origin::Console(_) => "Artisan",
        Origin::Http(_) => "HTTP",
        Origin::Queue(_) => "Worker",
    };
    let level = match record.level() {
        value @ ("DEBUG" | "INFO" | "NOTICE" | "WARNING" | "ERROR" | "CRITICAL" | "ALERT"
        | "EMERGENCY") => value,
        _ => return None,
    };
    let context = record.context();
    let reference = context
        .get("request_id")
        .and_then(serde_json::Value::as_str)
        .filter(|value| {
            (value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
                || (value.len() == 36
                    && value.as_bytes().iter().enumerate().all(|(i, byte)| {
                        if matches!(i, 8 | 13 | 18 | 23) {
                            *byte == b'-'
                        } else {
                            byte.is_ascii_hexdigit()
                        }
                    }))
        });
    let date = record.date().ok()?;
    let title = format!("{date} · {origin} · {level}");
    let body = reference.map_or_else(|| "记录未包含请求编号".into(), |id| format!("请求 {id}"));
    Some((title, body))
}
