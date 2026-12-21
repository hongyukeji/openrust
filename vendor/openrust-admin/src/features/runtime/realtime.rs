//! 通过宿主的广播连接检查 Reverb，结果只包含服务状态和连接数量。
use crate::{Block, Page};
use openrust::{
    http::{HttpError, HttpFuture, Request},
    support::facades::Config,
};
use openrust_reverb::ReverbBroadcaster;

pub struct RealtimeStatus;

impl Page for RealtimeStatus {
    const PATH: &'static str = "realtime-status";
    const LABEL: &'static str = "实时广播";

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async {
            let name = Config::string_or("broadcasting.default", "");
            let connections = Config::get("broadcasting.connections")?.unwrap_or_default();
            let profile = &connections[&name];
            let state = |body: &str| Block::Text {
                title: Self::LABEL.into(),
                body: body.into(),
            };
            if profile["driver"] != "reverb" {
                return Ok(vec![state("默认广播连接未配置为 Reverb")]);
            }
            let Ok(client) = ReverbBroadcaster::new(profile) else {
                return Ok(vec![state("Reverb 配置不可用")]);
            };
            match client.connection_count().await {
                Ok(count) => Ok(vec![
                    state("Reverb 已连接"),
                    Block::Statistic {
                        title: "已订阅的连接".into(),
                        value: count.to_string(),
                    },
                ]),
                Err(_) => Ok(vec![state("Reverb 连接失败，请检查宿主广播配置和监听进程")]),
            }
        })
    }
}
