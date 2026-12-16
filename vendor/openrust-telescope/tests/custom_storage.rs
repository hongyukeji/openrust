use openrust::contracts::container::Container as _;
use openrust::contracts::foundation::Application as _;
use openrust_telescope::{
    EntryResult, EntryType, EntryUpdate, IncomingEntry, Result, Telescope,
    TelescopeServiceProvider,
    contracts::{ClearableRepository, EntriesRepository, PrunableRepository, TelescopeFuture},
    storage::EntryQueryOptions,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
#[derive(Default)]
struct Store {
    writes: AtomicUsize,
    terminations: AtomicUsize,
    initializations: AtomicUsize,
    clears: AtomicUsize,
    pruned: Mutex<Vec<(jiff::Timestamp, bool)>>,
    fail: bool,
}
impl ClearableRepository for Store {
    fn clear(&self) -> TelescopeFuture<'_, Result<()>> {
        Box::pin(async {
            self.clears.fetch_add(1, Ordering::Relaxed);
            Ok(())
        })
    }
}
impl PrunableRepository for Store {
    fn prune(
        &self,
        before: jiff::Timestamp,
        keep_exceptions: bool,
    ) -> TelescopeFuture<'_, Result<u64>> {
        Box::pin(async move {
            self.pruned.lock().unwrap().push((before, keep_exceptions));
            Ok(0)
        })
    }
}
impl EntriesRepository for Store {
    fn find<'a>(&'a self, _: &'a str) -> TelescopeFuture<'a, Result<EntryResult>> {
        Box::pin(async { Err(openrust_telescope::Error::NotFound) })
    }
    fn get(
        &self,
        _: Option<EntryType>,
        _: EntryQueryOptions,
    ) -> TelescopeFuture<'_, Result<Vec<EntryResult>>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn store<'a>(&'a self, entries: &'a [IncomingEntry]) -> TelescopeFuture<'a, Result<()>> {
        Box::pin(async move {
            self.writes.fetch_add(entries.len(), Ordering::Relaxed);
            if self.fail {
                return Err(openrust_telescope::Error::InvalidConfiguration);
            }
            Ok(())
        })
    }
    fn update<'a>(
        &'a self,
        updates: &'a [EntryUpdate],
    ) -> TelescopeFuture<'a, Result<Vec<EntryUpdate>>> {
        Box::pin(async move { Ok(updates.to_vec()) })
    }
    fn monitoring(&self) -> TelescopeFuture<'_, Result<Vec<String>>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn load_monitored_tags(&self) -> TelescopeFuture<'_, ()> {
        Box::pin(async {
            self.initializations.fetch_add(1, Ordering::Relaxed);
        })
    }
    fn has_monitored_tag(&self, _: &[String]) -> bool {
        false
    }
    fn is_monitoring<'a>(&'a self, _: &'a [String]) -> TelescopeFuture<'a, bool> {
        Box::pin(async { false })
    }
    fn monitor<'a>(&'a self, _: &'a [String]) -> TelescopeFuture<'a, Result<()>> {
        Box::pin(async { Ok(()) })
    }
    fn stop_monitoring<'a>(&'a self, _: &'a [String]) -> TelescopeFuture<'a, Result<()>> {
        Box::pin(async { Ok(()) })
    }
    fn terminate(&self) {
        self.terminations.fetch_add(1, Ordering::Relaxed);
    }
}
#[tokio::test]
async fn application_can_replace_storage_contract_without_resolving_the_database_driver() {
    let root = tempfile::tempdir().unwrap();
    let mut app = openrust::foundation::Application::configure(root.path().into())
        .with_providers(vec![Box::new(TelescopeServiceProvider)])
        .with_config(|_, _| {
            Ok(std::collections::BTreeMap::from([(
                "telescope".into(),
                serde_json::json!({"driver":"custom"}),
            )]))
        })
        .create()
        .unwrap();
    app.boot().await.unwrap();
    let store = Arc::new(Store::default());
    app.container()
        .instance::<dyn EntriesRepository>(store.clone())
        .unwrap();
    let telescope = app.make::<Telescope>().await.unwrap();
    telescope.record_log(IncomingEntry::make(serde_json::Map::new()).unwrap());
    assert!(telescope.store().await.unwrap().is_empty());
    assert_eq!(store.writes.load(Ordering::Relaxed), 1);
    assert_eq!(store.terminations.load(Ordering::Relaxed), 1);
}

#[tokio::test]
async fn prune_accepts_fractional_hours_and_uses_the_application_clock() {
    use openrust::{
        support::{Date, DateTimezone},
        testing::TestApp,
    };

    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(vec![Box::new(TelescopeServiceProvider)])
            .with_config(|_, _| {
                Ok(std::collections::BTreeMap::from([(
                    "telescope".into(),
                    serde_json::json!({"driver":"custom"}),
                )]))
            })
    })
    .unwrap();
    let store = Arc::new(Store::default());
    app.app()
        .container()
        .instance::<dyn EntriesRepository>(store.clone())
        .unwrap();
    app.travel_to(Date::from_utc(
        "2026-11-26T13:00:00.654321Z".parse().unwrap(),
        DateTimezone::UTC,
    ));

    for (arguments, cutoff, keep_exceptions) in [
        (
            vec!["telescope:prune"],
            "2026-11-25T13:00:00.654321Z",
            false,
        ),
        (
            vec!["telescope:prune", "--hours=.5", "--keep-exceptions"],
            "2026-11-26T12:30:00.654321Z",
            true,
        ),
        (
            vec!["telescope:prune", "--hours=-0.5"],
            "2026-11-26T13:30:00.654321Z",
            false,
        ),
        (
            vec!["telescope:prune", "--hours=1e-1"],
            "2026-11-26T12:54:00.654321Z",
            false,
        ),
        (
            vec!["telescope:prune", "--hours=0.00010000015"],
            "2026-11-26T13:00:00.294320Z",
            false,
        ),
    ] {
        app.artisan(arguments).await.assert_successful();
        assert_eq!(
            store.pruned.lock().unwrap().pop(),
            Some((cutoff.parse().unwrap(), keep_exceptions))
        );
    }

    for option in ["--hours=NaN", "--hours=INF", "--hours=0.000000077"] {
        app.artisan(["telescope:prune", option])
            .await
            .assert_exit_code(1);
    }
    assert!(store.pruned.lock().unwrap().is_empty());
}

#[tokio::test]
async fn management_commands_use_their_independently_bound_repositories() {
    use openrust::testing::TestApp;

    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(vec![Box::new(TelescopeServiceProvider)])
            .with_config(|_, _| {
                Ok(std::collections::BTreeMap::from([(
                    "telescope".into(),
                    serde_json::json!({"driver":"custom"}),
                )]))
            })
    })
    .unwrap();
    let entries = Arc::new(Store::default());
    let clearable = Arc::new(Store::default());
    let prunable = Arc::new(Store::default());
    let container = app.app().container();
    container
        .instance::<dyn EntriesRepository>(entries.clone())
        .unwrap();
    container
        .instance::<dyn ClearableRepository>(clearable.clone())
        .unwrap();
    container
        .instance::<dyn PrunableRepository>(prunable.clone())
        .unwrap();

    app.artisan(["telescope:clear"]).await.assert_successful();
    app.artisan(["telescope:prune", "--keep-exceptions"])
        .await
        .assert_successful();
    assert_eq!(clearable.clears.load(Ordering::Relaxed), 1);
    assert_eq!(prunable.pruned.lock().unwrap().len(), 1);
    assert!(prunable.pruned.lock().unwrap()[0].1);
    assert_eq!(entries.clears.load(Ordering::Relaxed), 0);
    assert!(entries.pruned.lock().unwrap().is_empty());
}

#[tokio::test]
async fn initialization_commands_do_not_initialize_or_write_diagnostic_storage() {
    for (arguments, ignored, fail, status) in [
        (vec!["install:init", "--dry-run"], true, false, 1),
        (
            vec!["install:resources", "--extensions", "api"],
            true,
            false,
            1,
        ),
        (vec!["install:full", "--dry-run"], true, false, 1),
        (vec!["diagnostic:ignored-legacy"], true, false, 0),
        (vec!["diagnostic:ignored-modern"], true, false, 0),
        (vec!["diagnostic:probe"], false, false, 0),
        (vec!["diagnostic:probe"], false, true, 0),
    ] {
        let root = tempfile::tempdir().unwrap();
        let mut app = openrust::foundation::Application::configure(root.path().into())
            .with_providers(vec![Box::new(TelescopeServiceProvider)])
            .with_artisan_commands(|artisan| {
                artisan.command("diagnostic:probe", |_| {})?;
                artisan.command("diagnostic:ignored-legacy", |_| {})?;
                artisan.command("diagnostic:ignored-modern", |_| {})?;
                Ok(())
            })
            .with_config(|base, _| {
                Ok(std::collections::BTreeMap::from([
                    ("telescope".into(), serde_json::json!({
                        "driver":"custom",
                        "ignoreCommands":["diagnostic:ignored-legacy"],
                        "ignore_commands":["diagnostic:ignored-modern"]
                    })),
                    ("logging".into(), serde_json::json!({"default":"single","channels":{"single":{"driver":"single","path":base.join("app.log"),"level":"debug"}}})),
                    ("cache".into(), serde_json::json!({"default":"array","stores":{"array":{"driver":"array"}}})),
                ]))
            })
            .create()
            .unwrap();
        app.boot().await.unwrap();
        let store = Arc::new(Store {
            fail,
            ..Store::default()
        });
        let storage = store.clone();
        app.container()
            .bind::<dyn EntriesRepository, _>(move |_| Ok(storage.clone()))
            .unwrap();

        let command = arguments[0];
        // 不完整的应用会由命令自身报错，诊断采集不得抢先访问存储。
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            app.handle_command(&arguments.into_iter().map(Into::into).collect::<Vec<_>>()),
        )
        .await
        .expect("初始化命令不应等待诊断存储");
        assert_eq!(result.unwrap(), status, "{command}");
        if ignored {
            assert_eq!(
                store.initializations.load(Ordering::Relaxed),
                0,
                "{command}"
            );
            assert_eq!(store.writes.load(Ordering::Relaxed), 0, "{command}");
            assert_eq!(store.terminations.load(Ordering::Relaxed), 0, "{command}");
        } else {
            assert_eq!(store.initializations.load(Ordering::Relaxed), 1);
            assert!(store.writes.load(Ordering::Relaxed) > 0);
            assert_eq!(store.terminations.load(Ordering::Relaxed), 1);
        }
    }
}
