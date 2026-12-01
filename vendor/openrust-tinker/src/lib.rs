//! 通过 Artisan 启动应用配置的 Evcxr 会话。

use std::path::PathBuf;

use clap::{Arg, ArgAction, Command as Syntax, value_parser};
use openrust::{
    console::{Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output},
    contracts::foundation::Application as _,
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider, facades::Artisan},
};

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
                        .required(true)
                        .value_parser(value_parser!(PathBuf))
                        .help("包含 Cargo.toml、eval 和 config 的独立求值工作区"),
                )
                .arg(
                    Arg::new("engine")
                        .long("engine")
                        .value_parser(value_parser!(PathBuf))
                        .help("Evcxr 可执行文件的路径"),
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
            let workspace = root.join(args.get_one::<PathBuf>("workspace").expect("必填工作区"));
            let evaluation = workspace.join("eval");
            let config = workspace.join("config");
            if !workspace.join("Cargo.toml").is_file() || !evaluation.is_dir() || !config.is_dir() {
                return Err(ConsoleError::new(format!(
                    "求值工作区缺少 Cargo.toml、eval 或 config：{}",
                    workspace.display()
                )));
            }

            let engine = args
                .get_one::<PathBuf>("engine")
                .map(|path| root.join(path))
                .unwrap_or_else(|| "evcxr".into());
            let mut process = tokio::process::Command::new(&engine);
            process
                .current_dir(&workspace)
                .env("APP_BASE_PATH", root)
                .env("EVCXR_TMPDIR", evaluation)
                .env("EVCXR_CONFIG_DIR", config)
                .kill_on_drop(true);
            if args.get_flag("plain") {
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
