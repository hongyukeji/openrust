use openrust::{
    Application,
    contracts::{container::Container as _, foundation::Application as _},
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
    assert_eq!(
        app.handle_command(&["migrate".into(), "--force".into()])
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
