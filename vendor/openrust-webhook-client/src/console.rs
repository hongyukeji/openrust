use crate::{DatabaseWebhookStore, jobs::QueuedWebhookJob, models::WebhookCall};
use clap::{Arg, ArgAction, Command as Syntax, value_parser};
use openrust::{
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    database::DatabaseManager,
    foundation::Application,
    queue::QueueManager,
    support::facades::Artisan,
};

pub(crate) fn register() -> Result<(), ConsoleError> {
    let syntax = Syntax::new("webhook-client:prune")
        .about("清理当前范围内的过期 Webhook 记录、查单提示或附件暂存对象")
        .arg(Arg::new("scope").long("scope").required(true))
        .arg(Arg::new("database").long("database"))
        .arg(
            Arg::new("limit")
                .long("limit")
                .default_value("100")
                .value_parser(value_parser!(u32).range(1..=500)),
        )
        .arg(
            Arg::new("verification-audit")
                .long("verification-audit")
                .action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("attachment-staging")
                .long("attachment-staging")
                .conflicts_with("verification-audit")
                .action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("lookup-hints")
                .long("lookup-hints")
                .conflicts_with_all(["verification-audit", "attachment-staging"])
                .action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("pretend")
                .long("pretend")
                .action(ArgAction::SetTrue),
        );
    Artisan::add(Box::new(Prune(CommandDefinition::new(syntax))))?;
    let recover = Syntax::new("webhook-client:recover")
        .about("派发当前范围内待恢复的 Webhook 处理任务或收尾过期查单提示")
        .arg(
            Arg::new("lookup-hints")
                .long("lookup-hints")
                .conflicts_with("backlog")
                .help("标记已过期的待处理和失联提示，不重新派发")
                .action(ArgAction::SetTrue),
        )
        .arg(Arg::new("scope").long("scope").required(true))
        .arg(Arg::new("database").long("database"))
        .arg(
            Arg::new("limit")
                .long("limit")
                .default_value("100")
                .value_parser(value_parser!(u32).range(1..=500)),
        )
        .arg(
            Arg::new("pretend")
                .long("pretend")
                .action(ArgAction::SetTrue),
        );
    let recover = recover.arg(
        Arg::new("backlog")
            .long("backlog")
            .requires("pretend")
            .help("返回可补派数量和最早就绪时间的 JSON 预览")
            .action(ArgAction::SetTrue),
    );
    Artisan::add(Box::new(Recover(CommandDefinition::new(recover))))?;
    let inspect = Syntax::new("webhook-client:inspect")
        .about("查询指定范围内的脱敏接收状态、查单提示或处理尝试")
        .arg(
            Arg::new("lookup-hint")
                .long("lookup-hint")
                .conflicts_with("attempts")
                .help("按提示 ID 查询状态与收尾条件")
                .action(ArgAction::SetTrue),
        )
        .arg(Arg::new("id").required(true))
        .arg(Arg::new("scope").long("scope").required(true))
        .arg(Arg::new("database").long("database"))
        .arg(
            Arg::new("attempts")
                .long("attempts")
                .action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("after")
                .long("after")
                .requires("attempts")
                .value_parser(value_parser!(u64)),
        )
        .arg(
            Arg::new("limit")
                .long("limit")
                .requires("attempts")
                .value_parser(value_parser!(u32).range(1..=100)),
        );
    Artisan::add(Box::new(Inspect(CommandDefinition::new(inspect))))?;
    let exhausted = Syntax::new("webhook-client:exhausted")
        .about("列出当前范围内已耗尽自动派发预算的接收记录")
        .arg(Arg::new("scope").long("scope").required(true))
        .arg(Arg::new("database").long("database"))
        .arg(
            Arg::new("limit")
                .long("limit")
                .default_value("100")
                .value_parser(value_parser!(u32).range(1..=500)),
        );
    Artisan::add(Box::new(Exhausted(CommandDefinition::new(exhausted))))?;
    let replay = Syntax::new("webhook-client:replay")
        .about("申请一个受应用授权的接收重放代次")
        .arg(Arg::new("id").required(true))
        .arg(Arg::new("scope").long("scope").required(true))
        .arg(Arg::new("database").long("database"))
        .arg(Arg::new("actor").long("actor").required(true))
        .arg(Arg::new("reason").long("reason").required(true));
    Artisan::add(Box::new(Replay(CommandDefinition::new(replay))))
}

struct Prune(CommandDefinition);

impl Command for Prune {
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
            let matches = input.matches();
            let staging = matches.get_flag("attachment-staging");
            let lookup_hints = matches.get_flag("lookup-hints");
            let days = if staging || lookup_hints {
                Some(0)
            } else {
                crate::retention::retention_days()?
            };
            let Some(days) = days else {
                output.info("Webhook 接收记录保留期清理已停用");
                return Ok(0);
            };
            let scope = matches.get_one::<String>("scope").expect("必填范围");
            let connection = matches.get_one::<String>("database").map(String::as_str);
            let limit = *matches.get_one::<u32>("limit").expect("默认批次上限");
            let manager = app
                .make::<DatabaseManager>()
                .await
                .map_err(ConsoleError::from_source)?;
            let connection = manager
                .connection(connection)
                .map_err(ConsoleError::from_source)?;
            let pretend = matches.get_flag("pretend");
            if lookup_hints {
                let rows = crate::hints::prune_expired_hints(connection, scope, limit, pretend)
                    .await
                    .map_err(ConsoleError::from_source)?;
                let action = if pretend { "可清理" } else { "已清理" };
                output.info(&format!("{action} {rows} 条 Webhook 查单提示"));
                return Ok(0);
            }
            if matches.get_flag("verification-audit") {
                let audit = crate::verification::DatabaseVerificationAudit::new(connection, scope)
                    .map_err(ConsoleError::from_source)?;
                let rows = audit
                    .prune(days, limit, pretend)
                    .await
                    .map_err(ConsoleError::from_source)?;
                let action = if pretend { "可清理" } else { "已清理" };
                output.info(&format!("{action} {rows} 条 Webhook 验签判定记录"));
                return Ok(0);
            }
            let store =
                DatabaseWebhookStore::new(connection, scope).map_err(ConsoleError::from_source)?;
            if staging {
                let report = store
                    .prune_attachment_staging(limit, pretend)
                    .await
                    .map_err(ConsoleError::from_source)?;
                if pretend {
                    output.info(&format!("可清理 {} 个 Webhook 附件对象", report.candidates));
                } else {
                    output.info(&format!(
                        "已清理 {} 个 Webhook 附件对象，{} 个待重试",
                        report.removed, report.failed
                    ));
                }
                return Ok(i32::from(report.failed > 0));
            }
            if pretend {
                let ids = WebhookCall::prunable(&store, days, limit)
                    .await
                    .map_err(ConsoleError::from_source)?;
                output.info(&format!("可清理 {} 条 Webhook 接收记录", ids.len()));
                return Ok(0);
            }
            let removed = store
                .prune(days, limit)
                .await
                .map_err(ConsoleError::from_source)?;
            output.info(&format!("已清理 {removed} 条 Webhook 接收记录"));
            Ok(0)
        })
    }
}

struct Recover(CommandDefinition);

impl Command for Recover {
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
            let matches = input.matches();
            let scope = matches.get_one::<String>("scope").expect("必填范围");
            let connection = matches.get_one::<String>("database").map(String::as_str);
            let limit = *matches.get_one::<u32>("limit").expect("默认批次上限");
            let pretend = matches.get_flag("pretend");
            let manager = app
                .make::<DatabaseManager>()
                .await
                .map_err(ConsoleError::from_source)?;
            let connection = manager
                .connection(connection)
                .map_err(ConsoleError::from_source)?;
            if matches.get_flag("lookup-hints") {
                let rows = crate::hints::recover_expired_hints(connection, scope, limit, pretend)
                    .await
                    .map_err(ConsoleError::from_source)?;
                let action = if pretend { "可收尾" } else { "已收尾" };
                output.info(&format!("{action} {rows} 条过期 Webhook 查单提示"));
                return Ok(0);
            }
            let store =
                DatabaseWebhookStore::new(connection, scope).map_err(ConsoleError::from_source)?;
            if matches.get_flag("backlog") {
                let report = store
                    .inspect_dispatch_backlog(limit)
                    .await
                    .map_err(ConsoleError::from_source)?;
                let json = serde_json::to_string(&report).map_err(ConsoleError::from_source)?;
                output
                    .write_raw(&format!("{json}\n"))
                    .map_err(ConsoleError::from_source)?;
                return Ok(0);
            }
            let queue = app
                .make::<QueueManager>()
                .await
                .map_err(ConsoleError::from_source)?;
            let (report, failures) =
                QueuedWebhookJob::recover_with_diagnostics(&store, &queue, limit, pretend)
                    .await
                    .map_err(ConsoleError::from_source)?;
            if pretend {
                output.info(&format!("可派发 {} 条 Webhook 接收记录", report.candidates));
            } else {
                output.info(&format!(
                    "已派发 {} 条 Webhook 接收记录，{} 条待重试",
                    report.dispatched, report.failed
                ));
                if report.failed > 0 {
                    output.info(&format!(
                        "失败阶段：重放授权 {}，路由解码 {}，队列派发 {}",
                        failures.authorization, failures.route, failures.enqueue
                    ));
                }
            }
            Ok(i32::from(report.failed > 0))
        })
    }
}

struct Inspect(CommandDefinition);

impl Command for Inspect {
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
            let store = operations_store(app, input).await?;
            let args = input.matches();
            let id = args.get_one::<String>("id").expect("必填 ID");
            let json = if args.get_flag("lookup-hint") {
                let hint = store
                    .inspect_lookup_hint(id)
                    .await
                    .map_err(ConsoleError::from_source)?;
                serde_json::to_string(&hint)
            } else if args.get_flag("attempts") {
                let after = args.get_one::<u64>("after").copied().unwrap_or(0);
                let limit = args.get_one::<u32>("limit").copied().unwrap_or(50);
                let page = store
                    .inspect_processing_attempts(id, after, limit)
                    .await
                    .map_err(ConsoleError::from_source)?;
                serde_json::to_string(&page)
            } else {
                let receipt = store
                    .inspect_receipt(id)
                    .await
                    .map_err(ConsoleError::from_source)?;
                serde_json::to_string(&receipt)
            }
            .map_err(ConsoleError::from_source)?;
            output
                .write_raw(&format!("{json}\n"))
                .map_err(ConsoleError::from_source)?;
            Ok(0)
        })
    }
}

struct Exhausted(CommandDefinition);

impl Command for Exhausted {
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
            let store = operations_store(app, input).await?;
            let limit = *input
                .matches()
                .get_one::<u32>("limit")
                .expect("默认批次上限");
            let rows = store
                .exhausted_receipts(limit)
                .await
                .map_err(ConsoleError::from_source)?;
            let json = serde_json::to_string(&rows).map_err(ConsoleError::from_source)?;
            output
                .write_raw(&format!("{json}\n"))
                .map_err(ConsoleError::from_source)?;
            Ok(0)
        })
    }
}

struct Replay(CommandDefinition);

impl Command for Replay {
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
            let store = operations_store(app, input).await?;
            let matches = input.matches();
            let id = matches.get_one::<String>("id").expect("必填接收 ID");
            let actor = matches.get_one::<String>("actor").expect("必填操作身份");
            let reason = matches.get_one::<String>("reason").expect("必填操作原因");
            let generation = crate::replay::request(&store, id, actor, reason)
                .await
                .map_err(ConsoleError::from_source)?;
            output.info(&format!("已登记 Webhook 重放代次 {generation}"));
            Ok(0)
        })
    }
}

async fn operations_store(
    app: &Application,
    input: &Input,
) -> Result<DatabaseWebhookStore, ConsoleError> {
    let matches = input.matches();
    let scope = matches.get_one::<String>("scope").expect("必填范围");
    let connection = matches.get_one::<String>("database").map(String::as_str);
    let manager = app
        .make::<DatabaseManager>()
        .await
        .map_err(ConsoleError::from_source)?;
    let connection = manager
        .connection(connection)
        .map_err(ConsoleError::from_source)?;
    DatabaseWebhookStore::new(connection, scope).map_err(ConsoleError::from_source)
}
