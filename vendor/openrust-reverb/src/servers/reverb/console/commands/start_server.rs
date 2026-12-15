use std::time::Duration;

use openrust::{
    cache::CacheManager,
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    contracts::{cache::Repository as _, foundation::Application as _},
    foundation::{Application, wait_for_shutdown},
};
use tokio_util::sync::CancellationToken;

use super::{RESTART, console_error};
use crate::servers::reverb::server::ReverbRuntime;

pub(super) struct StartServer(pub(super) CommandDefinition);

impl Command for StartServer {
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
            if !output.streams_to_terminal() {
                output.error("请通过应用可执行文件运行 reverb:start，不能在捕获输出时启动服务。");
                return Ok(1);
            }
            let config = app.config().map_err(console_error)?;
            let mut runtime = ReverbRuntime::from_config(config.as_ref()).map_err(console_error)?;
            if let Some(host) = input.matches().get_one::<String>("host") {
                runtime.settings.host.clone_from(host);
            }
            if let Some(port) = input.matches().get_one::<u16>("port") {
                runtime.settings.port = *port;
            }
            if let Some(path) = input.matches().get_one::<String>("path") {
                runtime.settings.path.clone_from(path);
            }
            if let Some(hostname) = input.matches().get_one::<String>("hostname") {
                runtime.settings.hostname = Some(hostname.clone());
            }
            runtime.debug = input.matches().get_flag("debug");
            let cache = app
                .make::<CacheManager>()
                .await
                .map_err(console_error)?
                .store(None)
                .map_err(console_error)?;
            let restart = cache.get(RESTART).await.map_err(console_error)?;
            #[cfg(unix)]
            raise_open_file_limit();
            let shutdown = CancellationToken::new();
            let mut service = runtime
                .prepare(shutdown.clone(), app.base_path())
                .await
                .map_err(console_error)?;
            let restart_signal = async {
                loop {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    if cache.get(RESTART).await.map_err(console_error)? != restart {
                        return Ok::<(), ConsoleError>(());
                    }
                }
            };
            let stop = tokio::select! {
                biased;
                signal = wait_for_shutdown() => signal.map_err(console_error),
                result = restart_signal => result,
                result = &mut service => {
                    result.map_err(console_error)?;
                    return Ok(0);
                }
            };
            shutdown.cancel();
            service.await.map_err(console_error)?;
            stop?;
            Ok(0)
        })
    }
}

#[cfg(unix)]
fn raise_open_file_limit() {
    use rustix::process::{Resource, getrlimit, setrlimit};

    let mut limit = getrlimit(Resource::Nofile);
    let target = file_limit_target(limit.maximum, cfg!(target_os = "macos"));
    if limit
        .current
        .is_some_and(|current| target.is_none_or(|max| current < max))
    {
        limit.current = target;
        // 系统拒绝提高软上限时，仍可沿用原有限制启动。
        let _ = setrlimit(Resource::Nofile, limit);
    }
}

#[cfg(any(unix, test))]
fn file_limit_target(maximum: Option<u64>, macos: bool) -> Option<u64> {
    if macos {
        Some(maximum.unwrap_or(u64::MAX).min(10_240))
    } else {
        maximum
    }
}

#[test]
fn file_limit_respects_hard_limit_and_macos_ceiling() {
    assert_eq!(file_limit_target(Some(4096), true), Some(4096));
    assert_eq!(file_limit_target(Some(65536), true), Some(10_240));
    assert_eq!(file_limit_target(None, true), Some(10_240));
    assert_eq!(file_limit_target(Some(65536), false), Some(65536));
    assert_eq!(file_limit_target(None, false), None);
}
