use super::{FIELDS, WebhookScope, details, replay_identity, request_fields};
use crate::{Block, Page, ToolForm};
use openrust::{
    http::{HttpError, HttpFuture, Request},
    support::facades::{App, Db},
};
use openrust_webhook_client::{DatabaseWebhookStore, Error, WebhookConfigRepository, replay};
use serde_json::Value;
use std::marker::PhantomData;

pub struct WebhookReceipts<S>(PhantomData<S>);

impl<S: WebhookScope> Page for WebhookReceipts<S> {
    const PATH: &'static str = S::INBOUND_PATH;
    const LABEL: &'static str = "Webhook 接收";
    const FORM: Option<ToolForm> = Some(ToolForm {
        fields: FIELDS,
        handle: handle::<S>,
    });

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async {
            let receipts = store::<S>()?.exhausted_receipts(20).await.map_err(error)?;
            let repository = App::make::<WebhookConfigRepository>().await?;
            let configs = S::INBOUND_PROFILES
                .iter()
                .map(|&name| {
                    let status = match repository.get_config(name) {
                        Ok(Some(profile)) => format!("修订 {}", profile.revision()),
                        Ok(None) => "未登记".into(),
                        Err(_) => "配置不可用".into(),
                    };
                    (name.into(), status)
                })
                .collect();
            Ok(vec![
                details("接收配置", configs),
                details(
                    "待复核的接收记录",
                    receipts
                        .into_iter()
                        .map(|receipt| {
                            (
                                receipt.id,
                                format!("{} · 重放 {}", receipt.profile, receipt.replay_generation),
                            )
                        })
                        .collect(),
                ),
            ])
        })
    }
}

fn store<S: WebhookScope>() -> Result<DatabaseWebhookStore, HttpError> {
    DatabaseWebhookStore::new(Db::connection(S::DATABASE)?, S::SCOPE).map_err(error)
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
                    .inspect_receipt(id)
                    .await
                    .map_err(error)?
                    .ok_or(HttpError::NotFound)?;
                let attempts = store
                    .inspect_processing_attempts(id, 0, 20)
                    .await
                    .map_err(error)?;
                Ok(vec![
                    details(
                        "接收记录",
                        vec![
                            ("记录编号".into(), meta.id),
                            ("配置".into(), meta.profile),
                            ("处理状态".into(), format!("{:?}", meta.state)),
                            ("重放次数".into(), meta.replay_generation.to_string()),
                        ],
                    ),
                    Block::Timeline {
                        title: "近期处理尝试".into(),
                        items: attempts
                            .data
                            .into_iter()
                            .map(|row| (row.generation.to_string(), row.outcome.into()))
                            .collect(),
                    },
                ])
            }
            "replay" => {
                let (actor, reason) = replay_identity(request, &input).await?;
                let generation = replay::request(&store, id, &actor, &reason)
                    .await
                    .map_err(error)?;
                Ok(vec![Block::Text {
                    title: "已登记接收重放".into(),
                    body: format!("{id} · 第 {generation} 次重放"),
                }])
            }
            _ => Err(openrust::abort(422).into()),
        }
    })
}

fn error(err: Error) -> HttpError {
    match err {
        Error::ReplayDenied => openrust::abort(403).into(),
        Error::ReplayUnavailable => openrust::abort(409).into(),
        Error::InvalidConfig(_) => openrust::abort(422).into(),
        other => super::super::operations::unavailable(other),
    }
}
