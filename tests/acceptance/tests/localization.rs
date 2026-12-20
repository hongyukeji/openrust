//! 真实的应用入口、文件词条、数据库词条和可选翻译驱动。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;

use acceptance::{Scratch, run, source};
use http::Server;
use serde_json::{Value, json};
use std::{env, fs, path::PathBuf, process::Command, sync::OnceLock};

fn binary(name: &str) -> PathBuf {
    static PROGRAMS: OnceLock<Vec<Value>> = OnceLock::new();
    let records = PROGRAMS.get_or_init(|| {
        artifacts::build(&[
            "test",
            "--no-run",
            "--offline",
            "--features",
            "translate,localization-database",
            "--test",
            "translate_app",
            "--test",
            "localization_database_app",
        ])
    });
    artifacts::binary(records, name)
}

struct App {
    dir: Scratch,
    bin: PathBuf,
    settings: Vec<(&'static str, String)>,
}
impl App {
    fn new(binary: &str, driver: &str) -> Self {
        let dir = Scratch::new("lang-app");
        let mut settings = vec![("DB_CONNECTION", driver.to_owned())];
        if driver == "sqlite" {
            let db = dir.path().join("app.sqlite");
            fs::File::create_new(&db).unwrap();
            settings.push(("DB_DATABASE", db.to_str().unwrap().into()));
        }
        Self {
            dir,
            bin: self::binary(binary),
            settings,
        }
    }
    fn path(&self, path: &str) -> PathBuf {
        self.dir.path().join(path)
    }
    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.bin);
        cmd.current_dir(self.dir.path())
            .env_remove("DB_URL")
            .env_remove("DATABASE_URL")
            .env_remove("TRANSLATE_DRIVER")
            .env_remove("TRANSLATE_TEST_LABEL")
            .env_remove("TRANSLATE_TEST_PROFILES")
            .env("APP_BASE_PATH", self.dir.path())
            .env("APP_ENV", "production")
            .env("APP_DEBUG", "false")
            .env(
                "APP_KEY",
                "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            )
            .env("APP_DISABLED_RUNNERS", "queue,schedule,reverb,grpc")
            .env("SESSION_DRIVER", "array")
            .env("CACHE_STORE", "array")
            .env("LOG_CHANNEL", "null")
            .env("DB_PREFIX", "")
            .env("QUEUE_CONNECTION", "database")
            .env("APP_CONFIG_CACHE", self.path("config.json"))
            .envs(self.settings.iter().map(|(k, v)| (*k, v)));
        cmd
    }
    fn artisan(&self, args: &[&str], extra: &[(&str, &str)], code: i32) -> String {
        let stdout = self.path("stdout");
        let stderr = self.path("stderr");
        let status = run(
            self.command()
                .args(["artisan", "--no-ansi"])
                .args(args)
                .envs(extra.iter().copied())
                .stdout(fs::File::create(&stdout).unwrap())
                .stderr(fs::File::create(&stderr).unwrap()),
            45,
        );
        let err = fs::read_to_string(stderr).unwrap();
        assert_eq!(status.code(), Some(code), "{args:?}: {err}");
        if code == 0 {
            fs::read_to_string(stdout).unwrap()
        } else {
            err
        }
    }
    fn work(&self, job: &[&str], settings: &[(&str, &str)]) -> Value {
        let receipt = self.path("worker.json");
        assert!(!receipt.exists());
        let mut queue = job.to_vec();
        queue.push(receipt.to_str().unwrap());
        self.artisan(&queue, settings, 0);
        self.artisan(
            &["queue:work", "database", "--stop-when-empty", "--sleep=0"],
            settings,
            0,
        );
        serde_json::from_slice(&fs::read(receipt).unwrap()).unwrap()
    }
}
fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}
fn get(server: &Server, path: &str) -> Value {
    let reply = server.send("GET", path, "*/*", None);
    assert_eq!(reply.status(), 200, "{path}");
    parse(&reply.body)
}

#[test]
fn translate() {
    fn app(label: Option<&str>) -> App {
        let mut app = App::new("translate_app", "sqlite");
        if let Some(label) = label {
            app.settings.extend([
                ("TRANSLATE_DRIVER", "personal".into()),
                ("TRANSLATE_TEST_LABEL", label.into()),
            ]);
        }
        app
    }
    let first = app(Some("first"));
    let second = app(Some("second"));
    let empty = app(None);
    let expected = |label: &str| json!({"default":format!("{label}:en-US: 你好 "),"named":"office:fr:你好","source":"zh-Hans"});
    {
        let [a, b, e] = [&first, &second, &empty]
            .map(|app| Server::launch(app.command().env("TRANSLATE_TEST_HTTP", "1")));
        let lang = "/api/translate/lang";
        for server in [&a, &b, &e] {
            assert_eq!(server.send("GET", "/up", "*/*", None).status(), 200);
            assert_eq!(
                get(server, lang),
                json!({"text":"translate.missing","requests":0})
            );
        }
        assert_eq!(get(&a, "/api/translate/probe"), expected("first"));
        assert_eq!(get(&b, "/api/translate/probe"), expected("second"));
        for server in [&a, &b] {
            assert_eq!(get(server, lang)["requests"], 2);
        }
        assert_eq!(get(&e, lang)["requests"], 0);
    }
    let query = ["translate:test"];
    assert_eq!(parse(&first.artisan(&query, &[], 0)), expected("first"));
    assert!(
        empty
            .artisan(&query, &[], 1)
            .contains("未配置默认文本翻译服务")
    );
    first.artisan(&["vendor:publish", "--tag=translate-config"], &[], 0);
    assert!(first.path("config/translate.rs").is_file());
    first.artisan(&["migrate", "--force"], &[], 0);
    first.artisan(&["config:cache"], &[], 0);
    let config = fs::read_to_string(first.path("config.json")).unwrap();
    assert!(config.contains("\"translate\"") && !config.contains("你好"));
    let changes = [
        ("TRANSLATE_TEST_LABEL", "overridden"),
        ("TRANSLATE_DRIVER", "missing"),
    ];
    assert_eq!(
        parse(&first.artisan(&query, &changes, 0)),
        expected("first")
    );
    assert_eq!(first.work(&query, &changes), expected("first"));
    first.artisan(&["config:clear"], &[], 0);
    assert_eq!(
        parse(&first.artisan(&query, &[("TRANSLATE_TEST_LABEL", "updated")], 0)),
        expected("updated")
    );
}

fn database(driver: &str) {
    let mut app = App::new("localization_database_app", driver);
    app.settings.extend([
        ("APP_LOCALE", "en".into()),
        ("APP_FALLBACK_LOCALE", "en".into()),
        ("DB_MASK_BINDINGS", "true".into()),
    ]);
    if driver != "sqlite" {
        let (key, port, prefix) = match driver {
            "mysql" => ("MYSQL", 3306, "mysql://root:"),
            "pgsql" => ("POSTGRES", 5432, "postgresql://acceptance:"),
            _ => unreachable!(),
        };
        assert_eq!(env::var(format!("REQUIRE_{key}")).as_deref(), Ok("1"));
        let id = env::var(format!("ACCEPTANCE_{key}_CONTAINER")).unwrap();
        assert!(
            service::inspect(&id, "Config.Labels")["org.openrust.acceptance.run"]
                .as_str()
                .is_some_and(|s| !s.is_empty())
        );
        service::check_tmpfs(&id);
        let address = service::address(&id, port);
        let url = env::var(format!("TEST_{key}_URL")).unwrap();
        assert!(
            url.starts_with(prefix) && url.ends_with(&format!("@{address}/acceptance_fixture"))
        );
        app.settings.push(("DB_URL", url));
    }
    for (path, data) in [
        (
            "lang/fr/messages.json",
            json!({"title":"File title","only_file":"File only","empty":"File nonempty"}),
        ),
        (
            "lang/en/messages.json",
            json!({"fallback":"Fallback language"}),
        ),
        (
            "lang/fr.json",
            json!({"Fixture literal.":"Phrase fichier."}),
        ),
    ] {
        let file = app.path(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, data.to_string()).unwrap();
    }
    let expected = |title: &str| {
        let file = title == "File title";
        json!({
            "title":title,"only_file":"File only","fallback":"Fallback language",
            "empty":if file{"File nonempty"}else{""},
            "literal":if file{"Phrase fichier."}else{"Phrase SQL."}
        })
    };
    let uncached = app.path("uncached.json");
    let off = [
        ("L10N_ENABLED", "0"),
        ("APP_CONFIG_CACHE", uncached.to_str().unwrap()),
    ];
    let on = [("L10N_ENABLED", "1")];
    let cli = |args: &[&str]| app.artisan(args, &off, 0);
    let query = ["localization:test"];
    assert_eq!(parse(&cli(&query)), expected("File title"));
    assert!(app.artisan(&query, &on, 1).contains("无法加载应用词条"));
    let publish = ["vendor:publish", "--tag=localization-database-migrations"];
    let files = || {
        let mut migrations = fs::read_dir(app.path("database/migrations"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                p.file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .ends_with("_create_language_lines_table.rs")
            });
        let one = migrations.next().unwrap();
        assert!(migrations.next().is_none());
        one
    };
    cli(&publish);
    let migration = files();
    assert_eq!(
        fs::read(&migration).unwrap(),
        fs::read(
            source().join(
                "vendor/openrust-localization-database/stubs/create_language_lines_table.stub"
            )
        )
        .unwrap()
    );
    cli(&publish);
    assert_eq!(files(), migration);
    cli(&["migrate", "--force"]);
    assert!(cli(&["migrate:status"]).contains(migration.file_stem().unwrap().to_str().unwrap()));
    cli(&["lang:publish"]);
    assert!(app.path("lang/fr/validation.json").is_file());
    cli(&["localization:test", "seed", "SQL first"]);
    assert_eq!(parse(&app.artisan(&query, &on, 0)), expected("SQL first"));
    {
        let server = Server::launch(app.command().envs(on).env("L10N_FIXTURE_HTTP", "1"));
        let show = "/api/localization/show";
        let refresh = "/api/localization/refresh";
        assert_eq!(get(&server, show), expected("SQL first"));
        cli(&["localization:test", "invalid", "Not published"]);
        assert_eq!(server.send("GET", refresh, "*/*", None).status(), 500);
        assert_eq!(get(&server, show), expected("SQL first"));
        cli(&["localization:test", "clean"]);
        assert_eq!(get(&server, refresh), expected("File title"));
        cli(&["localization:test", "seed", "SQL second"]);
        assert_eq!(get(&server, show), expected("File title"));
        assert_eq!(get(&server, refresh), expected("SQL second"));
    }
    app.artisan(&["config:cache"], &on, 0);
    let config = fs::read_to_string(app.path("config.json")).unwrap();
    assert!(config.contains("\"resources\"") && !config.contains("SQL second"));
    cli(&["localization:test", "seed", "SQL third"]);
    let cached = [("L10N_ENABLED", "0")];
    assert_eq!(
        parse(&app.artisan(&query, &cached, 0)),
        expected("SQL third")
    );
    assert_eq!(
        app.work(&["localization:test", "queue"], &cached),
        expected("SQL third")
    );
    assert_eq!(parse(&cli(&query)), expected("File title"));
}
#[test]
fn sqlite() {
    database("sqlite");
}

fn isolated(test: &str, driver: &str) {
    if env::var("LOCALIZATION_ISOLATED_CASE").as_deref() == Ok(test) {
        database(driver);
        return;
    }
    let log = Scratch::new("localization-db");
    let output = log.path().join("result");
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("py");
        c.arg("-3");
        c
    } else {
        Command::new("python3")
    };
    let status = run(
        cmd.current_dir(source())
            .args([
                "-B",
                &format!("scripts/fixtures/{test}_acceptance.py"),
                "--",
            ])
            .arg(env::current_exe().unwrap())
            .args(["--exact", test, "--nocapture"])
            .env("LOCALIZATION_ISOLATED_CASE", test)
            .stdout(fs::File::create_new(&output).unwrap()),
        900,
    );
    let result = fs::read_to_string(output).unwrap();
    print!("{result}");
    assert!(status.success() && result.contains("test result: ok. 1 passed; 0 failed; 0 ignored;"));
}
#[test]
fn mysql() {
    isolated("mysql", "mysql");
}
#[test]
fn postgres() {
    isolated("postgres", "pgsql");
}

#[path = "../../support/http_fixture.rs"]
mod fixture;
#[path = "localization/protocol/mod.rs"]
mod protocol;
