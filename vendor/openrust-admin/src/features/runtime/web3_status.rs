use crate::{Block, Field, Page, ToolForm};
use openrust::{
    http::{HttpError, HttpFuture, Request},
    support::facades::{App, Config},
};
use openrust_web3::{Error, Web3Manager};
use serde_json::Value;
use std::{marker::PhantomData, time::Duration};

/// 由宿主指定运维人员可探测的具名 RPC 连接。
pub trait Web3Scope: Send + Sync + 'static {
    const PATH: &'static str = "web3-status";
    const CONNECTIONS: &'static [&'static str];
}

pub struct Web3Status<S>(PhantomData<S>);

impl<S: Web3Scope> Page for Web3Status<S> {
    const PATH: &'static str = S::PATH;
    const LABEL: &'static str = "Web3 网络";
    const FORM: Option<ToolForm> = Some(ToolForm {
        fields: &[Field::new("connection", "连接名称").writable("required|string|max:128")],
        handle: probe::<S>,
    });

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async {
            let connections = Config::get("web3.connections")?.unwrap_or_default();
            let items = S::CONNECTIONS
                .iter()
                .map(|&name| {
                    (
                        name.into(),
                        connections[name]["chain_id"]
                            .as_u64()
                            .map_or("未配置".into(), |chain| format!("链 ID {chain}")),
                    )
                })
                .collect();
            Ok(vec![Block::Details {
                title: "已登记的网络".into(),
                items,
            }])
        })
    }
}

fn probe<S: Web3Scope>(
    _: &mut Request,
    input: Value,
) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
    Box::pin(async move {
        let name = input["connection"]
            .as_str()
            .filter(|name| S::CONNECTIONS.contains(name))
            .ok_or(HttpError::NotFound)?;
        let connections = Config::get("web3.connections")?.unwrap_or_default();
        let chain = connections[name]["chain_id"]
            .as_u64()
            .ok_or(HttpError::NotFound)?;
        let manager = App::make::<Web3Manager>().await?;
        let status = match tokio::time::timeout(
            Duration::from_secs(3),
            manager.connection(Some(name)),
        )
        .await
        {
            Ok(Ok(_)) => "网络 ID 匹配",
            Ok(Err(Error::Rpc(_))) => "RPC 请求失败",
            Ok(Err(_)) => "网络未通过核验",
            Err(_) => "RPC 响应超时",
        };
        Ok(vec![Block::Details {
            title: "网络探测".into(),
            items: vec![
                ("连接".into(), name.into()),
                ("预期链 ID".into(), chain.to_string()),
                ("结果".into(), status.into()),
            ],
        }])
    })
}
