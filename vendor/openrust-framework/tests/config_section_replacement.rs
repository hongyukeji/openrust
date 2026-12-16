use openrust::{
    config::{
        ConfigError, Environment,
        database::{ConnectionConfig, Database, Host, Source, SqliteOptions},
    },
    contracts::foundation::Application as _,
    database::eloquent::{CreateBuilder, Model, ModelMetadata, ModelState, casts::AttributeCast},
    foundation::configuration::Routing,
    support::facades::{Db, Route},
    testing::TestApp,
};
use serde_json::{Value, json};

const CLOUD_ENV: &str = "MANAGED_CLOUD";
const PLATFORM_CLOUD_ENV: &str = "LARAVEL_CLOUD";

struct PrecisionModel(ModelState);

impl Model for PrecisionModel {
    type Key = i64;
    type Create = CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static METADATA: ModelMetadata =
            ModelMetadata::new("precision_models").date_format("%Y-%m-%d %H:%M:%S%.6f");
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

    fn casts() -> &'static [(&'static str, AttributeCast)] {
        &[("published_at", AttributeCast::DateTime)]
    }
}

#[openrust::config::section(key = "api")]
fn api(environment: &Environment) -> Result<Value, ConfigError> {
    Ok(json!({ "prefix": environment.get_utf8("SECTION_REPLACEMENT_PREFIX")?.unwrap_or("v2") }))
}

#[openrust::config::section(key = "database")]
fn database(environment: &Environment) -> Result<Database, ConfigError> {
    let mut section = Database::from_env(environment)?;
    section
        .add_connection(
            "primary",
            ConnectionConfig::sqlite(SqliteOptions::new())
                .initialize("PRAGMA user_version = 37")
                .max_connections(1),
        )
        .add_connection(
            "reporting",
            ConnectionConfig::new("sqlite:report.sqlite?mode=rwc")
                .initialize("PRAGMA user_version = 12")
                .max_connections(4),
        )
        .apply_env(environment)?;
    Ok(section)
}

#[tokio::test]
async fn typed_database_section_drives_http_and_artisan() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                    (
                        "database".into(),
                        json!({"default":"obsolete","connections":{}}),
                    ),
                ]
                .into())
            })
            .discover_services(env!("CARGO_CRATE_NAME"))
            .with_route_files(Routing::default().api(|| {
                Route::get("/database-probe", || async {
                    let primary = Db::default_connection().unwrap();
                    let reporting = Db::connection(Some("reporting")).unwrap();
                    assert_eq!(primary.get_name(), "primary");
                    assert_eq!(primary.get_config("max_connections"), Some(json!(2)));
                    assert_eq!(primary.get_config("sticky"), Some(json!(false)));
                    assert_eq!(primary.get_config("time_precision"), Some(json!(3)));
                    assert_eq!(reporting.get_config("max_connections"), Some(json!(4)));
                    assert_eq!(reporting.get_config("sticky"), Some(json!(true)));
                    assert_eq!(reporting.get_config("time_precision"), Some(json!(6)));
                    let mut schema = primary.get_schema_builder();
                    schema
                        .create("precision_models", |table| {
                            table.id();
                            table.timestamps();
                            table.date_time("published_at", Some(6)).nullable();
                        })
                        .await
                        .unwrap();
                    PrecisionModel::query_on(&primary)
                        .create(Default::default())
                        .await
                        .unwrap();
                    assert_eq!(
                        primary
                            .scalar("select created_at from precision_models", &[])
                            .await
                            .unwrap(),
                        "2024-03-02 04:05:06.987000".into()
                    );
                    let mut detached = PrecisionModel::from_state(ModelState::default());
                    detached
                        .set_attribute_value("published_at", "1969-12-31T23:59:59.999999Z")
                        .unwrap();
                    assert!(detached.save().await.unwrap());
                    assert_eq!(
                        detached.get_raw_original("published_at"),
                        Some(&"1969-12-31 23:59:59.999000".into())
                    );
                    detached
                        .set_attribute_value("published_at", "1969-12-31T23:59:59.999999Z")
                        .unwrap();
                    assert!(!detached.is_dirty().unwrap());
                    let rows = PrecisionModel::query_on(&primary)
                        .fill_for_insert(vec![
                            [("published_at".into(), "2003-02-01T04:05:06.987999Z".into())].into(),
                        ])
                        .await
                        .unwrap();
                    primary
                        .table("precision_models")
                        .insert(&rows)
                        .await
                        .unwrap();
                    let dates = primary
                        .table("precision_models")
                        .r#where_not_null("published_at")
                        .order_by("id")
                        .pluck::<String>("published_at")
                        .await
                        .unwrap();
                    assert_eq!(
                        dates.as_slice(),
                        ["1969-12-31 23:59:59.999000", "2003-02-01 04:05:06.987000"]
                    );
                    assert_eq!(
                        primary.scalar("PRAGMA user_version", &[]).await.unwrap(),
                        37.into()
                    );
                    assert_eq!(
                        reporting.scalar("PRAGMA user_version", &[]).await.unwrap(),
                        12.into()
                    );
                    "typed database"
                })?;
                Ok(())
            }))
    })
    .unwrap();
    app.travel_to(openrust::support::Date::from_utc(
        "2024-03-02T04:05:06.987999999Z".parse().unwrap(),
        openrust::support::Date::timezone("UTC").unwrap(),
    ));
    std::fs::write(app.root().join(".env"),
        "DB_CONNECTION=primary\nDATABASE_URL=sqlite:override.sqlite?mode=rwc\nDB_MAX_CONNECTIONS=2\nDB_STICKY=false\nDB_TIME_PRECISION=3\n",
    ).unwrap();
    app.get("/v2/database-probe")
        .await
        .unwrap()
        .assert_see_html("typed database");
    assert!(app.root().join("override.sqlite").is_file());
    assert!(app.root().join("report.sqlite").is_file());
    let output = app.artisan(["config:show", "database"]).await;
    output.assert_successful();
    assert!(output.stdout.contains("primary"));
    assert!(output.stdout.contains("reporting"));
}

#[test]
fn typed_database_environment_validates_before_changing_the_default_connection() {
    let empty: Environment = std::iter::empty::<(&str, &str)>().collect();
    let mut section = Database::from_env(&empty).unwrap();
    assert_eq!(section.default, "postgres");
    assert!(section.connections.is_empty());
    let overridden: Environment = [
        (
            "DATABASE_URL",
            "postgres://user:fixture-secret@localhost/app",
        ),
        ("DB_MAX_CONNECTIONS", "0"),
    ]
    .into_iter()
    .collect();
    assert!(matches!(
        section.apply_env(&overridden),
        Err(ConfigError::InvalidType { key, .. }) if key == "DB_MAX_CONNECTIONS"
    ));
    assert!(section.connections.is_empty());
    let valid: Environment = [
        (
            "DATABASE_URL",
            "postgres://user:fixture-secret@localhost/app",
        ),
        ("DB_MAX_CONNECTIONS", "3"),
    ]
    .into_iter()
    .collect();
    section.apply_env(&valid).unwrap();
    assert_eq!(section.connections["postgres"].max_connections, 3);
    assert!(!format!("{section:?}").contains("fixture-secret"));
}

#[test]
fn typed_database_normalizes_only_cloud_url_credentials() {
    let invalid = [(CLOUD_ENV, "unknown")].into_iter().collect();
    assert!(Database::from_env(&invalid).is_err());
    for scheme in ["postgres", "postgresql", "mysql", "mariadb", "sqlsrv"] {
        let input = format!("{scheme}://new+user:a%2Bb+c@localhost/db+name?app=tag+name");
        let expected = if scheme == "sqlsrv" {
            input.clone()
        } else {
            format!("{scheme}://new%20user:a%2Bb%20c@localhost/db+name?app=tag+name")
        };
        for (enabled, expected) in ["1", "true", "YES", "On", "(true)", "TRUE", "'1'", "\"yes\""]
            .into_iter()
            .map(|flag| (flag, expected.as_str()))
            .chain(
                [
                    "0", "false", "NO", "Off", "(false)", "", "NULL", "(null)", "empty", "(empty)",
                ]
                .into_iter()
                .map(|flag| (flag, input.as_str())),
            )
        {
            let environment = [
                (CLOUD_ENV, enabled),
                ("DATABASE_URL", input.as_str()),
                ("DB_WRITE_URL", input.as_str()),
            ]
            .into_iter()
            .collect();
            let section = Database::from_env(&environment).unwrap();
            let connection = &section.connections["postgres"];
            assert!(matches!(&connection.source, Source::Url(url) if url == expected));
            assert!(matches!(
                connection.write.as_ref().unwrap().hosts.as_slice(),
                [Host::Url(url)] if url == &input
            ));
        }
    }
}

#[tokio::test]
async fn typed_database_cloud_url_authenticates_over_http() {
    let Ok(url) = std::env::var("TEST_DATABASE_CLOUD_URL") else {
        assert!(std::env::var_os("REQUIRE_DATABASE_CLOUD").is_none());
        return;
    };
    for suffix in ["", "&native_driver=true"] {
        for (managed, platform, cloud) in [
            (Some("1"), Some("0"), true),
            (Some("0"), Some("1"), false),
            (None, Some("1"), true),
            (None, None, false),
        ] {
            let mut app = TestApp::create(|builder| {
                builder
                    .with_config(|_, _| {
                        Ok([("app".into(), json!({"locale":"en","fallback_locale":"en"}))].into())
                    })
                    .discover_services(env!("CARGO_CRATE_NAME"))
                    .with_route_files(Routing::default().api(|| {
                        Route::get("/cloud-database", || async {
                            let db = Db::default_connection().unwrap();
                            let (sql, expected) = if db.get_driver_name() == "pgsql" {
                                (
                                    "select current_database() || '/' || current_setting('application_name')",
                                    "fixture+cloud/cloud+consumer",
                                )
                            } else {
                                ("select database()", "fixture+cloud")
                            };
                            match db.scalar(sql, &[]).await {
                                Ok(name) => {
                                    assert_eq!(name, expected.into());
                                    "cloud database connected"
                                }
                                Err(_) => "cloud database rejected",
                            }
                        })?;
                        Ok(())
                    }))
            })
            .unwrap();
            let mut dotenv = format!("DATABASE_URL={url}{suffix}\n");
            if let Some(value) = managed {
                dotenv.push_str(&format!("{CLOUD_ENV}={value}\n"));
            }
            if let Some(value) = platform {
                dotenv.push_str(&format!("{PLATFORM_CLOUD_ENV}={value}\n"));
            }
            std::fs::write(app.root().join(".env"), dotenv).unwrap();
            let result = app.get("/v2/cloud-database").await.unwrap();
            result.assert_see_html(if cloud {
                "cloud database connected"
            } else {
                "cloud database rejected"
            });
        }
    }
}

#[tokio::test]
async fn typed_database_endpoint_environment_drives_http_and_artisan() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"locale":"en","fallback_locale":"en"}))].into())
            })
            .discover_services(env!("CARGO_CRATE_NAME"))
            .with_route_files(Routing::default().api(|| {
                Route::get("/endpoint-probe", || async {
                    let connection = Db::default_connection().unwrap();
                    let writer = Db::connection(Some("primary::write")).unwrap();
                    for (connection, expected) in
                        [(connection, "reader.sqlite"), (writer, "writer.sqlite")]
                    {
                        let file = connection
                            .scalar(
                                "select file from pragma_database_list where name = 'main'",
                                &[],
                            )
                            .await
                            .unwrap();
                        let openrust::database::Value::Text(file) = file else {
                            panic!("未返回 SQLite 文件路径");
                        };
                        assert_eq!(file.rsplit(['/', '\\']).next(), Some(expected));
                    }
                    "read and write"
                })?;
                Ok(())
            }))
    })
    .unwrap();
    std::fs::write(app.root().join(".env"),
        "DB_CONNECTION=primary\nDATABASE_URL=sqlite:base.sqlite?mode=rwc\nDB_READ_HOSTS=sqlite://reader.sqlite?mode=rwc\nDB_WRITE_URL=sqlite:writer.sqlite?mode=rwc\n",
    ).unwrap();
    app.get("/v2/endpoint-probe")
        .await
        .unwrap()
        .assert_see_html("read and write");
    assert!(app.root().join("reader.sqlite").is_file());
    assert!(app.root().join("writer.sqlite").is_file());
    assert!(!app.root().join("base.sqlite").exists());
    let output = app.artisan(["config:show", "database"]).await;
    output.assert_successful();
    assert!(output.stdout.contains("reader.sqlite"));
    assert!(output.stdout.contains("writer.sqlite"));
}

#[tokio::test]
async fn section_replacement_updates_http_routing_and_artisan_configuration() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                    ("api".into(), json!({"prefix":"original","unused":true})),
                ]
                .into())
            })
            .discover_services(env!("CARGO_CRATE_NAME"))
            .with_route_files(Routing::default().api(|| {
                Route::get("/probe", || async { "replacement" })?;
                Ok(())
            }))
    })
    .unwrap();
    std::fs::write(app.root().join(".env"), "SECTION_REPLACEMENT_PREFIX=v2\n").unwrap();
    app.get("/v2/probe")
        .await
        .unwrap()
        .assert_see_html("replacement");
    app.get("/original/probe")
        .await
        .unwrap()
        .assert_status(http::StatusCode::NOT_FOUND);
    assert_eq!(
        app.app().config().unwrap().get("api"),
        Some(json!({"prefix":"v2"}))
    );
    let output = app.artisan(["config:show", "api"]).await;
    output.assert_successful();
    assert!(output.stdout.contains("v2"), "{}", output.stdout);
}
