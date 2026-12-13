use openrust::{
    Application,
    contracts::{container::Container as _, foundation::Application as _},
    database::eloquent::factories::{Faker, fake},
    database::{Connection, DatabaseManager},
    support::facades::Config,
    testing::MakesHttpRequests,
};

fn database(app: &Application) -> Connection {
    app.container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap()
}

#[cfg(feature = "inertia")]
#[tokio::test]
async fn starter_inertia_pages_share_the_application_name_and_session_status() {
    use serde_json::{Value, json};

    let public = std::env::temp_dir().join(openrust::support::Str::random(20));
    let app = app::testing::configure()
        .with_envs([
            ("APP_NAME", "Inertia starter"),
            ("APP_PUBLIC_PATH", public.to_str().unwrap()),
            ("INERTIA_HOME", "true"),
        ])
        .create()
        .unwrap();

    for (path, code, component, session, status) in [
        (
            "/",
            200,
            "Welcome",
            json!({"status": "Saved"}),
            json!("Saved"),
        ),
        (
            "/missing-page",
            404,
            "Error",
            json!({"status": "Notice"}),
            json!("Notice"),
        ),
        ("/", 200, "Welcome", json!({"status": 123}), Value::Null),
        ("/", 200, "Welcome", json!({}), Value::Null),
    ] {
        let response = MakesHttpRequests::get(&app, path)
            .header("x-inertia", "true")
            .header("accept", "text/html")
            .with_session(session)
            .await;
        response.assert_status(code);
        let page = response.json();
        assert_eq!(page["component"], component);
        assert_eq!(page["props"]["name"], "Inertia starter");
        assert_eq!(page["props"]["status"], status);
    }
}

#[cfg(feature = "inertia")]
#[tokio::test]
async fn starter_inertia_welcome_localizes_links_and_reports_the_framework_version() {
    let public = std::env::temp_dir().join(openrust::support::Str::random(20));
    let app = app::testing::configure()
        .with_envs([
            ("APP_PUBLIC_PATH", public.to_str().unwrap()),
            ("APP_FALLBACK_LOCALE", "zh-Hans"),
            ("INERTIA_HOME", "true"),
        ])
        .create()
        .unwrap();
    let repository = Application::REPOSITORY;

    for (locale, docs_locale, direction, deployment) in [
        ("zh-Hans", "zh-Hans", "ltr", "部署指南"),
        ("ar", "en", "rtl", "دليل النشر"),
    ] {
        let response = MakesHttpRequests::get(&app, "/")
            .header("x-inertia", "true")
            .header("accept", "text/html")
            .header("accept-language", locale)
            .await;
        response
            .assert_ok()
            .assert_header("content-language", locale);
        let page = response.json();
        assert_eq!(page["component"], "Welcome");
        let props = &page["props"];
        assert_eq!(props["direction"], direction);
        assert_eq!(props["deployment"], deployment);
        assert_eq!(props["sourceUrl"], repository);
        assert_eq!(props["frameworkVersion"], Application::VERSION);
        let docs_root = format!("{repository}/blob/master/docs/{docs_locale}");
        assert_eq!(props["documentationUrl"], format!("{docs_root}/README.md"));
        assert_eq!(
            props["deploymentUrl"],
            format!("{docs_root}/getting-started/deployment.md")
        );
    }
}

#[openrust::test]
async fn starter_factory_shares_the_http_and_artisan_application(app: Application) {
    assert_eq!(Config::string("app.env").unwrap(), "testing");
    assert_eq!(Config::string("session.driver").unwrap(), "array");
    assert_eq!(Config::string("queue.default").unwrap(), "sync");
    assert_eq!(Config::string("database.default").unwrap(), "sqlite");
    assert_eq!(
        Config::string("database.connections.sqlite.database").unwrap(),
        ":memory:"
    );
    assert!(
        Config::get("database.connections.sqlite.url")
            .unwrap()
            .unwrap()
            .is_null()
    );

    MakesHttpRequests::get(&app, "/up").await.assert_ok();
    for table in ["users", "cache", "jobs"] {
        assert!(
            database(&app)
                .get_schema_builder()
                .has_table(table)
                .await
                .unwrap()
        );
    }
    assert_eq!(
        app.handle_command(&["migrate:status".into()])
            .await
            .unwrap(),
        0
    );
}

fn custom() -> Application {
    app::testing::configure()
        .with_env("APP_NAME", "Configured test")
        .create()
        .unwrap()
}

#[openrust::test(app = custom)]
async fn explicit_factory_uses_an_independent_database(app: Application) {
    assert_eq!(Config::string("app.name").unwrap(), "Configured test");
    let mut other = app::testing::create();
    other.boot().await.unwrap();
    let connection = database(&app);
    connection
        .statement("create table test_marker (id integer)", &[])
        .await
        .unwrap();
    assert_eq!(
        connection
            .select(
                "select name from sqlite_master where name = 'test_marker'",
                &[]
            )
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        database(&other)
            .select(
                "select name from sqlite_master where name = 'test_marker'",
                &[]
            )
            .await
            .unwrap()
            .is_empty()
    );
}

#[openrust::test]
async fn starter_factory_generates_reproducible_faker_data(_app: Application) {
    let faker = fake(Some("en")).unwrap();
    let expected = Faker::new("en").unwrap();
    // FNV-1a 对 starter_testing::starter_factory_generates_reproducible_faker_data 的结果。
    expected.seed(0xba3d_4c0c_1596_5a70);
    for _ in 0..8 {
        assert_eq!(faker.uuid(), expected.uuid());
    }
    faker.seed(42);
    expected.seed(42);
    assert_eq!(fake(Some("en")).unwrap().uuid(), expected.uuid());
}
