use super::{FIELDS, WebhookScope, details, replay_identity, request_fields};
use crate::{Block, Field, FieldType, Page, ToolForm};
use openrust::{
    http::{HttpError, HttpFuture, Request},
    support::facades::{App, Db, Facade as _},
};
use openrust_webhook_server::{
    DeliveryReview, DeliveryService, DeliveryStore, EndpointState, Error,
};
use serde_json::Value;
use std::marker::PhantomData;

pub struct WebhookDeliveries<S>(PhantomData<S>);

impl<S: WebhookScope> Page for WebhookDeliveries<S> {
    const PATH: &'static str = S::OUTBOUND_PATH;
    const LABEL: &'static str = "Webhook 投递";
    const FORM: Option<ToolForm> = Some(ToolForm {
        fields: FIELDS,
        handle: handle::<S>,
    });

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async {
            let store = store::<S>()?;
            let (failed, unknown) = tokio::try_join!(
                store.review_deliveries(DeliveryReview::Failed, None, 20),
                store.review_deliveries(DeliveryReview::Unknown, None, 20)
            )
            .map_err(error)?;
            Ok(vec![
                review("失败投递", failed.delivery_ids),
                review("结果待核对", unknown.delivery_ids),
            ])
        })
    }
}

fn review(title: &str, ids: Vec<String>) -> Block {
    details(
        title,
        ids.into_iter().map(|id| (id, "待复核".into())).collect(),
    )
}

fn store<S: WebhookScope>() -> Result<DeliveryStore, HttpError> {
    DeliveryStore::new(Db::connection(S::DATABASE)?, S::SCOPE).map_err(error)
}

fn handle<S: WebhookScope>(
    request: &mut Request,
    input: Value,
) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
    Box::pin(async move {
        let (operation, id) = request_fields(&input)?;
        let store = store::<S>()?;
        match operation {
            "inspect" => {
                let meta = store
                    .inspect_delivery(id)
                    .await
                    .map_err(error)?
                    .ok_or(HttpError::NotFound)?;
                let attempts = store.inspect_attempts(id, 0, 20).await.map_err(error)?;
                Ok(vec![
                    details(
                        "投递记录",
                        vec![
                            ("投递编号".into(), meta.id),
                            ("投递状态".into(), meta.state.into()),
                            ("投递次数".into(), meta.attempts.to_string()),
                        ],
                    ),
                    Block::Timeline {
                        title: "近期投递尝试".into(),
                        items: attempts
                            .data
                            .into_iter()
                            .map(|row| {
                                (
                                    row.number.to_string(),
                                    row.http_status.map_or_else(
                                        || row.outcome.into(),
                                        |code| format!("{} · HTTP {code}", row.outcome),
                                    ),
                                )
                            })
                            .collect(),
                    },
                ])
            }
            "replay" => {
                let (actor, reason) = replay_identity(request, &input).await?;
                let app = App::get_facade_root()?;
                let service = DeliveryService::with_registered_policy(&app, store)
                    .await
                    .map_err(error)?;
                let replay = service
                    .replay(id, &actor, &reason, false)
                    .await
                    .map_err(error)?;
                Ok(vec![Block::Text {
                    title: "已登记投递重放".into(),
                    body: format!("{} · 第 {} 次重放", replay.delivery_id, replay.generation),
                }])
            }
            _ => Err(openrust::abort(422).into()),
        }
    })
}

fn error(err: Error) -> HttpError {
    match err {
        Error::ReplayDenied => openrust::abort(403).into(),
        Error::ReplayUnavailable | Error::ReplayConflict | Error::EndpointConflict => {
            openrust::abort(409).into()
        }
        Error::InvalidConfig(_) => openrust::abort(422).into(),
        other => super::super::operations::unavailable(other),
    }
}

pub struct WebhookEndpoints<S>(PhantomData<S>);

impl<S: WebhookScope> Page for WebhookEndpoints<S> {
    const PATH: &'static str = S::ENDPOINTS_PATH;
    const LABEL: &'static str = "Webhook 端点";
    const FORM: Option<ToolForm> = Some(ToolForm {
        fields: &[
            Field::new("name", "已登记端点").writable("required|string|max:128"),
            Field::new("revision", "配置修订")
                .kind(FieldType::Integer)
                .writable("required|integer|min:1"),
            Field::new("operation", "操作")
                .options(&[("pause", "暂停"), ("resume", "恢复")])
                .writable("required|string|in:pause,resume"),
        ],
        handle: update_endpoint::<S>,
    });
    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(endpoints::<S>())
    }
}

async fn endpoints<S: WebhookScope>() -> Result<Vec<Block>, HttpError> {
    let store = store::<S>()?.endpoints();
    let mut items = Vec::new();
    for name in S::OUTBOUND_ENDPOINTS {
        if let Some(endpoint) = store.find(name).await.map_err(error)? {
            let state = match endpoint.state() {
                EndpointState::Active => "已启用",
                EndpointState::Paused => "已暂停",
                EndpointState::Deleted => "已移除",
            };
            items.push((
                endpoint.name().into(),
                format!("{state} · 修订 {}", endpoint.revision()),
            ));
        } else {
            items.push(((*name).into(), "未登记".into()));
        }
    }
    Ok(vec![details("已登记的出站端点", items)])
}

fn update_endpoint<S: WebhookScope>(
    _: &mut Request,
    input: Value,
) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
    Box::pin(async move {
        let name = input["name"]
            .as_str()
            .filter(|name| S::OUTBOUND_ENDPOINTS.contains(name))
            .ok_or(HttpError::NotFound)?;
        let revision = input["revision"]
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| openrust::abort(422))?;
        let store = store::<S>()?.endpoints();
        match input["operation"].as_str() {
            Some("pause") => store.pause(name, revision).await,
            Some("resume") => store.resume(name, revision).await,
            _ => return Err(openrust::abort(422).into()),
        }
        .map_err(error)?;
        endpoints::<S>().await
    })
}
