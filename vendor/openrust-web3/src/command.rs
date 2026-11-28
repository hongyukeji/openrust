use std::{path::Path, time::Duration};

use clap::{Arg, ArgAction, Command as Syntax};
use openrust::{
    console::{Command, CommandDefinition, CommandIo, ConsoleError, ConsoleFuture, Input, Output},
    contracts::container::Container as _,
    contracts::{config::Repository, foundation::Application as _},
    foundation::Application,
    support::facades::Artisan,
};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::{
    Error, invalid,
    search::{self, Options},
    storage::Store,
    vanity::Rule,
};

struct VanityCommand(CommandDefinition);

pub(crate) fn register() -> Result<(), ConsoleError> {
    let syntax = Syntax::new("wallet:vanity")
        .about("离线试算、搜索和恢复 EVM 靓号任务，或导出加密钱包")
        .arg(Arg::new("rule").long("rule").help("配置中的规则名称"))
        .arg(Arg::new("prefix").long("prefix").help("固定前缀"))
        .arg(Arg::new("suffix").long("suffix").help("固定后缀"))
        .arg(
            Arg::new("exclude-middle")
                .long("exclude-middle")
                .help("中间禁用字符"),
        )
        .arg(
            Arg::new("estimate")
                .long("estimate")
                .action(ArgAction::SetTrue)
                .conflicts_with_all([
                    "resume",
                    "export",
                    "count",
                    "threads",
                    "max-runtime",
                    "checkpoint-interval",
                ])
                .help("只校验和试算规则"),
        )
        .arg(
            Arg::new("resume")
                .long("resume")
                .conflicts_with_all([
                    "export",
                    "rule",
                    "prefix",
                    "suffix",
                    "exclude-middle",
                    "count",
                ])
                .help("按任务 ID 恢复"),
        )
        .arg(
            Arg::new("export")
                .long("export")
                .requires("output")
                .conflicts_with_all([
                    "rule",
                    "prefix",
                    "suffix",
                    "exclude-middle",
                    "count",
                    "threads",
                    "max-runtime",
                    "checkpoint-interval",
                ])
                .help("按任务 ID 导出加密 Keystore"),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .requires("export")
                .help("导出目录"),
        )
        .arg(Arg::new("count").long("count").help("目标命中数，默认 1"))
        .arg(
            Arg::new("threads")
                .long("threads")
                .help("搜索线程数，默认使用可用并行度"),
        )
        .arg(
            Arg::new("max-runtime")
                .long("max-runtime")
                .help("本次时限，例如 30m"),
        )
        .arg(
            Arg::new("checkpoint-interval")
                .long("checkpoint-interval")
                .help("断点间隔，默认 1h"),
        );
    Artisan::add(Box::new(VanityCommand(CommandDefinition::new(syntax))))?;
    Ok(())
}

fn option(input: &Input, key: &str) -> Option<String> {
    input
        .option(key)
        .and_then(|value| value.as_str().map(str::to_owned))
}

fn positive<T: std::str::FromStr + Default + PartialOrd>(value: &str) -> Result<T, Error> {
    let value = value
        .parse::<T>()
        .map_err(|_| invalid("参数必须为正整数"))?;
    if value <= T::default() {
        return Err(invalid("参数必须为正整数"));
    }
    Ok(value)
}

fn duration(value: &str) -> Result<Duration, Error> {
    let units = match value.as_bytes().last() {
        Some(b's') => 1,
        Some(b'm') => 60,
        Some(b'h') => 3600,
        _ => return Err(invalid("时长需要 s、m 或 h 单位")),
    };
    positive::<u64>(&value[..value.len() - 1])?
        .checked_mul(units)
        .map(Duration::from_secs)
        .ok_or_else(|| invalid("时长超出范围"))
}

fn task_id(value: &str) -> Result<Uuid, Error> {
    value.parse().map_err(|_| invalid("任务 ID 无效"))
}

fn rule(app: &Application, input: &Input) -> Result<Rule, ConsoleError> {
    let config = app
        .container()
        .get::<dyn Repository>("config")
        .map_err(ConsoleError::from_source)?;
    let configured = match option(input, "rule") {
        Some(name) => Some(
            config
                .get("web3.vanity.rules")
                .and_then(|rules| rules.get(&name).cloned())
                .ok_or_else(|| ConsoleError::new(format!("找不到靓号规则：{name}")))?,
        ),
        None => config.get("web3.vanity_environment"),
    };
    let mut rule = configured
        .map(serde_json::from_value::<Rule>)
        .transpose()
        .map_err(ConsoleError::from_source)?
        .unwrap_or_default();
    for (key, field) in [
        ("prefix", &mut rule.prefix),
        ("suffix", &mut rule.suffix),
        ("exclude-middle", &mut rule.exclude_middle),
    ] {
        if let Some(value) = option(input, key) {
            *field = value;
        }
    }
    rule.compile().map_err(ConsoleError::from_source)?;
    Ok(rule)
}

async fn password(
    input: &Input,
    output: &mut Output,
    new: bool,
) -> Result<Zeroizing<String>, ConsoleError> {
    let mut style = CommandIo::new(input, output);
    let password = Zeroizing::new(
        style
            .secret_with("钱包任务密码", false)
            .await?
            .filter(|value| !value.is_empty())
            .ok_or_else(|| ConsoleError::new("钱包任务密码不能为空"))?,
    );
    if new {
        let confirmation = Zeroizing::new(
            style
                .secret_with("再次输入钱包任务密码", false)
                .await?
                .unwrap_or_default(),
        );
        if *password != *confirmation {
            return Err(ConsoleError::new("两次输入的密码不一致"));
        }
    }
    Ok(password)
}

impl Command for VanityCommand {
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
            let fail = |error: Error| ConsoleError::from_source(error);
            let dir = app.storage_path("app/web3");
            if let Some(id) = option(input, "export") {
                let id = task_id(&id).map_err(fail)?;
                let destination =
                    option(input, "output").ok_or_else(|| ConsoleError::new("需要导出目录"))?;
                let mut store = Store::open(&dir, false).await.map_err(fail)?;
                let count = store
                    .export(id, Path::new(&destination))
                    .await
                    .map_err(fail)?;
                output.comment(&format!("已导出 {count} 个加密钱包至 {destination}"));
                return Ok(0);
            }
            if input.option("estimate").and_then(|value| value.as_bool()) == Some(true) {
                let rule = rule(app, input)?;
                let probability = rule.compile().map_err(fail)?.probability();
                output.comment(&format!(
                    "前缀 {:?}，后缀 {:?}，中间禁用 {:?}",
                    rule.prefix, rule.suffix, rule.exclude_middle
                ));
                output.comment(&format!(
                    "单次命中概率 {probability:e}，平均尝试次数 {:.6e}",
                    probability.recip()
                ));
                return Ok(0);
            }
            let options = Options {
                threads: option(input, "threads")
                    .map(|value| positive(&value))
                    .transpose()
                    .map_err(fail)?
                    .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, usize::from)),
                interval: option(input, "checkpoint-interval")
                    .map(|value| duration(&value))
                    .transpose()
                    .map_err(fail)?
                    .unwrap_or(Duration::from_secs(3600)),
                limit: option(input, "max-runtime")
                    .map(|value| duration(&value))
                    .transpose()
                    .map_err(fail)?,
            };
            let resume = option(input, "resume")
                .map(|value| task_id(&value))
                .transpose()
                .map_err(fail)?;
            let new_rule = if resume.is_none() {
                Some(rule(app, input)?)
            } else {
                None
            };
            let target = option(input, "count")
                .map(|value| positive(&value))
                .transpose()
                .map_err(fail)?
                .unwrap_or(1);
            let password = password(input, output, resume.is_none()).await?;
            let id = resume.unwrap_or_else(Uuid::new_v4);
            let mut store = Store::open(&dir, resume.is_none()).await.map_err(fail)?;
            let _lock = store.lock(id).map_err(fail)?;
            let task = match new_rule {
                Some(rule) => store.create(id, rule, target, &password).await,
                None => store.load(id, &password).await,
            }
            .map_err(fail)?;
            search::run(&mut store, task, &password, options, |message| {
                let _ = output.write_raw(&format!("{message}\n"));
            })
            .await
            .map_err(fail)
        })
    }
}
