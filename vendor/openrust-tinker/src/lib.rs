//! 通过 Artisan 启动应用配置的 Evcxr 会话。

use std::{ffi::OsString, path::PathBuf};

use clap::{Arg, ArgAction, Command as Syntax, value_parser};
use openrust::{
    console::{
        ArtisanCommand as Command, AsOutput, CommandDefinition, ConsoleError, ConsoleFuture, Input,
        Output,
    },
    contracts::foundation::Application as _,
    foundation::Application,
    http::HttpFuture,
    support::{
        ProviderResult, ServiceProvider,
        facades::{Artisan, Config},
    },
};

mod session;
mod workspace;

pub use session::Session;

const DEFAULT_COMMANDS: &[&str] = &[
    "clear-compiled",
    "down",
    "env",
    "inspire",
    "migrate",
    "migrate:install",
    "optimize",
    "up",
];

/// 在当前应用作用域内运行 Tinker 允许的 Artisan 命令。
pub async fn call_artisan(
    command: &str,
    arguments: &[OsString],
    output: &mut (impl AsOutput + ?Sized),
) -> Result<i32, ConsoleError> {
    if !DEFAULT_COMMANDS.contains(&command) {
        let configured = Config::deserialize_or::<Vec<String>>("tinker.commands", Vec::new())
            .map_err(ConsoleError::from_source)?;
        if !configured.iter().any(|name| name == command) {
            return Err(ConsoleError::new(format!(
                "Tinker 未允许 Artisan 命令：{command}"
            )));
        }
    }

    Artisan::call_exact(command, arguments, output).await
}

pub struct TinkerServiceProvider;

impl ServiceProvider for TinkerServiceProvider {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.commands(app, || Artisan::add(Box::new(TinkerCommand::new())));
            Ok(())
        })
    }
}

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(TinkerServiceProvider)]
}

struct TinkerCommand(CommandDefinition);

impl TinkerCommand {
    fn new() -> Self {
        Self(CommandDefinition::new(
            Syntax::new("tinker")
                .about("在应用的求值工作区中启动 Rust 交互控制台")
                .arg(
                    Arg::new("workspace")
                        .long("workspace")
                        .value_parser(value_parser!(PathBuf))
                        .help("使用包含 Cargo.toml、eval 和 config 的自定义求值工作区"),
                )
                .arg(
                    Arg::new("engine")
                        .long("engine")
                        .value_parser(value_parser!(PathBuf))
                        .help("Evcxr 可执行文件的路径"),
                )
                .arg(
                    Arg::new("execute")
                        .long("execute")
                        .value_name("CODE")
                        .allow_hyphen_values(true)
                        .conflicts_with("plain")
                        .help("执行一次 Rust 代码并返回求值状态，需要支持 --execute 的 Evcxr"),
                )
                .arg(
                    Arg::new("plain")
                        .long("plain")
                        .action(ArgAction::SetTrue)
                        .help("从标准输入逐行读取，关闭终端行编辑"),
                ),
        ))
    }
}

impl Command for TinkerCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        app: &'a Application,
        input: &'a Input,
        _output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let args = input.matches();
            let root = app.base_path();
            let workspace = match args.get_one::<PathBuf>("workspace") {
                Some(path) => workspace::Workspace::prepared(root.join(path))?,
                None => workspace::Workspace::generate(root, app.storage_path("framework/tinker"))?,
            };

            let engine = args
                .get_one::<PathBuf>("engine")
                .map(|path| root.join(path))
                .unwrap_or_else(|| "evcxr".into());
            let mut process = tokio::process::Command::new(&engine);
            process
                .current_dir(&workspace.root)
                .env("APP_BASE_PATH", root)
                .env("EVCXR_TMPDIR", workspace.root.join("eval"))
                .env("EVCXR_CONFIG_DIR", &workspace.config)
                .kill_on_drop(true);
            if let Some(lockfile) = &workspace.seeded_lockfile {
                process.env("EVCXR_PRESERVE_LOCKFILE", lockfile);
            }
            if let Some(code) = args.get_one::<String>("execute") {
                process.arg("--disable-readline").arg("--execute").arg(code);
            } else if args.get_flag("plain") {
                process.arg("--disable-readline");
            }
            #[cfg(any(unix, windows))]
            // 终端也会将 Ctrl+C 发送给 Evcxr，Artisan 继续等待会话退出。
            input
                .io(_output)
                .trap(openrust::console::CommandSignal::Interrupt, |_| {})?;
            let status = process.status().await.map_err(|error| {
                ConsoleError::new(format!("无法运行 Evcxr（{}）：{error}", engine.display()))
            })?;
            Ok(status.code().unwrap_or(1))
        })
    }
}
