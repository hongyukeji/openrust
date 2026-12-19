use clap::{Arg, ArgAction, ArgMatches, Command as Syntax, value_parser};
use jiff::{SignedDuration, Timestamp};

use super::{ErasedStore, Manager, RunId, RunInfo, Status, cancel, store::Filter};
use crate::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output,
    },
    foundation::Application,
};

enum Action {
    List,
    Show,
    Cancel,
    Retry,
    Recover,
    Prune,
}

struct WorkflowCommand(CommandDefinition, Action);

impl Command for WorkflowCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        app: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let store = app
                .make::<Manager>()
                .await
                .map_err(error)?
                .store()
                .map_err(error)?;
            let args = input.matches();
            match self.1 {
                Action::List => list(&*store, input, output).await,
                Action::Show => show(&*store, input, output).await,
                Action::Cancel => cancel_runs(&*store, input, output).await,
                Action::Retry => retry_runs(&*store, args, output).await,
                Action::Recover => recover(&*store, args, output).await,
                Action::Prune => {
                    let hours = *args.get_one::<u32>("hours").expect("默认保留时间");
                    let cutoff = crate::time::clock_timestamp()
                        .checked_sub(SignedDuration::from_hours(i64::from(hours)))
                        .unwrap_or(Timestamp::MIN);
                    let deleted = store.prune(cutoff).await.map_err(error)?;
                    output.info(&format!("已清理 {deleted} 个工作流运行。"));
                    Ok(0)
                }
            }
        })
    }
}

async fn recover(
    store: &dyn ErasedStore,
    args: &ArgMatches,
    output: &mut Output,
) -> Result<i32, ConsoleError> {
    let now = crate::time::clock_timestamp();
    let dry_run = args.get_flag("dry-run");
    let json = args.get_flag("json");
    let limit = args
        .get_one::<u32>("limit")
        .map_or(usize::MAX, |n| *n as usize);
    let mut cursor = args.get_one::<RunId>("after").copied();
    let mut scanned = 0usize;
    let mut scheduled = 0usize;
    let mut failures = Vec::new();
    let mut preview = Vec::new();
    let next = loop {
        let size = (limit - scanned).min(200);
        let mut page = store
            .overdue_page(now, cursor, size + 1)
            .await
            .map_err(error)?;
        let more = page.len() > size;
        page.truncate(size);
        for run in page {
            if cursor.is_some_and(|id| run.id <= id) {
                return Err(ConsoleError::new("工作流恢复游标未向前推进。"));
            }
            cursor = Some(run.id);
            scanned += 1;
            if dry_run {
                if json {
                    preview.push(run.id);
                } else {
                    output.info(&format!("待唤醒 {}", run.id));
                }
                continue;
            }
            // 到期任务保留扫描时的排期；通知和失联租约仍立即恢复。
            let deadline = run
                .wake_at
                .filter(|at| matches!(run.status, Status::Pending | Status::Waiting) && *at <= now);
            match super::advance::schedule(
                run.id,
                &run.workflow,
                &run.connection,
                &run.queue,
                deadline,
            )
            .await
            {
                Ok(()) => scheduled += 1,
                Err(cause) => {
                    tracing::error!(run_id = %run.id, error = %cause, "工作流恢复派发失败");
                    if !json {
                        output.error(&format!("工作流运行 {} 唤醒失败。", run.id));
                    }
                    failures.push(run.id);
                }
            }
        }
        if !more {
            break None;
        }
        if scanned == limit {
            break cursor;
        }
    };
    if json {
        output.stdout.push_str(
            &serde_json::json!({
                "dry_run": dry_run, "scanned": scanned, "scheduled": scheduled,
                "failed_ids": failures, "preview_ids": preview, "next_cursor": next,
            })
            .to_string(),
        );
        output.stdout.push('\n');
    } else {
        if dry_run {
            output.info(&format!("预演：{scanned} 个逾期工作流运行。"));
        } else {
            output.info(&format!("已唤醒 {scheduled} 个逾期工作流运行。"));
        }
        if let Some(id) = next {
            output.info(&format!("继续扫描：--after={id}"));
        }
    }
    Ok(i32::from(!failures.is_empty()))
}

async fn retry_runs(
    store: &dyn ErasedStore,
    args: &ArgMatches,
    output: &mut Output,
) -> Result<i32, ConsoleError> {
    let dry_run = args.get_flag("dry-run");
    let json = args.get_flag("json");
    let mut seen = std::collections::BTreeSet::new();
    let mut accepted = Vec::new();
    let mut rejected = Vec::new();
    let mut pending = Vec::new();
    let mut invalid = 0usize;
    for given in args.get_many::<String>("ids").expect("必填运行 ID") {
        let Ok(id) = given.parse::<RunId>() else {
            invalid += 1;
            if !json {
                output.error("工作流运行 ID 无效。");
            }
            continue;
        };
        if !seen.insert(id) {
            continue;
        }
        let Some(run) = store.find(id).await.map_err(error)? else {
            if !json {
                output.error(&format!("未找到工作流运行 {id}。"));
            }
            rejected.push(id);
            continue;
        };
        let retry_at = crate::time::clock_timestamp();
        let eligible = if dry_run {
            run.status == Status::Failed && !run.purge
        } else {
            store.retry(id, retry_at).await.map_err(error)?
        };
        if !eligible {
            if !json {
                output.error(&format!("工作流运行 {id} 尚未失败或数据已清除。"));
            }
            rejected.push(id);
            continue;
        }
        if dry_run {
            if !json {
                output.info(&format!("待重试工作流运行 {id}。"));
            }
        } else if let Err(cause) = super::advance::schedule(
            run.id,
            &run.workflow,
            &run.connection,
            &run.queue,
            Some(retry_at),
        )
        .await
        {
            tracing::error!(run_id = %id, error = %cause, "工作流重试派发失败");
            if !json {
                output.error(&format!(
                    "工作流运行 {id} 已待执行，派发失败，请使用 workflow:recover。"
                ));
            }
            pending.push(id);
            continue;
        } else if !json {
            output.info(&format!("已重试工作流运行 {id}。"));
        }
        accepted.push(id);
    }
    if json {
        output.stdout.push_str(
            &serde_json::json!({
                "dry_run":dry_run, "accepted_ids":accepted, "rejected_ids":rejected,
                "pending_ids":pending, "invalid_count":invalid,
            })
            .to_string(),
        );
        output.stdout.push('\n');
    }
    Ok(i32::from(
        invalid != 0 || !pending.is_empty() || !rejected.is_empty(),
    ))
}

fn error(error: impl std::fmt::Display) -> ConsoleError {
    ConsoleError::new(error.to_string())
}

fn filter(args: &ArgMatches) -> Result<Filter, ConsoleError> {
    let mut filter = Filter::new(*args.get_one::<usize>("limit").expect("默认数量"));
    filter.status = args.get_one::<Status>("status").copied();
    filter.workflow = args.get_one::<String>("name").cloned();
    if let Some(attributes) = args.get_many::<(String, String)>("attribute") {
        for (name, value) in attributes {
            if filter
                .attributes
                .insert(name.clone(), value.clone())
                .is_some_and(|old| old != *value)
            {
                return Err(ConsoleError::new("同一工作流属性不能指定不同的筛选值。"));
            }
        }
    }
    Ok(filter)
}

fn has_filter(filter: &Filter) -> bool {
    filter.status.is_some() || filter.workflow.is_some() || !filter.attributes.is_empty()
}

async fn list(
    store: &dyn ErasedStore,
    input: &Input,
    output: &mut Output,
) -> Result<i32, ConsoleError> {
    let args = input.matches();
    let runs = store.list(filter(args)?).await.map_err(error)?;
    if args.get_flag("json") {
        let records: Vec<_> = runs
            .iter()
            .map(|run| {
                serde_json::json!({
                    "id": run.id, "workflow": run.workflow, "status": run.status,
                    "attributes": run.attributes, "created_at": run.created_at,
                    "wake_at": run.wake_at.filter(|_| !run.status.has_ended()),
                    "finished_at": run.finished_at,
                })
            })
            .collect();
        output
            .stdout
            .push_str(&serde_json::to_string(&records).map_err(error)?);
        output.stdout.push('\n');
    } else if runs.is_empty() {
        output.info("未找到工作流运行。");
    } else {
        input.io(output).table(
            ["ID", "工作流", "状态", "启动时间"],
            runs.iter().map(|run| {
                [
                    run.id.to_string(),
                    run.workflow.clone(),
                    run.status.to_string(),
                    run.created_at.to_string(),
                ]
            }),
        );
    }
    Ok(0)
}

async fn show(
    store: &dyn ErasedStore,
    input: &Input,
    output: &mut Output,
) -> Result<i32, ConsoleError> {
    let args = input.matches();
    let given = args.get_one::<String>("id").expect("必填运行 ID");
    let run = match given.parse::<RunId>() {
        Ok(id) => store.find(id).await.map_err(error)?,
        Err(_) => None,
    };
    let Some(run) = run else {
        output.error(&format!("未找到工作流运行 {given}。"));
        return Ok(1);
    };
    let entries = store.entries(run.id).await.map_err(error)?;
    if args.get_flag("json") {
        output
            .stdout
            .push_str(&serde_json::to_string(&RunInfo::new(run, entries)).map_err(error)?);
        output.stdout.push('\n');
    } else {
        let run_input = if run.purge && run.status.has_ended() {
            "<数据已清除>"
        } else {
            &run.input
        };
        output.stdout.push_str(&format!(
            "运行 {}\n工作流 {}\n状态 {}\n队列 {}:{}\n输入 {}\n启动 {}\n",
            run.id, run.workflow, run.status, run.connection, run.queue, run_input, run.created_at
        ));
        for (name, value) in &run.attributes {
            output.stdout.push_str(&format!("属性 {name}={value}\n"));
        }
        if let Some(finished_at) = run.finished_at {
            output.stdout.push_str(&format!("结束 {finished_at}\n"));
        }
        if let Some(wake_at) = run.wake_at.filter(|_| !run.status.has_ended()) {
            output.stdout.push_str(&format!("唤醒 {wake_at}\n"));
        }
        if let Some(value) = run.output {
            output.stdout.push_str(&format!("输出 {value}\n"));
        }
        if let Some(reason) = run.error {
            output.stdout.push_str(&format!(
                "{} {reason}\n",
                if run.status == Status::Cancelled {
                    "取消理由"
                } else {
                    "错误"
                }
            ));
        }
        if !entries.is_empty() {
            input.io(output).table(
                ["类型", "名称", "状态", "尝试次数", "错误"],
                entries.iter().map(|entry| {
                    [
                        entry.kind.as_str().into(),
                        entry.name.clone(),
                        entry.status.as_str().into(),
                        entry.tries.to_string(),
                        entry.error.clone().unwrap_or_default(),
                    ]
                }),
            );
        }
    }
    Ok(0)
}

async fn cancel_runs(
    store: &dyn ErasedStore,
    input: &Input,
    output: &mut Output,
) -> Result<i32, ConsoleError> {
    let args = input.matches();
    let selection = filter(args)?;
    let selected = has_filter(&selection);
    let mut failed = false;
    let ids = if let Some(given) = args.get_many::<String>("ids") {
        if selected {
            output.error("请使用运行 ID 或筛选条件之一。");
            return Ok(1);
        }
        let mut ids = Vec::new();
        for given in given {
            match given.parse::<RunId>() {
                Ok(id) => ids.push(id),
                Err(_) => {
                    output.error(&format!("未找到工作流运行 {given}。"));
                    failed = true;
                }
            }
        }
        ids
    } else {
        if !selected || selection.status.is_some_and(Status::has_ended) {
            output.error("请选择未结束的运行，或提供运行 ID。");
            return Ok(1);
        }
        let unfinished = [Status::Pending, Status::Running, Status::Waiting];
        let statuses = selection.status.as_slice();
        let statuses = if statuses.is_empty() {
            &unfinished
        } else {
            statuses
        };
        let mut ids = Vec::new();
        for &status in statuses {
            let runs = store
                .list(Filter {
                    status: Some(status),
                    ..selection.clone()
                })
                .await
                .map_err(error)?;
            ids.extend(runs.into_iter().map(|run| run.id));
        }
        ids.sort_unstable_by_key(|id| std::cmp::Reverse(*id));
        ids.dedup();
        ids.truncate(selection.limit);
        if ids.is_empty() {
            output.info("未找到未结束的工作流运行。");
            return Ok(0);
        }
        if !args.get_flag("force")
            && !input
                .io(output)
                .confirm_with(&format!("取消 {} 个工作流运行？", ids.len()), false)
                .await?
        {
            output.info("命令已取消。");
            return Ok(1);
        }
        ids
    };
    let reason = args.get_one::<String>("reason");
    for id in ids {
        let mut pending = cancel(id);
        if selected {
            pending = pending.matching(selection.clone());
        }
        if let Some(reason) = reason {
            pending = pending.reason(reason);
        }
        if pending.await.map_err(error)? {
            output.info(&format!("已取消工作流运行 {id}。"));
        } else {
            output.error(&format!(
                "工作流运行 {id} 不存在、已结束或不再符合筛选条件。"
            ));
            failed = true;
        }
    }
    Ok(i32::from(failed))
}

fn parse_status(value: &str) -> Result<Status, String> {
    Status::from_name(value).ok_or_else(|| "未知工作流状态".into())
}

fn parse_attribute(value: &str) -> Result<(String, String), String> {
    value
        .split_once('=')
        .map(|(name, value)| (name.into(), value.into()))
        .ok_or_else(|| "属性格式必须为 NAME=VALUE".into())
}

fn select(syntax: Syntax) -> Syntax {
    syntax
        .arg(
            Arg::new("status")
                .long("status")
                .value_name("STATUS")
                .value_parser(parse_status),
        )
        .arg(Arg::new("name").long("name").value_name("NAME"))
        .arg(
            Arg::new("attribute")
                .long("attribute")
                .value_name("NAME=VALUE")
                .value_parser(parse_attribute)
                .action(ArgAction::Append),
        )
        .arg(
            Arg::new("limit")
                .long("limit")
                .value_name("COUNT")
                .default_value("50")
                .value_parser(value_parser!(usize)),
        )
}

pub(crate) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    for (syntax, action) in [
        (
            select(Syntax::new("workflow:list").about("列出工作流运行"))
                .arg(Arg::new("json").long("json").action(ArgAction::SetTrue)),
            Action::List,
        ),
        (
            Syntax::new("workflow:show")
                .about("显示工作流运行及步骤")
                .arg(Arg::new("id").required(true))
                .arg(Arg::new("json").long("json").action(ArgAction::SetTrue)),
            Action::Show,
        ),
        (
            select(Syntax::new("workflow:cancel").about("取消工作流运行"))
                .arg(Arg::new("ids").num_args(1..))
                .arg(Arg::new("reason").long("reason"))
                .arg(Arg::new("force").long("force").action(ArgAction::SetTrue)),
            Action::Cancel,
        ),
        (
            Syntax::new("workflow:prune")
                .about("清理已结束的历史工作流运行")
                .arg(
                    Arg::new("hours")
                        .long("hours")
                        .default_value("24")
                        .value_parser(value_parser!(u32)),
                ),
            Action::Prune,
        ),
        (
            Syntax::new("workflow:retry")
                .about("重试失败的工作流运行")
                .arg(
                    Arg::new("dry-run")
                        .long("dry-run")
                        .action(ArgAction::SetTrue)
                        .help("仅检查运行状态，不清理日志或派发"),
                )
                .arg(Arg::new("json").long("json").action(ArgAction::SetTrue))
                .arg(Arg::new("ids").required(true).num_args(1..)),
            Action::Retry,
        ),
        (
            Syntax::new("workflow:recover")
                .about("唤醒逾期工作流运行")
                .arg(
                    Arg::new("limit")
                        .long("limit")
                        .value_parser(value_parser!(u32).range(1..=10000))
                        .help("本次最多扫描的运行数"),
                )
                .arg(
                    Arg::new("after")
                        .long("after")
                        .value_parser(value_parser!(RunId))
                        .help("从指定运行 ID 之后继续扫描"),
                )
                .arg(
                    Arg::new("dry-run")
                        .long("dry-run")
                        .action(ArgAction::SetTrue)
                        .help("只列出候选运行，不派发任务"),
                )
                .arg(Arg::new("json").long("json").action(ArgAction::SetTrue)),
            Action::Recover,
        ),
    ] {
        artisan.add_command(Box::new(WorkflowCommand(
            CommandDefinition::new(syntax),
            action,
        )))?;
    }
    Ok(())
}
