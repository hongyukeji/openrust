use std::{future::Future, panic, thread};

use openrust::{console::ConsoleError, foundation::Application};
use tokio::runtime::{Builder, Runtime};

/// 由同步求值器持有的应用会话。每个会话只启动一次应用。
pub struct Session {
    application: Application,
    runtime: Runtime,
}

impl Session {
    /// 从应用的创建函数启动会话。启动错误会返回给求值器。
    pub fn boot(create: impl FnOnce() -> Application + Send) -> Result<Self, ConsoleError> {
        on_evaluation_thread(|| {
            let runtime = Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(ConsoleError::from_source)?;
            let mut application = create();
            runtime
                .block_on(application.boot())
                .map_err(ConsoleError::from_source)?;
            Ok(Self {
                application,
                runtime,
            })
        })?
    }

    /// 在此会话的应用作用域和运行时中执行一段代码。
    pub fn run<F>(&self, create: impl FnOnce() -> F + Send) -> Result<F::Output, ConsoleError>
    where
        F: Future,
        F::Output: Send,
    {
        on_evaluation_thread(|| {
            self.runtime
                .block_on(self.application.scope(async move { create().await }))
        })
    }
}

fn on_evaluation_thread<T: Send>(execute: impl FnOnce() -> T + Send) -> Result<T, ConsoleError> {
    thread::scope(|scope| {
        // 求值器宿主的默认线程栈不足以启动应用或轮询复杂的模型操作。
        let thread = thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn_scoped(scope, execute)
            .map_err(ConsoleError::from_source)?;
        match thread.join() {
            Ok(value) => Ok(value),
            Err(payload) => panic::resume_unwind(payload),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrust::support::facades::Config;

    #[test]
    fn session_keeps_configuration_between_inputs_and_isolates_applications() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let session =
            Session::boot(|| Application::configure_at(first.path().into()).create()).unwrap();
        let other =
            Session::boot(|| Application::configure_at(second.path().into()).create()).unwrap();
        session
            .run(|| async { Config::set("tinker.session_probe", "saved".into()).unwrap() })
            .unwrap();
        other
            .run(|| async {
                assert_eq!(
                    Config::deserialize_or::<String>("tinker.session_probe", "other".to_owned())
                        .unwrap(),
                    "other"
                );
            })
            .unwrap();
        session
            .run(|| async {
                assert_eq!(
                    Config::deserialize_or::<String>("tinker.session_probe", String::new())
                        .unwrap(),
                    "saved"
                );
            })
            .unwrap();
    }
}
