use std::{
    future::Future,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};

pub use openrust::database::{Db, Transaction, Value, eloquent::Model};
use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    database::{
        DatabaseManager,
        eloquent::{ModelMetadata, ModelState},
    },
    foundation::Application,
    support::facades::{App, Facade},
};

mod app;
mod bootstrap;
mod config;
mod database;
mod routes;

pub struct Session {
    app: Application,
    runtime: tokio::runtime::Runtime,
}

impl Session {
    #[cfg(feature = "tinker")]
    pub fn verify_commands(&self) {
        use openrust::{
            config::Value,
            console::Output,
            support::facades::{Artisan, Config},
        };
        use openrust_tinker::call_artisan;
        use std::ffi::OsString;

        self.evaluate(|| async {
            let mut output = Output::default();
            assert_eq!(call_artisan("env", &[], &mut output).await.unwrap(), 0);
            assert!(output.stdout.contains("local"));

            let mut quote = Output::default();
            assert_eq!(call_artisan("inspire", &[], &mut quote).await.unwrap(), 0);
            assert!(!quote.stdout.trim().is_empty());

            let mut output = Output::default();
            assert!(
                call_artisan("list", &[], &mut output)
                    .await
                    .unwrap_err()
                    .to_string()
                    .contains("未允许")
            );
            assert!(output.stdout.is_empty());
            Config::set("tinker.commands", Value::from("list")).unwrap();
            let error = call_artisan("list", &[], &mut output).await.unwrap_err();
            assert!(error.to_string().contains("tinker.commands"));
            assert!(output.stdout.is_empty());

            Config::set(
                "tinker.commands",
                Value::from(vec!["list", "lis", "cache:table", "no-such-command"]),
            )
            .unwrap();
            for name in ["lis", "cache:table", "no-such-command"] {
                assert!(
                    call_artisan(name, &[], &mut output)
                        .await
                        .unwrap_err()
                        .to_string()
                        .contains("未注册")
                );
                assert!(output.stdout.is_empty());
            }
            let mut alias_help = Output::default();
            assert_eq!(
                Artisan::call("cache:table", &[OsString::from("--help")], &mut alias_help)
                    .await
                    .unwrap(),
                0
            );
            assert!(alias_help.stdout.contains("make:cache-table"));
            assert_eq!(
                call_artisan("list", &[OsString::from("--raw")], &mut output)
                    .await
                    .unwrap(),
                0
            );
            assert!(output.stdout.contains("migrate"));

            let mut quiet = Output::default();
            assert_eq!(
                call_artisan(
                    "list",
                    &[OsString::from("--raw"), OsString::from("--quiet")],
                    &mut quiet,
                )
                .await
                .unwrap(),
                0
            );
            assert!(quiet.stdout.is_empty());

            let mut missing = Output::default();
            assert_eq!(
                call_artisan(
                    "list",
                    &[OsString::from("fixture-namespace-that-does-not-exist")],
                    &mut missing,
                )
                .await
                .unwrap(),
                1
            );
            assert!(
                missing
                    .stderr
                    .contains("fixture-namespace-that-does-not-exist")
            );
        });
    }

    pub fn boot() -> Self {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap();
                let mut app = bootstrap::create_application().unwrap();
                runtime.block_on(app.boot()).unwrap();
                app.container()
                    .instance(Arc::new(AtomicU32::new(0)))
                    .unwrap();
                Self { app, runtime }
            })
            .unwrap()
            .join()
            .unwrap()
    }

    pub fn increment(&self) -> u32 {
        let direct = self.app.container().make::<AtomicU32>().unwrap();
        let from_facade = self
            .runtime
            .block_on(App::set_facade_application(Some(&self.app), async {
                App::make::<AtomicU32>().await.unwrap()
            }));
        assert!(Arc::ptr_eq(&direct, &from_facade));
        from_facade.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn evaluate<F: Future>(&self, create: impl FnOnce() -> F + Send) -> F::Output
    where
        F::Output: Send,
    {
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(64 * 1024 * 1024)
                .spawn_scoped(scope, || {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .unwrap();
                    runtime.block_on(self.app.scope(async {
                        let result = create().await;
                        // 事务由会话变量持有，每条输入释放其运行时缓存的默认连接。
                        self.app
                            .container()
                            .make::<DatabaseManager>()
                            .unwrap()
                            .purge(None)
                            .unwrap();
                        result
                    }))
                })
                .unwrap()
                .join()
                .unwrap()
        })
    }
}

pub struct NotebookEntry(ModelState);

impl Model for NotebookEntry {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata = ModelMetadata::new("notebook_entries")
            .fillable(&["title"])
            .timestamps(None, None);
        &METADATA
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }

    fn state(&self) -> &ModelState {
        &self.0
    }

    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}
