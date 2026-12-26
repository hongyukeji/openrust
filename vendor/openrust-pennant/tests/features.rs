use openrust::config::{
    Section,
    features::{Features, Store},
};
use openrust::contracts::foundation::Application as _;
use openrust::database::{
    Connection, DatabaseManager,
    migrations::{MigrationRegistry, Migrator, RunOptions},
};
use openrust::feature::{
    self, FeatureStore, HasFeatures, OptionalFeatures, ScopeKey, StoredValues, flag,
};
use openrust_pennant::{
    Driver, FeatureManager, PennantServiceProvider, Scope,
    drivers::{ArrayDriver, Decorator},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

#[derive(Clone, Default)]
struct RemoteFlags {
    rows: Arc<Mutex<StoredValues>>,
    inserts: Arc<AtomicUsize>,
    reads: Arc<AtomicUsize>,
}

impl FeatureStore for RemoteFlags {
    async fn get_many(
        &self,
        names: &[&str],
        scopes: &[ScopeKey],
    ) -> openrust::Result<StoredValues> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        if !names.windows(2).all(|pair| pair[0] < pair[1]) {
            return Err(openrust::fail(format!(
                "批量特性名称必须有序且唯一：{names:?}"
            )));
        }
        Ok(self
            .rows
            .lock()
            .unwrap()
            .iter()
            .filter(|((name, scope), _)| names.contains(&name.as_str()) && scopes.contains(scope))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect())
    }

    async fn add(
        &self,
        name: &str,
        scope: &ScopeKey,
        value: &str,
    ) -> openrust::Result<Option<String>> {
        use std::collections::hash_map::Entry;
        self.inserts.fetch_add(1, Ordering::Relaxed);
        let mut rows = self.rows.lock().unwrap();
        Ok(match rows.entry((name.into(), scope.clone())) {
            Entry::Occupied(row) => Some(row.get().clone()),
            Entry::Vacant(row) => {
                row.insert(value.into());
                None
            }
        })
    }

    async fn set(&self, name: &str, scope: &ScopeKey, value: &str) -> openrust::Result<()> {
        self.rows
            .lock()
            .unwrap()
            .insert((name.into(), scope.clone()), value.into());
        Ok(())
    }

    async fn update_all(&self, name: &str, value: &str) -> openrust::Result<()> {
        for ((feature, _), stored) in self.rows.lock().unwrap().iter_mut() {
            if feature == name {
                value.clone_into(stored);
            }
        }
        Ok(())
    }

    async fn forget(&self, name: &str, scope: &ScopeKey) -> openrust::Result<()> {
        self.rows
            .lock()
            .unwrap()
            .remove(&(name.into(), scope.clone()));
        Ok(())
    }

    async fn purge(&self, names: &[&str]) -> openrust::Result<()> {
        assert!(!names.is_empty());
        self.rows
            .lock()
            .unwrap()
            .retain(|(name, _), _| !names.contains(&name.as_str()));
        Ok(())
    }

    async fn stored_names(&self) -> openrust::Result<Vec<String>> {
        Ok(self
            .rows
            .lock()
            .unwrap()
            .keys()
            .map(|(name, _)| name.clone())
            .collect())
    }

    async fn defined_for(&self, _scope: &ScopeKey) -> openrust::Result<Vec<String>> {
        Ok(vec!["remote-banner".into(), "missing-remote".into()])
    }
}

fn fixture_config(
    root: &std::path::Path,
    _: &openrust::config::Environment,
) -> Result<BTreeMap<String, Value>, openrust::config::ConfigError> {
    let driver = std::env::var("PENNANT_TEST_DRIVER").unwrap_or("sqlite".into());
    let db = match driver.as_str() {
        "sqlite" => {
            json!({"driver":"sqlite","database":root.join("test.sqlite"),"busy_timeout":10000,"max_connections":4})
        }
        "pgsql" => {
            assert_eq!(std::env::var("REQUIRE_POSTGRES").as_deref(), Ok("1"));
            assert!(std::env::var("ACCEPTANCE_POSTGRES_CONTAINER").is_ok());
            json!({"driver":"pgsql","url":std::env::var("TEST_POSTGRES_URL").unwrap(),"max_connections":4})
        }
        "mysql" => {
            assert_eq!(std::env::var("REQUIRE_MYSQL").as_deref(), Ok("1"));
            assert!(std::env::var("ACCEPTANCE_MYSQL_CONTAINER").is_ok());
            json!({"driver":"mysql","url":std::env::var("TEST_MYSQL_URL").unwrap(),"max_connections":4})
        }
        _ => panic!("unsupported isolated driver"),
    };
    Ok(BTreeMap::from([
        ("app".into(), json!({"locale":"en"})),
        (
            "database".into(),
            json!({"default":"testing","connections":{"testing":db}}),
        ),
    ]))
}

struct Fixture {
    app: openrust::foundation::Application,
    connection: Connection,
    migrator: Migrator,
    _root: tempfile::TempDir,
}
impl Fixture {
    async fn new() -> Self {
        Self::with_environment([]).await
    }

    async fn with_environment<const N: usize>(entries: [(&str, &str); N]) -> Self {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("test.sqlite"), []).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.path().into())
            .with_config(fixture_config)
            .with_envs(entries)
            .with_providers(vec![Box::new(PennantServiceProvider)])
            .create();
        app.boot().await.unwrap();
        let db = app.make::<DatabaseManager>().await.unwrap();
        let connection = db.connection(None).unwrap();
        let migrator = Migrator::new(
            db,
            Arc::new(MigrationRegistry(PennantServiceProvider::migrations())),
            "pennant_test_migrations".into(),
            root.path().into(),
        );
        migrator.install(None).await.unwrap();
        assert_eq!(
            migrator
                .run(None, &[], RunOptions::default())
                .await
                .unwrap()
                .len(),
            1
        );
        Self {
            app,
            connection,
            migrator,
            _root: root,
        }
    }
    async fn close(self) {
        assert_eq!(
            self.migrator.reset(None, &[], false).await.unwrap().len(),
            1
        );
        assert!(
            !self
                .connection
                .get_schema_builder()
                .has_table("features")
                .await
                .unwrap()
        );
        self.connection
            .get_schema_builder()
            .drop_if_exists("pennant_test_migrations")
            .await
            .unwrap();
        self.connection.disconnect();
    }
}

async fn behavior(store: Arc<Decorator>) {
    let count = Arc::new(AtomicUsize::new(0));
    let counter = count.clone();
    store
        .define(
            "counter",
            Arc::new(move |_| {
                let value = counter.fetch_add(1, Ordering::SeqCst);
                Box::pin(async move { Ok(json!(value)) })
            }),
        )
        .unwrap();
    let user = store.r#for("user-1");
    assert_eq!(user.value("counter").await.unwrap(), 0);
    assert!(
        user.active("counter").await.unwrap(),
        "zero is active in Pennant"
    );
    assert_eq!(count.load(Ordering::SeqCst), 1);
    user.forget(&["counter"]).await.unwrap();
    assert_eq!(user.value("counter").await.unwrap(), 1);
    assert_eq!(store.r#for("user-2").value("counter").await.unwrap(), 2);
    for value in [
        Value::Null,
        json!(0),
        json!(""),
        json!([]),
        json!({}),
        json!(true),
    ] {
        user.activate_with_value(&["rich"], value.clone())
            .await
            .unwrap();
        assert!(user.active("rich").await.unwrap(), "{value}");
        assert_eq!(user.value("rich").await.unwrap(), value);
    }
    user.deactivate("rich").await.unwrap();
    assert!(user.inactive("rich").await.unwrap());
    assert!(user.inactive("unknown").await.unwrap());
    assert!(!store.stored().await.unwrap().contains(&"unknown".into()));
    store.define_value("unknown", json!(true)).unwrap();
    // Unknown false is request cached; registering a resolver does not invalidate it.
    assert!(user.inactive("unknown").await.unwrap());
    store.flush_cache().unwrap();
    assert!(user.active("unknown").await.unwrap());
    let both = store.r#for("user-1").r#for("user-2");
    assert!(both.value("counter").await.is_err());
    both.activate("multi").await.unwrap();
    assert!(both.all_are_active(&["multi"]).await.unwrap());
    store.r#for("user-2").deactivate("multi").await.unwrap();
    assert!(!both.active("multi").await.unwrap());
    assert!(!both.inactive("multi").await.unwrap());
    both.activate("other").await.unwrap();
    assert!(both.some_are_active(&["multi", "other"]).await.unwrap());
    assert!(!both.some_are_inactive(&["multi", "other"]).await.unwrap());
    assert!(both.all_are_active(&[]).await.unwrap());
    assert!(!both.some_are_active(&[]).await.unwrap());
    store
        .activate_for_everyone("multi", json!("enabled"))
        .await
        .unwrap();
    assert_eq!(
        store.r#for("user-2").value("multi").await.unwrap(),
        "enabled"
    );
    assert!(
        store.r#for("new-user").inactive("multi").await.unwrap(),
        "for everyone only updates stored scopes"
    );
    store.globally().activate("global").await.unwrap();
    assert!(store.r#for(Scope::Null).inactive("global").await.unwrap());
    assert!(store.globally().active("global").await.unwrap());
    store.purge(Some(&["multi".into()])).await.unwrap();
    assert!(!store.stored().await.unwrap().contains(&"multi".into()));
    store.purge(None).await.unwrap();
    assert!(store.stored().await.unwrap().is_empty());
}

#[tokio::test]
async fn array_driver_and_scoped_interactions_preserve_pennant_semantics() {
    behavior(Arc::new(Decorator::new(
        "array",
        Arc::new(ArrayDriver::new()),
    )))
    .await;
}

#[tokio::test]
async fn database_driver_bulk_races_persistence_and_native_migration() {
    let fixture = Fixture::new().await;
    let manager = fixture.app.make::<FeatureManager>().await.unwrap();
    let store = manager.store(None).unwrap();
    fixture
        .app
        .config()
        .unwrap()
        .set(
            "pennant.stores.alternate",
            json!({"driver":"database","table":null}),
        )
        .unwrap();
    manager
        .store(Some("alternate"))
        .unwrap()
        .r#for("alternate")
        .activate("fallback-table")
        .await
        .unwrap();
    assert_eq!(
        fixture
            .connection
            .table("features")
            .r#where("name", "=", "fallback-table")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    behavior(store.clone()).await;
    store.define_value("race", json!("winner")).unwrap();
    let mut tasks = Vec::new();
    for _ in 0..12 {
        let driver = store.get_driver();
        tasks.push(tokio::spawn(async move {
            driver.get("race", &Scope::from("same")).await.unwrap()
        }));
    }
    for task in tasks {
        assert_eq!(task.await.unwrap(), "winner");
    }
    assert_eq!(
        fixture
            .connection
            .table("features")
            .r#where("name", "=", "race")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    let features = openrust_pennant::FeatureScopes::from([
        ("race".into(), vec![Scope::from("same"), Scope::from("new")]),
        ("missing".into(), vec![Scope::Null]),
    ]);
    let values = store.get_all(&features).await.unwrap();
    assert_eq!(values["race"], vec![json!("winner"), json!("winner")]);
    assert_eq!(values["missing"], vec![json!(false)]);
    manager.forget_driver(None).unwrap();
    assert_eq!(
        manager
            .store(None)
            .unwrap()
            .r#for("same")
            .value("race")
            .await
            .unwrap(),
        "winner"
    );
    fixture.close().await;
}

#[tokio::test]
async fn concurrent_resolution_uses_the_stored_winner_for_single_and_bulk_reads() {
    let fixture = Fixture::new().await;
    let manager = fixture.app.make::<FeatureManager>().await.unwrap();
    let transaction =
        (fixture.connection.get_driver_name() == "pgsql").then_some(&fixture.connection);
    assert_resolution_keeps_winner(manager.store(None).unwrap(), transaction).await;
    assert_resolution_keeps_winner(manager.store(Some("array")).unwrap(), None).await;
    fixture.close().await;
}

async fn assert_resolution_keeps_winner(store: Arc<Decorator>, transaction: Option<&Connection>) {
    for (feature, bulk) in [("concurrent-single", false), ("concurrent-bulk", true)] {
        let resolver_started = Arc::new(tokio::sync::Notify::new());
        let winner_stored = Arc::new(tokio::sync::Notify::new());
        let started = resolver_started.clone();
        let stored = winner_stored.clone();
        store
            .define(
                feature,
                Arc::new(move |scope| {
                    let started = started.clone();
                    let stored = stored.clone();
                    Box::pin(async move {
                        if scope == Scope::from("contended") {
                            started.notify_one();
                            stored.notified().await;
                        }
                        Ok(json!("resolved"))
                    })
                }),
            )
            .unwrap();

        let driver = store.get_driver();
        let writer = tokio::spawn(async move {
            resolver_started.notified().await;
            let result = driver
                .set(feature, &Scope::from("contended"), json!("winner"))
                .await;
            winner_stored.notify_one();
            result.unwrap();
        });

        let driver = store.get_driver();
        let read = move |driver: Arc<dyn Driver>| async move {
            let scope = Scope::from("contended");
            if bulk {
                let requests = openrust_pennant::FeatureScopes::from([(
                    feature.into(),
                    vec![scope.clone(), Scope::from("independent"), scope],
                )]);
                let values = driver.get_all(&requests).await.unwrap();
                assert_eq!(
                    values[feature],
                    vec![json!("winner"), json!("resolved"), json!("winner")]
                );
            } else {
                assert_eq!(driver.get(feature, &scope).await.unwrap(), "winner");
            }
        };
        if let Some(connection) = transaction {
            connection
                .transaction_boxed(
                    |_| {
                        let driver = driver.clone();
                        Box::pin(async move {
                            read(driver.clone()).await;
                            driver
                                .set(feature, &Scope::from("after"), json!("committed"))
                                .await
                                .unwrap();
                            Ok(())
                        })
                    },
                    1,
                )
                .await
                .unwrap();
            assert_eq!(
                driver.get(feature, &Scope::from("after")).await.unwrap(),
                "committed"
            );
        } else {
            read(driver).await;
        }
        writer.await.unwrap();
    }
}

struct Preview;

struct Team {
    id: u64,
    member: bool,
    override_value: Option<bool>,
}

impl HasFeatures for Team {
    fn feature_key(&self) -> ScopeKey {
        ScopeKey::new("Team", self.id)
    }
}

#[derive(Default)]
struct RepairGate {
    resolving: tokio::sync::Notify,
    written: tokio::sync::Notify,
}

struct RepairScope {
    id: u64,
    gate: Option<RepairGate>,
}

impl HasFeatures for RepairScope {
    fn feature_key(&self) -> ScopeKey {
        ScopeKey::new("repair", self.id)
    }
}

#[flag(name = "repair-probe")]
async fn repair_probe(scope: &RepairScope) -> Option<u64> {
    if let Some(gate) = &scope.gate {
        gate.resolving.notify_one();
        gate.written.notified().await;
    }
    None
}

#[tokio::test]
async fn typed_database_repair_keeps_valid_concurrent_values() {
    use openrust::database::{Value as SqlValue, query::Record};

    let fixture = Fixture::with_environment([("FEATURE_STORE", "database")]).await;
    let driver = fixture
        .app
        .make::<FeatureManager>()
        .await
        .unwrap()
        .store(None)
        .unwrap()
        .get_driver();

    for (id, initial, concurrent, bulk, expected) in [
        (1, Some("TRUE"), Some("42"), false, Some(42)),
        (2, Some("\"retired\""), Some("42"), true, Some(42)),
        (3, None, Some("{broken"), false, None),
        (4, None, Some("42"), true, Some(42)),
        (5, Some("{broken"), None, false, None),
        (6, Some("\"retired\""), None, true, None),
    ] {
        let name = "repair-probe";
        let scope = RepairScope {
            id,
            gate: concurrent.map(|_| RepairGate::default()),
        };
        let key = scope.feature_key().to_string();
        let rows = || {
            fixture
                .connection
                .table("features")
                .r#where("name", "=", name)
                .r#where("scope", "=", key.as_str())
        };
        let insert = async |raw: &str| {
            fixture
                .connection
                .table("features")
                .insert(&[Record::from([
                    ("name".into(), SqlValue::from(name)),
                    ("scope".into(), SqlValue::from(key.clone())),
                    ("value".into(), SqlValue::from(raw)),
                ])])
                .await
                .unwrap();
        };
        if let Some(raw) = initial {
            insert(raw).await;
            let legacy = driver.get(name, &Scope::Custom(key.clone())).await;
            if raw.starts_with('"') {
                assert_eq!(legacy.unwrap(), "retired");
            } else {
                assert!(matches!(legacy, Err(openrust_pennant::Error::InvalidValue)));
            }
        }
        let read = fixture.app.scope(async {
            if bulk {
                feature::load(repair_probe, [&scope, &scope]).await.unwrap();
            }
            scope.features().value(repair_probe).await.unwrap()
        });
        let actual = if let Some(raw) = concurrent {
            let gate = scope.gate.as_ref().unwrap();
            let write = async {
                gate.resolving.notified().await;
                if initial.is_some() {
                    rows()
                        .update(Record::from([("value".into(), raw.into())]))
                        .await
                        .unwrap();
                } else {
                    insert(raw).await;
                }
                gate.written.notify_one();
            };
            tokio::time::timeout(std::time::Duration::from_secs(10), async {
                tokio::join!(read, write).0
            })
            .await
            .unwrap_or_else(|_| panic!("作用域 {id} 的并发写入必须在解析期间完成"))
        } else {
            read.await
        };
        assert_eq!(actual, expected, "作用域 {id}");
        assert_eq!(
            rows().pluck_values("value").await.unwrap(),
            [SqlValue::Text(expected.map_or_else(
                || "false".into(),
                |value| value.to_string()
            ))],
            "作用域 {id} 的持久值"
        );
    }

    fixture.close().await;
}

#[tokio::test]
async fn typed_database_repair_compares_the_exact_raw_value() {
    use openrust::contracts::events::{Event, Listener};
    use openrust::database::{events::QueryExecuted, query::Record};
    use openrust::events::{EventContext, EventError, EventFuture, EventResult, ListenerResponse};

    #[derive(Default)]
    struct ChangeAfterRead(AtomicUsize);

    impl Listener for ChangeAfterRead {
        fn handle<'a>(
            &'a self,
            event: &'a dyn Event,
            _: &'a mut EventContext<'_>,
        ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
            Box::pin(async move {
                let Some(query) = event.downcast_ref::<QueryExecuted>() else {
                    return Ok(None);
                };
                if query.sql.starts_with("select ")
                    && query.sql.contains("features")
                    && self.0.fetch_add(1, Ordering::Relaxed) == 1
                {
                    query
                        .connection
                        .table("features")
                        .r#where("name", "=", "new-checkout")
                        .r#where("scope", "=", "Team|41")
                        .update(Record::from([("value".into(), "true".into())]))
                        .await
                        .map_err(EventError::Transaction)?;
                }
                Ok(None)
            })
        }
    }

    let fixture = Fixture::with_environment([("FEATURE_STORE", "database")]).await;
    fixture
        .connection
        .table("features")
        .insert(&[Record::from([
            ("name".into(), "new-checkout".into()),
            ("scope".into(), "Team|41".into()),
            ("value".into(), "TRUE".into()),
        ])])
        .await
        .unwrap();
    let listener = Arc::new(ChangeAfterRead::default());
    fixture.connection.listen_event(listener.clone()).unwrap();
    let team = Team {
        id: 41,
        member: false,
        override_value: None,
    };
    let active = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        fixture
            .app
            .scope(async { team.features().active(checkout).await.unwrap() }),
    )
    .await
    .expect("条件写入失败后必须读取并发写入的有效值");
    assert!(active);
    // 第三次查询读取条件更新失败后仍然有效的新值。
    assert_eq!(listener.0.load(Ordering::Relaxed), 3);
    assert_eq!(
        fixture
            .connection
            .table("features")
            .r#where("scope", "=", "Team|41")
            .pluck_values("value")
            .await
            .unwrap(),
        [openrust::database::Value::Text("true".into())]
    );
    fixture.close().await;
}

#[flag]
fn sampled_preview(_: &Team) -> bool {
    openrust::lottery::Lottery::odds(0, 1).draw()
}

#[tokio::test]
async fn application_lottery_decides_new_feature_scopes_and_persists_the_result() {
    use openrust::lottery::Lottery;

    let fixture = Fixture::with_environment([("FEATURE_STORE", "database")]).await;
    let team = |id| Team {
        id,
        member: false,
        override_value: None,
    };
    fixture
        .app
        .scope(async { Lottery::fix([true, false]) })
        .await;
    fixture
        .app
        .scope(async {
            assert!(team(1).features().active(sampled_preview).await.unwrap());
            assert!(team(1).features().active(sampled_preview).await.unwrap());
        })
        .await;
    fixture
        .app
        .scope(async {
            assert!(team(1).features().active(sampled_preview).await.unwrap());
            assert!(!team(2).features().active(sampled_preview).await.unwrap());
            assert!(!team(3).features().active(sampled_preview).await.unwrap());
            Lottery::always_win();
            assert!(!team(2).features().active(sampled_preview).await.unwrap());
            assert!(team(4).features().active(sampled_preview).await.unwrap());
            Lottery::determine_results_normally();
            assert!(team(4).features().active(sampled_preview).await.unwrap());
            assert!(!team(5).features().active(sampled_preview).await.unwrap());
            team(1).features().forget(sampled_preview).await.unwrap();
        })
        .await;
    fixture
        .app
        .scope(async {
            assert!(!team(1).features().active(sampled_preview).await.unwrap());
        })
        .await;
    fixture.close().await;
}

#[flag(name = "new-checkout", before = checkout_override)]
async fn checkout(team: &Team) -> openrust::Result<bool> {
    Ok(team.member)
}

fn checkout_override(team: &Team) -> Option<bool> {
    team.override_value
}

#[flag]
fn banner(team: Option<&Team>) -> Option<String> {
    team.is_none().then(|| "guest".to_owned())
}

struct Defaults(&'static str);

#[flag]
fn release_name(defaults: openrust::container::Inject<Defaults>) -> Option<String> {
    Some(defaults.0.to_owned())
}

#[flag]
fn feature_store_name(config: Section<Features>) -> Option<String> {
    Some(config.store.name().to_owned())
}

#[tokio::test]
async fn typed_flags_resolve_borrowed_scopes_and_reuse_persisted_values() {
    let fixture = Fixture::new().await;
    let mut team = Team {
        id: 19,
        member: true,
        override_value: None,
    };
    fixture
        .app
        .scope(async {
            assert_eq!(team.feature_key().to_string(), "Team|19");
            assert!(team.features().active(checkout).await.unwrap());
            team.member = false;
            assert!(team.features().active(checkout).await.unwrap());
            assert!(!feature::guest::<Team>().active(checkout).await.unwrap());
            assert_eq!(
                None::<&Team>
                    .features()
                    .value(banner)
                    .await
                    .unwrap()
                    .as_deref(),
                Some("guest")
            );
            team.override_value = Some(false);
            assert!(!team.features().active(checkout).await.unwrap());
            team.override_value = None;
            assert!(team.features().active(checkout).await.unwrap());
            team.features().forget(checkout).await.unwrap();
            assert!(!team.features().active(checkout).await.unwrap());
            team.features().activate(checkout).await.unwrap();
            assert!(team.features().active(checkout).await.unwrap());
            let manager = fixture.app.make::<FeatureManager>().await.unwrap();
            let driver = manager.store(None).unwrap().get_driver();
            driver
                .set(
                    "banner",
                    &Scope::Custom("Team|19".into()),
                    json!({"obsolete":"variant"}),
                )
                .await
                .unwrap();
            assert_eq!(team.features().value(banner).await.unwrap(), None);
            assert_eq!(Some(&team).features().value(banner).await.unwrap(), None);
            assert_eq!(
                driver
                    .get("banner", &Scope::Custom("Team|19".into()))
                    .await
                    .unwrap(),
                false
            );
            assert!(feature::value(release_name).await.is_err());
            feature::activate_with(release_name, "manual".to_owned())
                .await
                .unwrap();
            assert_eq!(
                feature::value(release_name).await.unwrap().as_deref(),
                Some("manual")
            );
        })
        .await;

    fixture
        .app
        .scope(async {
            assert!(team.features().active(checkout).await.unwrap());
            feature::deactivate(release_name).await.unwrap();
            assert!(!feature::active(release_name).await.unwrap());
        })
        .await;
    fixture.close().await;
}

#[tokio::test]
async fn typed_flags_run_in_http_and_isolate_memory_by_application() {
    use openrust::{foundation::configuration::Routing, testing::TestApp};
    fn app(typed: bool) -> TestApp {
        TestApp::create(|builder| {
            let builder = if typed {
                builder.with_env("FEATURE_STORE", "memory")
            } else {
                builder
            };
            builder
                .with_config(|_, _| Ok(BTreeMap::from([("app".into(), json!({"locale":"en"}))])))
                .with_env(
                    "PENNANT_STORE",
                    if typed { "unconfigured" } else { "array" },
                )
                .with_providers(vec![Box::new(PennantServiceProvider)])
                .with_services(|services| {
                    services.instance(Defaults("first"));
                })
                .with_route_files(Routing::default().api(
                    |router: &mut openrust::routing::Router| {
                        router.get("/typed-config", || async {
                            Ok::<_, openrust::Error>(
                                feature::value(feature_store_name).await?.unwrap(),
                            )
                        });
                        router.get("/typed", || async {
                            let flag = feature::find("release_name").unwrap();
                            Ok::<_, openrust::Error>(
                                feature::value(flag)
                                    .await?
                                    .as_str()
                                    .unwrap_or_default()
                                    .to_owned(),
                            )
                        });
                        Ok(())
                    },
                ))
        })
        .unwrap()
    }
    let mut first = app(false);
    let mut second = app(true);
    for app in [&mut first, &mut second] {
        assert_eq!(
            app.get("/api/typed-config")
                .await
                .unwrap()
                .assert_ok()
                .body(),
            b"memory"
        );
    }
    assert_eq!(
        first.get("/api/typed").await.unwrap().assert_ok().body(),
        b"first"
    );
    first
        .app()
        .scope(feature::activate_with(release_name, "custom".to_owned()))
        .await
        .unwrap();
    assert_eq!(
        first.get("/api/typed").await.unwrap().assert_ok().body(),
        b"custom"
    );
    assert_eq!(
        second.get("/api/typed").await.unwrap().assert_ok().body(),
        b"first"
    );
    let purge = first.artisan(["feature:purge", "release_name"]).await;
    purge.assert_successful();
    assert!(purge.stderr.contains("仅作用于当前进程"));
    assert_eq!(
        first.get("/api/typed").await.unwrap().assert_ok().body(),
        b"first"
    );
    first
        .app()
        .scope(async {
            feature::fake(release_name, Some("pretend".into()));
            feature::activate_with(release_name, "stored".to_owned())
                .await
                .unwrap();
            assert_eq!(
                feature::value(release_name).await.unwrap().as_deref(),
                Some("pretend")
            );
        })
        .await;
    assert_eq!(
        first.get("/api/typed").await.unwrap().assert_ok().body(),
        b"pretend"
    );
    assert_eq!(
        second.get("/api/typed").await.unwrap().assert_ok().body(),
        b"first"
    );
}

#[tokio::test]
async fn configured_feature_database_uses_the_named_connection() {
    let fixture = Fixture::with_environment([
        ("FEATURE_STORE", "database"),
        ("DB_FEATURE_CONNECTION", "testing"),
        ("DB_FEATURE_TABLE", "features"),
        ("PENNANT_STORE", "unconfigured"),
    ])
    .await;
    let config = fixture.app.config().unwrap().section::<Features>().unwrap();
    assert_eq!(config.store, Store::Database);
    assert_eq!(config.connection.as_deref(), Some("testing"));
    assert_eq!(config.table, "features");
    let team = Team {
        id: 43,
        member: false,
        override_value: None,
    };
    fixture
        .app
        .scope(team.features().activate(checkout))
        .await
        .unwrap();
    let row = fixture
        .connection
        .table("features")
        .r#where("name", "=", "new-checkout")
        .r#where("scope", "=", "Team|43")
        .first_row()
        .await
        .unwrap();
    assert!(row.is_some());
    assert!(
        fixture
            .app
            .scope(team.features().active(checkout))
            .await
            .unwrap()
    );
    fixture.close().await;
}

#[tokio::test]
async fn configured_feature_store_serves_external_flags_in_http() {
    use openrust::{
        auth::{AuthManager, Authenticatable, RememberToken},
        feature::{Global, ShareFeatures},
        foundation::configuration::Routing,
        hash::PasswordHash,
        http::UserResolver,
        testing::TestApp,
        view::{Blade, ViewData},
    };

    #[derive(Authenticatable, Clone)]
    struct RemoteCustomer {
        id: u64,
        password: Option<PasswordHash>,
        remember_token: Option<RememberToken>,
    }

    let remote = RemoteFlags::default();
    let calls = Arc::new(AtomicUsize::new(0));
    let team = Team {
        id: 49,
        member: true,
        override_value: None,
    };
    remote
        .set("remote-banner", &team.feature_key(), "\"preview\"")
        .await
        .unwrap();

    let mut app = TestApp::create(|builder| {
        let (remote, calls) = (remote.clone(), calls.clone());
        builder
            .with_env("FEATURE_STORE", "REMOTE")
            .with_providers(vec![Box::new(PennantServiceProvider)])
            .with_services(move |services| {
                services.instance(Defaults("preview"));
                services.features().extend("unused", |_| async {
                    Err::<RemoteFlags, _>(openrust::fail("未选中的工厂被调用"))
                });
                services.features().extend("remote", move |_| {
                    let (remote, calls) = (remote.clone(), calls.clone());
                    async move {
                        calls.fetch_add(1, Ordering::Relaxed);
                        Ok(remote)
                    }
                });
            })
            .with_route_files(
                Routing::default().api(|router: &mut openrust::routing::Router| {
                    router.get("/external", || async {
                        let team = Team {
                            id: 49,
                            member: true,
                            override_value: None,
                        };
                        let flags = team.features();
                        let external = flags.find("remote-banner").await?.unwrap();
                        assert!(external.is_external());
                        assert_eq!(flags.all().await?["missing-remote"], false);
                        Ok::<_, openrust::Error>(flags.value(external).await?.to_string())
                    });
                    router
                        .get("/shared-external", || async {
                            let guest = feature::guest::<RemoteCustomer>();
                            let external = guest.find("remote-banner").await?.unwrap();
                            assert_eq!(guest.value(&external).await?, "guest");
                            assert_eq!(Global.features().value(&external).await?, "global");
                            Ok::<_, openrust::Error>(Blade::render(
                                "{{ feature('remote-banner') }}@if(feature('missing-remote')) unexpected @endif",
                                &ViewData::new(),
                            )?)
                        })
                        .middleware(ShareFeatures::<RemoteCustomer>::new());
                    Ok(())
                }),
            )
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app()
        .make::<AuthManager>()
        .await
        .unwrap()
        .resolve_users_using(UserResolver(Arc::new(|_, _| Box::pin(async { Ok(None) }))));
    app.app()
        .scope(async {
            let guest = feature::guest::<RemoteCustomer>();
            let external = guest.find("remote-banner").await.unwrap().unwrap();
            guest
                .activate_with(&external, json!("guest"))
                .await
                .unwrap();
            Global
                .features()
                .activate_with(&external, json!("global"))
                .await
                .unwrap();
        })
        .await;
    assert_eq!(
        app.get("/api/shared-external")
            .await
            .unwrap()
            .assert_ok()
            .body(),
        b"global"
    );
    assert_eq!(remote.reads.load(Ordering::Relaxed), 1);
    assert_eq!(
        app.get("/api/external").await.unwrap().assert_ok().body(),
        b"\"preview\""
    );
    let inserts = remote.inserts.load(Ordering::Relaxed);
    app.app()
        .scope(async {
            let flags = team.features();
            let external = flags.find("remote-banner").await.unwrap().unwrap();
            flags.forget(&external).await.unwrap();
            assert!(!flags.active(&external).await.unwrap());
            flags.activate(&external).await.unwrap();
            feature::everyone()
                .activate_with(&external, json!("general"))
                .await
                .unwrap();
        })
        .await;
    assert_eq!(
        app.get("/api/external").await.unwrap().assert_ok().body(),
        b"\"general\""
    );
    assert_eq!(remote.inserts.load(Ordering::Relaxed), inserts);
    assert_eq!(calls.load(Ordering::Relaxed), 1);

    let purge = app.artisan(["feature:purge", "--except-defined"]).await;
    purge.assert_successful();
    assert!(purge.stderr.contains("已清理特性 `remote-banner`"));
    assert!(!purge.stderr.contains("当前进程"));
    assert!(
        remote
            .stored_names()
            .await
            .unwrap()
            .iter()
            .any(|name| name == "new-checkout")
    );
    assert_eq!(
        app.get("/api/external").await.unwrap().assert_ok().body(),
        b"false"
    );
    let purge = app
        .artisan([
            "feature:purge",
            "new_checkout",
            "new-checkout",
            "new-checkout",
        ])
        .await;
    purge.assert_successful();
    assert!(purge.stderr.contains("是否指 `new-checkout`"));
    assert!(purge.stderr.contains("已清理特性 `new-checkout`"));
    assert!(
        !remote
            .stored_names()
            .await
            .unwrap()
            .iter()
            .any(|name| name == "new-checkout")
    );
    let kept = app
        .artisan(["feature:purge", "banner", "--except=banner"])
        .await;
    kept.assert_successful();
    assert!(kept.stderr.contains("没有需要清理的特性"));
    let _ = app.artisan(["feature:purge"]).await.assert_successful();
    assert!(remote.stored_names().await.unwrap().is_empty());
}

#[tokio::test]
async fn configured_feature_store_fails_boot_when_missing_or_factory_fails() {
    for (store, expected) in [("missing", "未注册"), ("broken", "连接特性存储失败")] {
        let root = tempfile::tempdir().unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.path().into())
            .with_env("FEATURE_STORE", store)
            .with_providers(vec![Box::new(PennantServiceProvider)])
            .with_services(|services| {
                services.features().extend("broken", |_| async {
                    Err::<RemoteFlags, _>(openrust::fail("连接特性存储失败"))
                });
            })
            .create();
        let error = app.boot().await.unwrap_err();
        assert!(error.to_string().contains(expected), "{error}");
    }
}

#[tokio::test]
async fn named_flags_and_everyone_preserve_scope_and_value_contracts() {
    let fixture = Fixture::new().await;
    let first = Team {
        id: 31,
        member: true,
        override_value: None,
    };
    let second = Team {
        id: 32,
        member: true,
        override_value: None,
    };
    let new = Team {
        id: 33,
        member: true,
        override_value: None,
    };
    let flags = feature::defined()
        .map(|flag| flag.name().to_owned())
        .collect::<Vec<_>>();
    assert!(flags.windows(2).all(|pair| pair[0] < pair[1]));
    let checkout_flag = feature::find("new-checkout").unwrap();
    assert!(checkout_flag.is_for::<Team>());
    assert!(!checkout_flag.is_for::<feature::Global>());
    assert!(!checkout_flag.is_rich());
    assert!(!checkout_flag.is_external());
    assert!(feature::find("missing-flag").is_none());
    let manager = fixture.app.make::<FeatureManager>().await.unwrap();
    let driver = manager.store(None).unwrap().get_driver();
    for id in [31, 32] {
        let scope = Scope::Custom(format!("Team|{id}"));
        driver
            .set("new-checkout", &scope, json!(true))
            .await
            .unwrap();
        driver
            .set("banner", &scope, json!("preview"))
            .await
            .unwrap();
        // all() 会读取 Team 的全部特性，缺值会触发首次抽样并额外写库。
        driver
            .set("sampled_preview", &scope, json!(true))
            .await
            .unwrap();
    }
    fixture.connection.enable_query_log();
    fixture
        .app
        .scope(async {
            let flags = first.features().all().await.unwrap();
            assert_eq!(flags.get("new-checkout"), Some(&json!(true)));
            assert_eq!(flags.get("banner"), Some(&json!("preview")));
            assert_eq!(flags.get("sampled_preview"), Some(&json!(true)));
            assert!(!flags.contains_key("release_name"));
            let queries = fixture.connection.get_query_log();
            assert_eq!(queries.len(), 1);
            assert!(matches!(
                &queries[0].bindings,
                openrust::database::events::QueryBindings::Positional(values) if values.len() == 4
            ));
            assert!(feature::active(&checkout_flag).await.is_err());
            assert!(
                first
                    .features()
                    .find("missing-flag")
                    .await
                    .unwrap()
                    .is_none()
            );
            let banner_flag = first.features().find("banner").await.unwrap().unwrap();
            assert!(banner_flag.is_rich());
            assert!(first.features().activate(&banner_flag).await.is_err());
            assert!(
                first
                    .features()
                    .activate_with(&banner_flag, json!({"invalid":true}))
                    .await
                    .is_err()
            );
            let value = json!("general");
            feature::everyone()
                .activate_with(&banner_flag, &value)
                .await
                .unwrap();
            assert_eq!(
                first.features().value(&banner_flag).await.unwrap(),
                "general"
            );
            assert_eq!(
                second.features().value(banner).await.unwrap().as_deref(),
                Some("general")
            );
            assert_eq!(new.features().value(&banner_flag).await.unwrap(), false);
            feature::everyone()
                .deactivate(&checkout_flag)
                .await
                .unwrap();
            assert!(!first.features().active(&checkout_flag).await.unwrap());
            assert!(!second.features().active(checkout).await.unwrap());
            assert!(new.features().active(checkout).await.unwrap());
            feature::everyone().forget(&checkout_flag).await.unwrap();
            assert!(first.features().active(checkout).await.unwrap());
        })
        .await;
    fixture.close().await;
}

#[tokio::test]
async fn typed_flag_loading_reads_once_and_keeps_memos_local() {
    let fixture = Fixture::new().await;
    let one = Team {
        id: 1,
        member: false,
        override_value: None,
    };
    let two = Team {
        id: 2,
        member: false,
        override_value: None,
    };
    let overridden = Team {
        id: 3,
        member: true,
        override_value: Some(false),
    };
    let first_key = Scope::Custom("Team|1".into());
    let second_key = Scope::Custom("Team|2".into());
    let driver = fixture
        .app
        .make::<FeatureManager>()
        .await
        .unwrap()
        .store(None)
        .unwrap()
        .get_driver();
    driver
        .set("new-checkout", &first_key, json!(true))
        .await
        .unwrap();
    driver
        .set("new-checkout", &second_key, json!(true))
        .await
        .unwrap();
    fixture.connection.enable_query_log();
    fixture
        .app
        .scope(async {
            feature::load(checkout, [&one, &two, &one, &overridden])
                .await
                .unwrap();
            let queries = fixture.connection.get_query_log();
            assert_eq!(queries.len(), 1);
            assert!(matches!(
                &queries[0].bindings,
                openrust::database::events::QueryBindings::Positional(values) if values.len() == 3
            ));
            assert!(one.features().active(checkout).await.unwrap());
            assert!(two.features().active(checkout).await.unwrap());
            assert!(!overridden.features().active(checkout).await.unwrap());
            assert_eq!(fixture.connection.get_query_log().len(), 1);

            driver
                .set("new-checkout", &first_key, json!(false))
                .await
                .unwrap();
            assert!(one.features().active(checkout).await.unwrap());
            two.features().deactivate(checkout).await.unwrap();
            assert!(!two.features().active(checkout).await.unwrap());
            assert!(feature::guest::<Team>().activate(checkout).await.is_err());
        })
        .await;

    fixture
        .app
        .scope(async {
            assert!(!one.features().active(checkout).await.unwrap());
            fixture.connection.flush_query_log();
            feature::fake_using(checkout, |team| team.id == 3);
            feature::load(checkout, [&one, &overridden]).await.unwrap();
            assert!(!one.features().active(checkout).await.unwrap());
            assert!(overridden.features().active(checkout).await.unwrap());
            assert!(!feature::guest::<Team>().active(checkout).await.unwrap());
            assert!(fixture.connection.get_query_log().is_empty());
            feature::fake(checkout, true);
            assert!(feature::guest::<Team>().active(checkout).await.unwrap());
        })
        .await;
    fixture.close().await;
}
impl openrust_pennant::FeatureDefinition for Preview {
    fn name() -> &'static str {
        "preview"
    }
    fn before<'a>(
        &'a self,
        scope: &'a Scope,
    ) -> openrust_pennant::FeatureFuture<'a, Option<Value>> {
        Box::pin(async move { Ok((scope == &Scope::from("alice")).then(|| json!("temporary"))) })
    }
    fn resolve<'a>(&'a self, _: &'a Scope) -> openrust_pennant::FeatureFuture<'a, Value> {
        Box::pin(async { Ok(json!("resolved")) })
    }
}
#[tokio::test]
async fn database_class_hooks_override_rows_without_persisting_bulk_results() {
    let fixture = Fixture::new().await;
    let store = fixture
        .app
        .make::<FeatureManager>()
        .await
        .unwrap()
        .store(None)
        .unwrap();
    store
        .define_class(|| Box::pin(async { Ok(Arc::new(Preview)) }))
        .unwrap();
    store
        .get_driver()
        .set("preview", &Scope::from("alice"), json!("stored"))
        .await
        .unwrap();
    let values = store
        .r#for("alice")
        .r#for("bob")
        .load(&[std::any::type_name::<Preview>()])
        .await
        .unwrap();
    assert_eq!(
        values["preview"],
        vec![json!("temporary"), json!("resolved")]
    );
    assert_eq!(
        store
            .get_driver()
            .get("preview", &Scope::from("alice"))
            .await
            .unwrap(),
        json!("stored")
    );
    assert_eq!(
        store
            .get_driver()
            .get("preview", &Scope::from("bob"))
            .await
            .unwrap(),
        json!("resolved")
    );
    store.flush_cache().unwrap();
    assert_eq!(
        store.r#for("alice").value("preview").await.unwrap(),
        json!("temporary")
    );
    fixture.close().await;
}

#[test]
fn serialization_distinguishes_global_null_models_and_custom_values() {
    assert_eq!(Scope::Null.serialize(false), "__feature_null");
    assert_eq!(Scope::Global.serialize(false), "__feature_global");
    assert_eq!(Scope::from(123_i64).serialize(false), "123");
    assert_eq!(Scope::from("123").serialize(false), "123");
    let model = Scope::Model {
        class: "app::models::User".into(),
        key: "42".into(),
        morph: Some("user".into()),
    };
    assert_eq!(model.serialize(false), "app::models::User|42");
    assert_eq!(model.serialize(true), "user|42");
}

#[tokio::test]
async fn multi_scope_aggregation_matches_unmodified_pennant_php() {
    let reference: Value = serde_json::from_str(include_str!("fixtures/aggregation.json")).unwrap();
    assert_eq!(
        reference["commit"],
        "9046466feb0146b6223db8b8e9c589aeba23f7f0"
    );
    assert_eq!(reference["cases"].as_array().unwrap().len(), 2401);
    for case in reference["cases"].as_array().unwrap() {
        let driver = Arc::new(ArrayDriver::new());
        for (index, (feature, scope)) in [
            ("one", "left"),
            ("two", "left"),
            ("one", "right"),
            ("two", "right"),
        ]
        .into_iter()
        .enumerate()
        {
            driver
                .set(feature, &Scope::from(scope), case["values"][index].clone())
                .await
                .unwrap();
        }
        let store = Arc::new(Decorator::new("array", driver));
        let pending = store.r#for("left").r#for("right");
        let actual = json!([
            pending.all_are_active(&["one", "two"]).await.unwrap(),
            pending.some_are_active(&["one", "two"]).await.unwrap(),
            pending.all_are_inactive(&["one", "two"]).await.unwrap(),
            pending.some_are_inactive(&["one", "two"]).await.unwrap(),
        ]);
        assert_eq!(actual, case["expected"], "{case}");
    }
}

#[test]
fn scalar_scope_serialization_preserves_values_and_uses_neutral_sentinels() {
    let reference: Value = serde_json::from_str(include_str!("fixtures/scopes.json")).unwrap();
    assert_eq!(
        reference["commit"],
        "9046466feb0146b6223db8b8e9c589aeba23f7f0"
    );
    assert_eq!(Scope::Global.serialize(false), "__feature_global");
    for case in reference["cases"].as_array().unwrap() {
        let scope = match &case["scope"] {
            Value::Null => Scope::Null,
            Value::String(value) => Scope::from(value.clone()),
            Value::Number(value) => Scope::Number(value.clone()),
            other => panic!("invalid fixture scope: {other}"),
        };
        let expected = if case["scope"].is_null() {
            "__feature_null"
        } else {
            case["serialized"].as_str().unwrap()
        };
        assert_eq!(scope.serialize(false), expected, "{case}");
    }
}
