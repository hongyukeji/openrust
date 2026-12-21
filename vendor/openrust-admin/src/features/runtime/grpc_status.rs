use crate::{Block, Field, Page, ToolForm};
use openrust::{
    grpc::{Grpc, tonic::Code},
    http::{HttpError, HttpFuture, Request},
};
use serde_json::Value;
use std::{marker::PhantomData, time::Duration};
use tonic_health::pb::{
    HealthCheckRequest, health_check_response::ServingStatus, health_client::HealthClient,
};

/// 一个由应用登记的标准 gRPC 健康检查。地址和调用凭据沿用具名客户端。
pub struct GrpcCheck {
    pub name: &'static str,
    pub client: &'static str,
    pub service: &'static str,
}

pub trait GrpcScope: Send + Sync + 'static {
    const PATH: &'static str = "grpc-status";
    const CHECKS: &'static [GrpcCheck];
}

pub struct GrpcStatus<S>(PhantomData<S>);

impl<S: GrpcScope> Page for GrpcStatus<S> {
    const PATH: &'static str = S::PATH;
    const LABEL: &'static str = "gRPC 服务";
    const FORM: Option<ToolForm> = Some(ToolForm {
        fields: &[Field::new("target", "检查名称").writable("required|string|max:128")],
        handle: probe::<S>,
    });
    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async {
            Ok(vec![Block::Details {
                title: "已登记的服务检查".into(),
                items: S::CHECKS
                    .iter()
                    .map(|target| (target.name.into(), target.service.into()))
                    .collect(),
            }])
        })
    }
}

fn probe<S: GrpcScope>(
    _: &mut Request,
    input: Value,
) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
    Box::pin(async move {
        let target = S::CHECKS
            .iter()
            .find(|target| input["target"].as_str() == Some(target.name))
            .ok_or(HttpError::NotFound)?;
        let connection = Grpc::connect(target.client).map_err(super::operations::unavailable)?;
        let mut client = HealthClient::new(connection);
        let request = HealthCheckRequest {
            service: target.service.into(),
        };
        let outcome =
            match tokio::time::timeout(Duration::from_secs(3), client.check(request)).await {
                Ok(Ok(response)) => match ServingStatus::try_from(response.into_inner().status) {
                    Ok(ServingStatus::Serving) => "可服务",
                    Ok(ServingStatus::NotServing) => "不可服务",
                    _ => "状态待核对",
                },
                Ok(Err(status)) => match status.code() {
                    Code::PermissionDenied | Code::Unauthenticated => "服务拒绝授权",
                    Code::NotFound | Code::Unimplemented => "服务未登记健康检查",
                    _ => "RPC 请求失败",
                },
                Err(_) => "RPC 响应超时",
            };
        Ok(vec![Block::Details {
            title: "gRPC 健康检查".into(),
            items: vec![
                ("检查".into(), target.name.into()),
                ("结果".into(), outcome.into()),
            ],
        }])
    })
}
