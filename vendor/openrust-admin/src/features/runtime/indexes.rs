//! 索引维护复用 Artisan 命令、框架队列和批次账本。索引清单由宿主登记。
use super::operations::unavailable;
use crate::{Block, Field, Page, ToolForm};
use openrust::{
    bus::Bus,
    console::Output,
    contracts::{auth::Authenticatable, queue::JobHandler},
    database::eloquent::Model,
    http::{HttpError, HttpFuture, Request},
    queue::{JobContext, JobOptions, Payload, QueueError, QueueFuture, QueueResult},
    routing::{Router, RoutingError},
    support::facades::{Artisan, Config, Gate, Queue},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{marker::PhantomData, sync::Arc};

const PATH: &str = "search-indexes";
const JOB: &str = "admin.search.import";

pub trait SearchIndexes: Send + Sync + 'static {
    /// 登录账号模型。Worker 使用主连接重新加载账号。
    type User: Model + Authenticatable;
    /// 机器值为 search:模型名 或 scout:模型名，与各自的 Artisan 注册名一致。
    const TARGETS: &'static [(&'static str, &'static str)];
}

pub struct IndexMaintenance<C>(PhantomData<C>);

#[macro_export]
macro_rules! register_search_indexes {
    ($config:ty) => {
        $crate::__inventory::submit! {
            $crate::Registration("search-indexes", $crate::register_index_maintenance::<$config>)
        }
    };
}

pub fn register_index_maintenance<C: SearchIndexes>(
    router: &mut Router,
) -> Result<(), RoutingError> {
    crate::register_page::<IndexMaintenance<C>>(router)?;
    Queue::register(JOB, Arc::new(IndexWorker::<C>(PhantomData))).map_err(|source| {
        RoutingError::ExtensionRegistration {
            source: source.into(),
        }
    })
}

impl<C: SearchIndexes> Page for IndexMaintenance<C> {
    const PATH: &'static str = PATH;
    const LABEL: &'static str = "搜索索引";
    const FORM: Option<ToolForm> = Some(ToolForm {
        fields: &[
            Field::new("target", "模型")
                .options(C::TARGETS)
                .writable("required|string|max:200"),
            Field::new("mode", "导入方式")
                .options(&[
                    ("import", "导入当前可索引内容"),
                    ("fresh", "清空后重新导入"),
                ])
                .writable("required|string|in:import,fresh"),
        ],
        handle: submit::<C>,
    });

    fn blocks(_: &mut Request) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
        Box::pin(async {
            let mut items = Vec::new();
            for &(target, label) in C::TARGETS {
                let state = target_for::<C>(target).map_or_else(
                    || "搜索扩展未启用或索引登记无效".to_owned(),
                    |(engine, _)| match engine {
                        "search" => Config::string_or("search.engine", "database"),
                        _ => Config::string_or("scout.driver", "collection"),
                    },
                );
                items.push((label.to_owned(), state));
            }
            Ok(vec![
                Block::Details { title: "宿主登记的索引".into(), items },
                Block::Text {
                    title: "任务进度".into(),
                    body: "在队列与调度的批次中查看进度，失败后从失败任务重试。清空后重新导入期间，索引内容会暂时不完整。".into(),
                },
            ])
        })
    }
}

fn target_for<C: SearchIndexes>(target: &str) -> Option<(&'static str, &str)> {
    if !C::TARGETS.iter().any(|&(name, _)| name == target) {
        return None;
    }
    let (engine, model) = target.split_once(':')?;
    let engine = match engine {
        "search" if cfg!(feature = "search") => "search",
        "scout" if cfg!(feature = "scout") => "scout",
        _ => return None,
    };
    if !model
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        || !model.bytes().all(|value| {
            value.is_ascii_alphanumeric() || matches!(value, b'_' | b':' | b'-' | b'.')
        })
    {
        return None;
    }
    Some((engine, model))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct IndexWork {
    target: String,
    actor: i64,
    fresh: bool,
}

fn submit<C: SearchIndexes>(
    request: &mut Request,
    values: Value,
) -> HttpFuture<'_, Result<Vec<Block>, HttpError>> {
    Box::pin(async move {
        let value = values["target"]
            .as_str()
            .ok_or_else(|| openrust::abort(422))?;
        target_for::<C>(value).ok_or_else(|| openrust::abort(422))?;
        let &(_, label) = C::TARGETS
            .iter()
            .find(|&&(target, _)| target == value)
            .ok_or_else(|| openrust::abort(422))?;
        let payload = Payload::new(
            JOB,
            IndexWork {
                target: value.to_owned(),
                actor: crate::role_api::actor_id(request).await?,
                fresh: values["mode"] == "fresh",
            },
        )
        .map_err(unavailable)?
        .with_options(JobOptions {
            max_tries: Some(1),
            ..JobOptions::default()
        });
        let batch = Bus::batch([payload])
            .name(format!("搜索索引 · {label}"))
            .track_members()
            .allow_failures()
            .dispatch()
            .await
            .map_err(unavailable)?;
        Ok(vec![Block::Text {
            title: label.into(),
            body: format!("批次 {}", batch.id()),
        }])
    })
}

struct IndexWorker<C>(PhantomData<C>);
impl<C: SearchIndexes> JobHandler for IndexWorker<C> {
    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let work: IndexWork = serde_json::from_value(payload.data().clone())
                .map_err(|_| QueueError::InvalidPayload)?;
            let (engine, model) =
                target_for::<C>(&work.target).ok_or(QueueError::InvalidPayload)?;
            let batch = payload.batch_id().ok_or(QueueError::InvalidPayload)?;
            if Bus::find_batch(batch)
                .await?
                .is_none_or(|row| row.cancelled())
            {
                return Ok(());
            }
            let mut query = C::User::on_write_connection().map_err(QueueError::backend)?;
            let user = query
                .where_key(work.actor)
                .first()
                .await
                .map_err(QueueError::backend)?;
            let Some(user) = user else {
                context.fail_without_retry();
                return Err(QueueError::execution(std::io::Error::other(
                    "索引维护账号不存在",
                )));
            };
            let gate = Gate::for_user(Some(Arc::new(user))).map_err(QueueError::backend)?;
            let mut permitted = !crate::session::suspended_id(work.actor)
                .await
                .map_err(|_| QueueError::InvalidPayload)?;
            for ability in [
                "admin.access".to_owned(),
                crate::resources::page::ability(PATH),
                crate::resources::page::submit_ability(PATH),
            ] {
                permitted &= gate
                    .allows(&ability, &[])
                    .await
                    .map_err(QueueError::backend)?;
            }
            if !permitted {
                context.fail_without_retry();
                return Err(QueueError::execution(std::io::Error::other(
                    "索引维护授权已失效",
                )));
            }
            let mut arguments = vec![model.into()];
            if work.fresh {
                arguments.push("--fresh".into());
            }
            let status = Artisan::call_exact(
                &format!("{engine}:import"),
                &arguments,
                &mut Output::default(),
            )
            .await;
            if !matches!(status, Ok(0)) {
                return Err(QueueError::execution(std::io::Error::other("索引导入失败")));
            }
            Ok(())
        })
    }
}
