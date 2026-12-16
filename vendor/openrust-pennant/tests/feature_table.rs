use openrust::{
    config::features::{Features, Store},
    contracts::foundation::Application as _,
    database::{DatabaseManager, migrations::MigrationEntry},
    feature::{self, flag},
    foundation::configuration::Routing,
    routing::Router,
    testing::TestApp,
};
use openrust_pennant::PennantServiceProvider;
use serde_json::json;

mod application_migration {
    openrust::feature::table!();
}

const APPLICATION_MIGRATION: &str = "2026_01_01_000000_create_application_features";
const APPLICATION_MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
    "database/migrations/2026_01_01_000000_create_application_features.rs",
    &application_migration::Definition,
)];

#[flag]
fn can_preview() -> bool {
    true
}

fn app(database: &std::path::Path, migrations: &'static [MigrationEntry]) -> TestApp {
    TestApp::create(|builder| {
        builder
            .with_env("FEATURE_STORE", "database")
            .with_env("FEATURE_TEST_SQLITE", database.as_os_str().to_owned())
            .with_config(|_, env| {
                let database = env.get_utf8("FEATURE_TEST_SQLITE")?.unwrap();
                Ok([
                    ("app".into(), json!({"locale":"en"})),
                    ("database".into(), json!({"default":"test","connections":{"test":{"driver":"sqlite","database":database}}})),
                ].into())
            })
            .with_providers(vec![Box::new(PennantServiceProvider)])
            .with_migrations(migrations)
    }).unwrap()
}

async fn migration_names(app: &TestApp) -> Vec<String> {
    let manager = app.app().make::<DatabaseManager>().await.unwrap();
    manager
        .connection(None)
        .unwrap()
        .table("migrations")
        .pluck::<String>("migration")
        .await
        .unwrap()
}

#[tokio::test]
async fn artisan_uses_the_application_macro_and_preserves_existing_package_history() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("features.sqlite");
    std::fs::write(&path, []).unwrap();

    let mut legacy = app(&path, &[]);
    legacy
        .artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let legacy_names = migration_names(&legacy).await;
    assert_eq!(legacy_names.len(), 1);
    legacy
        .app()
        .scope(feature::active(can_preview))
        .await
        .unwrap();
    drop(legacy);

    let mut upgraded = app(&path, APPLICATION_MIGRATIONS);
    upgraded
        .artisan(["migrate", "--force"])
        .await
        .assert_successful();
    assert_eq!(migration_names(&upgraded).await, legacy_names);
    assert!(
        upgraded
            .app()
            .scope(feature::active(can_preview))
            .await
            .unwrap()
    );
    upgraded
        .artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
    assert!(migration_names(&upgraded).await.is_empty());

    upgraded
        .artisan(["migrate", "--force"])
        .await
        .assert_successful();
    assert_eq!(migration_names(&upgraded).await, [APPLICATION_MIGRATION]);
    assert!(
        upgraded
            .app()
            .scope(feature::active(can_preview))
            .await
            .unwrap()
    );
    upgraded
        .artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
    assert!(
        upgraded
            .app()
            .scope(feature::active(can_preview))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn testing_defaults_to_application_local_memory_without_a_database() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(vec![Box::new(PennantServiceProvider)])
            .with_route_files(Routing::default().api(|router: &mut Router| {
                router.get("/feature", || async {
                    feature::active(can_preview).await.map(openrust::http::Json)
                });
                Ok(())
            }))
    })
    .unwrap();
    app.get("/api/feature")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!(true));
    assert_eq!(
        app.app()
            .config()
            .unwrap()
            .section::<Features>()
            .unwrap()
            .store,
        Store::Memory
    );
}
