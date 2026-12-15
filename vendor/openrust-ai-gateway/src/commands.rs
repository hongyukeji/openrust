use std::sync::Arc;

use openrust::{
    console::{
        ArtisanCommand as Command, AsOutput, AsyncCommandCallback, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output, OutputOptions,
    },
    foundation::Application,
    support::{
        Str,
        facades::{Artisan, Facade},
    },
};
use serde_json::{Value, json};

use crate::{
    billing::adjustments::Direction,
    budget::BudgetScope,
    gateway::Gateway,
    localization::{NAMESPACE, error as localized_error, error_with},
    managed_keys::{KeyRecord, PREFIX, now},
    storage::StorageFeature,
    usage::UsageStore,
};

pub(crate) fn register() -> Result<(), ConsoleError> {
    for (kind, signature) in [
        (
            Kind::Create,
            "ai:gateway:key:create {name : Key 名称} {group : 授权分组} {--expires-in= : 有效秒数} {--requests-per-minute= : 每分钟请求限额}",
        ),
        (Kind::Rotate, "ai:gateway:key:rotate {id : Key ID}"),
        (Kind::Revoke, "ai:gateway:key:revoke {id : Key ID}"),
        (
            Kind::List,
            "ai:gateway:key:list {--before= : 从该 Key ID 之前开始} {--limit= : 返回条数，默认 50}",
        ),
    ] {
        Artisan::add(Box::new(KeyCommand {
            kind,
            definition: CommandDefinition::from_signature(signature)?
                .with_help_namespace(NAMESPACE),
        }))?;
    }
    Artisan::command_with(
        "ai:gateway:batch-files:prune {--limit= : 每批最多清理条数，默认 100} {--pretend : 只统计待清理文件}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let gateway = command_gateway()?;
                let store = feature_store(&gateway, StorageFeature::GeminiBatches)?;
                let limit = bounded_limit(input, 100, 500)?;
                let report = store.prune_gemini_batch_files(
                    limit as u64,
                    input.matches().get_flag("pretend"),
                ).await.map_err(|_| ConsoleError::new(localized_error("batch_files_prune_failed", "无法清理已过期的批文件")))?;
                write_json(output, json!({
                    "candidates":report.candidates, "removed":report.removed, "failed":report.failed
                }))?;
                Ok(i32::from(report.failed != 0))
            })
        }),
    )?.with_help_namespace(NAMESPACE)?;
    Artisan::command_with(
        "ai:gateway:usage:list {--request-id= : 请求 ID} {--key-id= : 托管 Key ID} {--before= : 用量记录游标} {--limit= : 返回条数，默认 50} {--billing : 附加计费快照与金额} {--invocation-id= : SDK 调用 ID} {--invocation-scope= : 调用方作用域}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let gateway = command_gateway()?;
                let store = if input.matches().get_flag("billing") {
                    feature_store(&gateway, StorageFeature::Billing)?
                } else {
                    usage_store(&gateway)?
                };
                let request = argument(input, "request-id").map(identifier).transpose()?;
                let key = argument(input, "key-id").map(identifier).transpose()?;
                let before = argument(input, "before").map(identifier).transpose()?;
                let limit = bounded_limit(input, 50, 100)?;
                let invocation = argument(input, "invocation-id")
                    .map(identifier)
                    .transpose()?;
                let invocation_scope = argument(input, "invocation-scope")
                    .map(|scope| {
                        if scope.len() == 64 && scope.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                            Ok(scope.to_ascii_lowercase())
                        } else {
                            Err(ConsoleError::new(localized_error("usage_scope_invalid", "调用方作用域必须为 64 位十六进制值")))
                        }
                    })
                    .transpose()?;
                let invocation = invocation.map(str::to_ascii_uppercase);
                let (records, charges) = store
                    .list(
                        request,
                        key,
                        before,
                        (invocation.as_deref(), invocation_scope.as_deref()),
                        limit as u64,
                        input.matches().get_flag("billing"),
                    )
                    .await
                    .map_err(|_| ConsoleError::new(localized_error("usage_read_failed", "无法读取网关用量记录")))?;
                let next = records
                    .last()
                    .filter(|_| records.len() == limit as usize)
                    .map(|record| &record.id);
                let mut result = json!({"usage":records,"next":next});
                if let Some(charges) = charges {
                    result["charges"] = json!(charges);
                }
                write_json(output, result)?;
                Ok(0)
            })
        }),
    )?.with_help_namespace(NAMESPACE)?;
    Artisan::command_with(
        "ai:gateway:billing:import {file : 供应商账单 JSON 文件} {--actor= : 审计操作者}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let gateway = command_gateway()?;
                let store = feature_store(&gateway, StorageFeature::Reconciliation)?;
                let path = required(input, "file")?;
                let actor = argument(input, "actor")
                    .filter(|actor| !actor.is_empty())
                    .ok_or_else(|| {
                        ConsoleError::new(localized_error(
                            "billing_actor_required",
                            "请用 --actor 指定审计操作者",
                        ))
                    })?;
                let file = std::fs::File::open(path).map_err(|_| {
                    ConsoleError::new(localized_error("billing_input_unreadable", "无法读取文件"))
                })?;
                let report =
                    serde_json::from_reader(std::io::BufReader::new(file)).map_err(|_| {
                        ConsoleError::new(localized_error(
                            "billing_input_invalid",
                            "文件需要包含此命令支持的有效 JSON 数据",
                        ))
                    })?;
                let result = store
                    .import_cost_report(report, actor.into())
                    .await
                    .map_err(crate::reconciliation::import_console_error)?;
                write_json(output, json!(result))?;
                Ok(0)
            })
        }),
    )?
    .with_help_namespace(NAMESPACE)?;
    Artisan::command_with(
        "ai:gateway:billing:pull-openai {day : UTC 午夜 Unix 秒或 yesterday} {project : OpenAI 项目 ID} {provider : 网关具名上游连接} {--revision= : 报表版本} {--complete : 已确认账期数据完整} {--restart : 从首页重拉未完成的报表} {--actor= : 审计操作者}",
        AsyncCommandCallback::new(|app, input, output| {
            Box::pin(async move {
                use crate::reconciliation::{openai_costs, valid};
                let current = now();
                let day = match required(input, "day")? {
                    "yesterday" => (current.div_euclid(openai_costs::DAY) - 1)
                        * openai_costs::DAY,
                    day => day.parse::<i64>().ok()
                        .filter(|day| *day >= 0 && day % openai_costs::DAY == 0)
                        .ok_or_else(|| ConsoleError::new(localized_error("billing_utc_midnight", "账期日期须为 UTC 午夜 Unix 秒")))?,
                };
                if day.checked_add(openai_costs::DAY).is_none_or(|end| end > current) {
                    return Err(ConsoleError::new(localized_error("billing_utc_day_complete", "组织报表拉取需要已结束的 UTC 日期")));
                }
                let project = required(input, "project")?;
                let provider = required(input, "provider")?;
                let actor = required(input, "actor")?;
                if !valid(project, 128) || !valid(provider, 255) || !valid(actor, 128) {
                    return Err(ConsoleError::new(localized_error("billing_pull_scope_invalid", "无效的项目、上游连接或审计操作者")));
                }
                let revision = positive(input, "revision")?.unwrap_or(1);
                let gateway = command_gateway()?;
                let store = feature_store(&gateway, StorageFeature::Reconciliation)?;
                let environment = app.make::<openrust::config::Environment>().await
                    .map_err(|_| ConsoleError::new(localized_error(
                        "billing_openai_credentials_unreadable",
                        "无法读取组织成本凭据配置",
                    )))?;
                let token = environment.get("OPENAI_ADMIN_API_KEY")
                    .filter(|token| !token.trim().is_empty())
                    .ok_or_else(|| ConsoleError::new(localized_error("billing_openai_admin_key_required", "请配置 OPENAI_ADMIN_API_KEY")))?;
                let result = store.pull_openai_cost_report(openai_costs::Pull {
                    token, project, provider, day, revision,
                    complete: input.option("complete") == Some(Value::Bool(true)),
                    restart: input.option("restart") == Some(Value::Bool(true)),
                }, actor.into())
                    .await?;
                write_json(output, json!(result))?;
                Ok(0)
            })
        }),
    )?
    .with_help_namespace(NAMESPACE)?;
    Artisan::command_with(
        "ai:gateway:billing:adjust {file : 费用调整 JSON 文件} {--actor= : 审计操作者}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let gateway = command_gateway()?;
                let store = feature_store(&gateway, StorageFeature::Reconciliation)?;
                let path = required(input, "file")?;
                let actor = argument(input, "actor")
                    .filter(|actor| !actor.is_empty())
                    .ok_or_else(|| {
                        ConsoleError::new(localized_error(
                            "billing_actor_required",
                            "请用 --actor 指定审计操作者",
                        ))
                    })?;
                let file = std::fs::File::open(path).map_err(|_| {
                    ConsoleError::new(localized_error("billing_input_unreadable", "无法读取文件"))
                })?;
                let adjustment =
                    serde_json::from_reader(std::io::BufReader::new(file)).map_err(|_| {
                        ConsoleError::new(localized_error(
                            "billing_input_invalid",
                            "文件需要包含此命令支持的有效 JSON 数据",
                        ))
                    })?;
                let result = store
                    .apply_adjustment(adjustment, actor.into())
                    .await
                    .map_err(crate::billing::adjustments::console_error)?;
                write_json(output, json!(result))?;
                Ok(0)
            })
        }),
    )?
    .with_help_namespace(NAMESPACE)?;
    Artisan::command_with(
        "ai:gateway:billing:report {id : 导入返回的供应商账单 ID}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let gateway = command_gateway()?;
                let store = feature_store(&gateway, StorageFeature::Reconciliation)?;
                let id = argument(input, "id")
                    .filter(|id| id.len() == 64 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
                    .ok_or_else(|| {
                        ConsoleError::new(localized_error(
                            "billing_report_id_invalid",
                            "供应商账单 ID 必须为 64 位十六进制值",
                        ))
                    })?;
                let report = store
                    .cost_report(id.to_ascii_lowercase())
                    .await
                    .map_err(|_| {
                        ConsoleError::new(localized_error(
                            "billing_report_unreadable",
                            "无法读取供应商账单记录",
                        ))
                    })?
                    .ok_or_else(|| {
                        ConsoleError::new(localized_error(
                            "billing_report_not_found",
                            "未找到供应商账单记录",
                        ))
                    })?;
                write_json(output, json!(report))?;
                Ok(0)
            })
        }),
    )?
    .with_help_namespace(NAMESPACE)?;
    Artisan::command_with(
        "ai:gateway:billing:period {start : 账期起始 Unix 秒} {end : 账期结束 Unix 秒}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let start = required(input, "start")?
                    .parse::<i64>()
                    .ok()
                    .filter(|time| *time >= 0)
                    .ok_or_else(|| {
                        ConsoleError::new(localized_error(
                            "billing_start_invalid",
                            "账期起始时间须为非负 Unix 秒",
                        ))
                    })?;
                let end = required(input, "end")?
                    .parse::<i64>()
                    .ok()
                    .filter(|time| *time > start)
                    .ok_or_else(|| {
                        ConsoleError::new(localized_error(
                            "billing_end_invalid",
                            "账期结束时间须晚于起始时间",
                        ))
                    })?;
                let gateway = command_gateway()?;
                let store = feature_store(&gateway, StorageFeature::Billing)?;
                let totals = store.billing_period(start, end).await.map_err(|_| {
                    ConsoleError::new(localized_error(
                        "billing_period_total_failed",
                        "无法计算账期合计",
                    ))
                })?;
                write_json(output, json!({"start":start,"end":end,"totals":totals}))?;
                Ok(0)
            })
        }),
    )?
    .with_help_namespace(NAMESPACE)?;
    Artisan::command_with(
        "ai:gateway:budget:show {group : 分组或连接名称} {--account : 按上游连接查询}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let gateway = command_gateway()?;
                let scope = budget_scope(input)?;
                let budget = match scope {
                    BudgetScope::Group(group) => gateway.group_budget(group),
                    BudgetScope::Account(account) => gateway.account_budget(account),
                }
                .ok_or_else(|| {
                    ConsoleError::new(localized_error(
                        "budget_not_configured",
                        "此分组或连接未配置货币预算",
                    ))
                })?;
                let store = feature_store(&gateway, StorageFeature::Budgets)?;
                let balance = store.budget_balance(scope, budget).await.map_err(|_| {
                    ConsoleError::new(localized_error(
                        "budget_balance_failed",
                        "无法读取网关预算余额",
                    ))
                })?;
                write_json(output, json!(balance))?;
                Ok(0)
            })
        }),
    )?
    .with_help_namespace(NAMESPACE)?;
    Artisan::command_with(
        "ai:gateway:budget:reconcile {attempt-id : 用量尝试 ID} {--direction= : cost 或 receivable} {--reference= : 核对凭据编号} {--actor= : 审计操作者}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let gateway = command_gateway()?;
                let store = feature_store(&gateway, StorageFeature::Budgets)?;
                feature_store(&gateway, StorageFeature::Reconciliation)?;
                let id = required(input, "attempt-id")?.to_ascii_uppercase();
                identifier(&id).map_err(|_| ConsoleError::new(localized_error("budget_attempt_id_invalid", "用量尝试 ID 无效")))?;
                let direction = match argument(input, "direction") {
                    Some("cost") => Direction::Cost,
                    Some("receivable") => Direction::Receivable,
                    _ => return Err(ConsoleError::new(localized_error("budget_direction_invalid", "请用 --direction 指定费用方向"))),
                };
                let reference = required(input, "reference")?.to_owned();
                let actor = required(input, "actor")?.to_owned();
                let result = store
                    .reconcile_budget(id, direction, reference, actor)
                    .await
                    .map_err(crate::budget::settlements::console_error)?;
                write_json(output, json!(result))?;
                Ok(0)
            })
        }),
    )?.with_help_namespace(NAMESPACE)?;
    Artisan::command_with(
        "ai:gateway:budget:recover {group : 分组或连接名称} {--account : 按上游连接恢复} {--after= : 最短等待秒数，默认 300} {--limit= : 最多处理条数，默认 50}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let gateway = command_gateway()?;
                let scope = budget_scope(input)?;
                let store = feature_store(&gateway, StorageFeature::Budgets)?;
                let age = positive(input, "after")?.unwrap_or(300);
                let limit = bounded_limit(input, 50, 100)?;
                let released = store
                    .recover_budget(scope, age, limit as u64)
                    .await
                    .map_err(|_| ConsoleError::new(localized_error("budget_recover_failed", "无法恢复网关预算预占")))?;
                write_json(output, json!({"released": released}))?;
                Ok(0)
            })
        }),
    )?.with_help_namespace(NAMESPACE)?;
    Artisan::command_with(
        "ai:gateway:poll:dispatch {--limit= : 每种资源最多派发的轮询数量，默认 50}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let gateway = command_gateway()?;
                usage_store(&gateway)?;
                let limit = bounded_limit(input, 50, 100)?;
                let dispatched = crate::poll_queue::dispatch(
                    &gateway,
                    limit as u64,
                    crate::poll_queue::Resource::ALL,
                )
                .await
                .map_err(|_| ConsoleError::new("无法派发网关资源轮询"))?;
                write_json(output, json!({"dispatched":dispatched}))?;
                Ok(0)
            })
        }),
    )?
    .with_help_namespace(NAMESPACE)?;
    Artisan::command_with(
        "ai:gateway:responses:recover {--limit= : 最多查询条数，默认 50}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let gateway = command_gateway()?;
                let limit = bounded_limit(input, 50, 100)?;
                let dispatched = crate::poll_queue::dispatch(
                    &gateway,
                    limit as u64,
                    &[crate::poll_queue::Resource::Responses],
                )
                .await
                .map_err(|_| {
                    ConsoleError::new(localized_error(
                        "responses_recover_failed",
                        "无法恢复后台响应",
                    ))
                })?;
                write_json(output, json!({"dispatched":dispatched}))?;
                Ok(0)
            })
        }),
    )?
    .with_help_namespace(NAMESPACE)?;
    Artisan::command_with(
        "ai:gateway:videos:recover {--limit= : 最多查询条数，默认 50} {--ark : 恢复方舟视频任务}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let gateway = command_gateway()?;
                let limit = bounded_limit(input, 50, 100)?;
                let dispatched = if input.option("ark") == Some(Value::Bool(true)) {
                    feature_store(&gateway, StorageFeature::ArkVideos)?;
                    crate::poll_queue::dispatch(
                        &gateway,
                        limit as u64,
                        &[crate::poll_queue::Resource::ArkVideo],
                    )
                    .await
                } else {
                    feature_store(&gateway, StorageFeature::XaiVideos)?;
                    crate::poll_queue::dispatch(
                        &gateway,
                        limit as u64,
                        &[crate::poll_queue::Resource::XaiVideo],
                    )
                    .await
                }
                .map_err(|_| {
                    ConsoleError::new(localized_error("videos_recover_failed", "无法恢复视频任务"))
                })?;
                write_json(output, json!({"dispatched":dispatched}))?;
                Ok(0)
            })
        }),
    )?
    .with_help_namespace(NAMESPACE)?;
    Artisan::command_with(
        "ai:gateway:images:dispatch {--limit= : 最多重新派发任务数，默认 10}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let gateway = command_gateway()?;
                feature_store(&gateway, StorageFeature::ImageTasks)?;
                let limit = bounded_limit(input, 10, 100)?;
                let dispatched = crate::protocol::image_tasks::dispatch(&gateway, limit as u64)
                    .await
                    .map_err(|_| {
                        ConsoleError::new(localized_error(
                            "image_tasks_dispatch_failed",
                            "无法派发异步图片任务",
                        ))
                    })?;
                write_json(output, json!({"dispatched":dispatched}))?;
                Ok(0)
            })
        }),
    )?
    .with_help_namespace(NAMESPACE)?;
    Artisan::command_with(
        "ai:gateway:images:prune {--limit= : 最多清理任务数，默认 50}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let gateway = command_gateway()?;
                feature_store(&gateway, StorageFeature::ImageTasks)?;
                let limit = bounded_limit(input, 50, 100)?;
                let (removed, failed) = crate::protocol::image_tasks::prune(&gateway, limit as u64)
                    .await
                    .map_err(|_| {
                        ConsoleError::new(localized_error(
                            "image_tasks_prune_failed",
                            "无法清理过期图片任务",
                        ))
                    })?;
                write_json(output, json!({"removed":removed, "failed":failed}))?;
                Ok(i32::from(failed != 0))
            })
        }),
    )?
    .with_help_namespace(NAMESPACE)?;
    Artisan::command_with(
        "ai:gateway:images:recover {--limit= : 最多恢复任务数，默认 50}",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let gateway = command_gateway()?;
                feature_store(&gateway, StorageFeature::ImageTasks)?;
                let limit = bounded_limit(input, 50, 100)?;
                let recovered = crate::protocol::image_tasks::recover(&gateway, limit as u64)
                    .await
                    .map_err(|_| {
                        ConsoleError::new(localized_error(
                            "image_tasks_recover_failed",
                            "无法恢复中断图片任务",
                        ))
                    })?;
                write_json(output, json!({"recovered":recovered}))?;
                Ok(0)
            })
        }),
    )?
    .with_help_namespace(NAMESPACE)?;
    Ok(())
}

fn budget_scope(input: &Input) -> Result<BudgetScope<'_>, ConsoleError> {
    let name = required(input, "group")?;
    Ok(if input.matches().get_flag("account") {
        BudgetScope::Account(name)
    } else {
        BudgetScope::Group(name)
    })
}

#[derive(Clone, Copy)]
enum Kind {
    Create,
    Rotate,
    Revoke,
    List,
}

struct KeyCommand {
    kind: Kind,
    definition: CommandDefinition,
}

impl Command for KeyCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.definition
    }

    fn handle<'a>(
        &'a self,
        _: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let gateway = command_gateway()?;
            let store = gateway.managed_keys.as_ref().ok_or_else(|| {
                ConsoleError::new(localized_error(
                    "managed_keys_disabled",
                    "未启用数据库托管 Key",
                ))
            })?;
            let result = match self.kind {
                Kind::Create => {
                    let name = required(input, "name")?;
                    let group = required(input, "group")?;
                    if name.trim().is_empty()
                        || name.chars().count() > 128
                        || name.chars().any(char::is_control)
                    {
                        return Err(ConsoleError::new(localized_error(
                            "key_name_invalid",
                            "Key 名称无效",
                        )));
                    }
                    if !gateway.has_group(group) {
                        return Err(ConsoleError::new(localized_error(
                            "key_group_missing",
                            "网关分组未配置",
                        )));
                    }
                    let created_at = now();
                    let expires_at = positive(input, "expires-in")?
                        .map(|ttl| {
                            created_at.checked_add(ttl).ok_or_else(|| {
                                ConsoleError::new(localized_error(
                                    "key_expiry_too_long",
                                    "Key 有效期过长",
                                ))
                            })
                        })
                        .transpose()?;
                    let key = KeyRecord {
                        id: Str::ulid().to_string(),
                        name: name.into(),
                        group: group.into(),
                        requests_per_minute: positive(input, "requests-per-minute")?,
                        created_at,
                        updated_at: created_at,
                        expires_at,
                        revoked_at: None,
                    };
                    let token = credential()?;
                    store.create(&key, &token).await.map_err(storage_error)?;
                    json!({"id":key.id,"token":token})
                }
                Kind::Rotate => {
                    let id = identifier(required(input, "id")?)?;
                    let token = credential()?;
                    if !store.rotate(id, &token).await.map_err(storage_error)? {
                        return Err(ConsoleError::new(localized_error(
                            "key_rotate_conflict",
                            "Key 已失效，或其状态已更新",
                        )));
                    }
                    json!({"id":id,"token":token})
                }
                Kind::Revoke => {
                    let id = identifier(required(input, "id")?)?;
                    if !store.revoke(id).await.map_err(storage_error)? {
                        return Err(ConsoleError::new(localized_error(
                            "key_revoke_missing",
                            "Key 不存在或已撤销",
                        )));
                    }
                    json!({"id":id,"revoked":true})
                }
                Kind::List => {
                    let before = argument(input, "before").map(identifier).transpose()?;
                    let limit = bounded_limit(input, 50, 100)?;
                    let keys = store
                        .list(before, limit as u64)
                        .await
                        .map_err(storage_error)?;
                    let next = keys
                        .last()
                        .filter(|_| keys.len() == limit as usize)
                        .map(|key| &key.id);
                    json!({"keys":keys,"next":next})
                }
            };
            write_json(output, result)?;
            Ok(0)
        })
    }
}

fn credential() -> Result<String, ConsoleError> {
    let uuid = || {
        Str::uuid().map_err(|_| {
            ConsoleError::new(localized_error(
                "managed_key_generation_failed",
                "无法生成网关凭证",
            ))
        })
    };
    Ok(format!("{PREFIX}{}{}", uuid()?.simple(), uuid()?.simple()))
}

fn argument<'a>(input: &'a Input, name: &str) -> Option<&'a str> {
    input.matches().get_one::<String>(name).map(String::as_str)
}

fn required<'a>(input: &'a Input, name: &str) -> Result<&'a str, ConsoleError> {
    argument(input, name).ok_or_else(|| {
        ConsoleError::new(error_with(
            "argument_required",
            &[("name".into(), name.into())].into(),
            &format!("缺少参数 {name}"),
        ))
    })
}

fn positive(input: &Input, name: &str) -> Result<Option<i64>, ConsoleError> {
    argument(input, name)
        .map(|value| {
            value
                .parse::<i64>()
                .ok()
                .filter(|number| *number > 0)
                .ok_or_else(|| {
                    ConsoleError::new(error_with(
                        "option_positive_integer",
                        &[("name".into(), name.into())].into(),
                        &format!("选项 --{name} 必须为正整数"),
                    ))
                })
        })
        .transpose()
}

fn bounded_limit(input: &Input, default: i64, maximum: i64) -> Result<i64, ConsoleError> {
    let limit = positive(input, "limit")?.unwrap_or(default);
    if limit > maximum {
        return Err(ConsoleError::new(error_with(
            "limit_exceeded",
            &[("maximum".into(), maximum.to_string())].into(),
            &format!("选项 --limit 不能超过 {maximum}"),
        )));
    }
    Ok(limit)
}

fn identifier(id: &str) -> Result<&str, ConsoleError> {
    let digits = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    if id.len() == 26 && id.bytes().all(|byte| digits.contains(&byte)) {
        Ok(id)
    } else {
        Err(ConsoleError::new(localized_error(
            "key_id_invalid",
            "Key ID 无效",
        )))
    }
}

fn command_gateway() -> Result<Arc<Gateway>, ConsoleError> {
    Gateway::get_facade_root()
        .map_err(|_| ConsoleError::new(localized_error("gateway_disabled", "请启用 AI 网关")))
}

fn feature_store(gateway: &Gateway, feature: StorageFeature) -> Result<&UsageStore, ConsoleError> {
    gateway.store_for(feature).ok_or_else(|| {
        ConsoleError::new(localized_error(
            "storage_feature_disabled",
            "当前部署未启用此网关存储功能",
        ))
    })
}

fn usage_store(gateway: &Gateway) -> Result<&UsageStore, ConsoleError> {
    gateway.usage_store.as_ref().ok_or_else(|| {
        ConsoleError::new(localized_error(
            "usage_recording_disabled",
            "未启用网关用量记录",
        ))
    })
}

fn storage_error(_: openrust::database::DatabaseError) -> ConsoleError {
    ConsoleError::new(localized_error(
        "key_storage_failed",
        "无法访问网关 Key 存储，请检查迁移和数据库连接",
    ))
}

fn write_json(output: &mut Output, value: Value) -> Result<(), ConsoleError> {
    output
        .as_output()
        .writeln(&value.to_string(), OutputOptions::default())?;
    Ok(())
}
