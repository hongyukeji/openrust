//! 安装器会重编同一路径的 main。一次只运行一个安装场景，跨场景共用 Cargo 缓存。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "webhook_install/live.rs"]
mod live;
#[path = "webhook_install/roundtrip.rs"]
mod roundtrip;
#[path = "../../support/docker_service.rs"]
pub mod service;
use acceptance::{Scratch, run, source, target_dir};
use live::Live;
use std::sync::Mutex;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
static MAIN: Mutex<()> = Mutex::new(());
const KINDS: [&str; 2] = ["client", "server"];
#[derive(Copy, Clone, PartialEq)]
enum Scenario {
    Client,
    Server,
    Publish,
    Roundtrip,
}
struct App {
    dir: PathBuf,
    db: db::Database,
    port: u16,
    config: PathBuf,
    binary: PathBuf,
    initial: PathBuf,
    target: PathBuf,
}
fn replace(path: &Path, from: &str, to: &str) {
    let text = fs::read_to_string(path).unwrap();
    assert_eq!(text.matches(from).count(), 1, "{path:?}");
    fs::write(path, text.replace(from, to)).unwrap()
}
fn output(cmd: &mut Command, ok: bool, timeout: u64) -> String {
    let logs = Scratch::new("install-log");
    let stdout = logs.path().join("out");
    let stderr = logs.path().join("err");
    let status = run(
        cmd.stdout(fs::File::create(&stdout).unwrap())
            .stderr(fs::File::create(&stderr).unwrap()),
        timeout,
    );
    let result = fs::read_to_string(stdout).unwrap();
    assert_eq!(
        status.success(),
        ok,
        "{result} {}",
        fs::read_to_string(stderr).unwrap()
    );
    result
}
fn defaults(text: &str) -> Vec<String> {
    let doc = text.parse::<toml_edit::DocumentMut>().unwrap();
    let mut features = doc["features"]
        .get("default")
        .map(|f| {
            f.as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    features.sort();
    features
}
fn key(env: &Path) -> String {
    let text = fs::read_to_string(env).unwrap();
    let [value] = text
        .lines()
        .filter(|s| s.starts_with("APP_KEY="))
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    assert!(value.contains("base64:"));
    value.to_owned()
}
impl App {
    fn configure(&self, c: &mut Command) {
        c.current_dir(&self.dir)
            .env("APP_BASE_PATH", &self.dir)
            .env("APP_DISABLED_RUNNERS", "queue,schedule,reverb,grpc")
            .env("CARGO_TARGET_DIR", &self.target)
            .env("APP_CONFIG_CACHE", &self.config)
            .env("APP_ROUTES_CACHE", self.dir.join("fixture-routes.json"));
        for key in [
            "APP_ENV",
            "DB_URL",
            "DB_DATABASE",
            "APP_KEY",
            "DB_CONNECTION",
            "APP_PORT",
            "APP_HOST",
            "APP_URL",
            "DATABASE_URL",
        ] {
            c.env_remove(key);
        }
    }
    fn cmd(&self) -> Command {
        let mut cmd = Command::new(&self.binary);
        self.configure(&mut cmd);
        cmd
    }
    fn cli(&self, args: &[&str]) -> String {
        output(self.cmd().arg("artisan").args(args), true, 240)
    }
    fn build(&self) {
        let mut build = acceptance::cargo();
        self.configure(&mut build);
        output(
            build.args(["build", "--locked", "--bin", "main"]),
            true,
            900,
        );
    }
    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.dir.join(file)).unwrap()
    }
    fn append(&self, file: &str, data: &str) {
        fs::write(self.dir.join(file), self.read(file) + data).unwrap();
    }
    fn tables(&self) -> BTreeSet<String> {
        self.db.column(&match self.db.driver{
 "sqlite"=>"SELECT name FROM sqlite_master WHERE type='table' AND name LIKE 'webhook_%'".into(),
 driver=>format!("SELECT table_name FROM information_schema.tables WHERE table_schema={} AND table_name LIKE 'webhook_%'",schema(driver))
 }).into_iter().collect()
    }
    fn publish(&self) {
        let migrations = self.dir.join("database/migrations");
        let mut files = BTreeMap::new();
        let publish = |kind: &str| {
            self.cli(&[
                "vendor:publish",
                &format!("--tag=webhook-{kind}-migrations"),
            ])
        };
        for kind in KINDS {
            let originals: Vec<_> = fs::read_dir(self.dir.join(format!(
                "vendor/openrust-webhook-{kind}/database/migrations"
            )))
            .unwrap()
            .map(|f| f.unwrap().path())
            .filter(|f| f.extension().is_some_and(|s| s == "rs"))
            .collect();
            assert!(!originals.is_empty());
            for file in &originals {
                assert!(!migrations.join(file.file_name().unwrap()).exists());
            }
            publish(kind);
            for file in originals {
                let dest = migrations.join(file.file_name().unwrap());
                let value = fs::read_to_string(file).unwrap()
                    + "\npub(crate) use self::MIGRATION as Definition;\n";
                assert_eq!(fs::read_to_string(&dest).unwrap(), value);
                assert!(files.insert(dest, value).is_none());
            }
        }
        let custom = migrations.join("2026_11_25_000001_create_webhook_calls_table.rs");
        let marker = "table.string(\"name\", 128);";
        replace(
            &custom,
            marker,
            &format!("{marker}\n            table.string(\"fixture_override\", 32).nullable();"),
        );
        *files.get_mut(&custom).unwrap() = fs::read_to_string(&custom).unwrap();
        for kind in KINDS {
            publish(kind);
        }
        for (file, data) in &files {
            assert_eq!(&fs::read_to_string(file).unwrap(), data);
        }
        let ledger = || {
            self.db
                .column("SELECT migration FROM migrations ORDER BY migration")
        };
        let columns = || {
            self.db.column(&match self.db.driver{
 "sqlite"=>"SELECT name FROM pragma_table_info('webhook_calls')".into(),
 driver=>format!("SELECT column_name FROM information_schema.columns WHERE table_schema={} AND table_name='webhook_calls'",schema(driver))
 })
        };
        let before = ledger();
        let names = files
            .keys()
            .map(|p| p.file_stem().unwrap().to_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        assert!(names.iter().all(|n| before.contains(n)));
        assert!(
            columns().contains(&"updated_at".into())
                && !columns().contains(&"fixture_override".into())
        );
        self.cli(&["migrate", "--force"]);
        assert_eq!(ledger(), before);
        self.build();
        self.cli(&["migrate", "--force"]);
        assert_eq!(ledger(), before);
        assert!(!columns().contains(&"fixture_override".into()));
        for kind in KINDS.into_iter().rev() {
            self.cli(&[
                "migrate:rollback",
                &format!("--path=vendor/openrust-webhook-{kind}/database/migrations"),
                "--force",
            ]);
        }
        assert!(self.tables().is_empty());
        let rolled = ledger();
        assert!(names.iter().all(|n| !rolled.contains(n)));
        self.cli(&["migrate", "--path=database/migrations", "--force"]);
        assert_eq!(ledger(), before);
        assert!(columns().contains(&"fixture_override".into()));
        self.cli(&["config:cache"]);
        self.cli(&["route:cache"]);
        Live::start(self, &mut self.cmd()).stop();
    }
    fn exercise(&self, scenario: Scenario) {
        let manifest = self.dir.join("Cargo.toml");
        let base = self.read("Cargo.toml");
        let mut defaults_expected = defaults(&base);
        assert!(!defaults_expected.iter().any(|s| s.starts_with("webhook-")));
        let selected: &[&str] = match scenario {
            Scenario::Client => &["client"],
            Scenario::Server => &["server"],
            _ => &KINDS,
        };
        self.append(
            "app/models/user.rs",
            "\n// existing application model customization\n",
        );
        let model = self.read("app/models/user.rs");
        fs::create_dir_all(self.dir.join("stubs")).unwrap();
        fs::write(
            self.dir.join("stubs/webhook_fixture.stub"),
            "existing application stub\n",
        )
        .unwrap();
        let routes = self.read("routes/web.rs");
        let config = |kind: &str| self.dir.join(format!("config/webhook_{kind}.rs"));
        let initial = |args: &[&str], ok: bool| {
            let mut cmd = Command::new(&self.initial);
            self.configure(&mut cmd);
            output(cmd.arg("artisan").args(args), ok, 900)
        };
        for kind in KINDS {
            assert!(!config(kind).exists());
            initial(&["config:show", &format!("webhook-{kind}")], false);
        }
        let env_file = self.dir.join(".env");
        assert!(!env_file.exists());
        let mut probe = Command::new("unused");
        self.db.configure(&mut probe);
        let db_vars = probe
            .get_envs()
            .filter_map(|(k, v)| {
                v.map(|s| {
                    format!(
                        "{}=\"{}\"\n",
                        k.to_str().unwrap(),
                        s.to_str().unwrap().replace('\\', "/")
                    )
                })
            })
            .collect::<String>();
        let port = self.port;
        fs::write(&env_file,format!("APP_ENV=testing\nAPP_KEY=\nAPP_HOST=127.0.0.1\nAPP_PORT={port}\nAPP_URL=http://localhost:{port}\n{db_vars}CACHE_STORE=file\nSESSION_DRIVER=array\nQUEUE_CONNECTION=database\nLOG_CHANNEL=stderr\nLOG_LEVEL=error\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&env_file, fs::Permissions::from_mode(0o600)).unwrap();
        }
        let dry = initial(
            &[
                "install:init",
                "--extensions=all",
                "--dry-run",
                "--no-interaction",
            ],
            true,
        );
        assert!(
            dry.contains("Selected extensions:")
                && !dry.contains("Webhook 接收")
                && !dry.contains("Webhook 发送")
        );
        let extensions = selected
            .iter()
            .map(|k| format!("webhook-{k}"))
            .collect::<Vec<_>>();
        let list = extensions.join(",");
        let selector = format!("--extensions={list}");
        let before = fs::read(&env_file).unwrap();
        let dry = initial(
            &["install:init", &selector, "--dry-run", "--no-interaction"],
            true,
        );
        assert!(dry.contains(&format!("Selected extensions: {list}.")));
        assert_eq!(fs::read_to_string(manifest).unwrap(), base);
        assert_eq!(fs::read(&env_file).unwrap(), before);
        assert!(self.tables().is_empty());
        let install = ["install:init", &selector, "--no-interaction"];
        initial(&install, true);
        defaults_expected.extend(extensions);
        defaults_expected.sort();
        assert_eq!(defaults(&self.read("Cargo.toml")), defaults_expected);
        let secret = key(&env_file);
        let tables = self.tables();
        assert_eq!(
            tables.contains("webhook_calls"),
            selected.contains(&"client")
        );
        assert_eq!(
            tables.contains("webhook_deliveries"),
            selected.contains(&"server")
        );
        self.cli(&["package:discover"]);
        let mut customized = BTreeMap::new();
        for kind in KINDS {
            let enabled = selected.contains(&kind);
            output(
                self.cmd()
                    .args(["artisan", "config:show", &format!("webhook-{kind}")]),
                enabled,
                240,
            );
            if enabled {
                let publish =
                    || self.cli(&["vendor:publish", &format!("--tag=webhook-{kind}-config")]);
                publish();
                let reference = self.read(&format!(
                    "vendor/openrust-webhook-{kind}/config/webhook_{kind}.rs"
                ));
                let file = config(kind);
                assert_eq!(fs::read_to_string(&file).unwrap(), reference);
                let updated = reference + "\n// existing application configuration\n";
                fs::write(&file, &updated).unwrap();
                customized.insert(file, updated);
                publish();
            }
        }
        self.cli(&["config:cache"]);
        self.cli(&["route:cache"]);
        Live::start(self, &mut self.cmd()).stop();
        let count = || self.db.column("SELECT COUNT(*) FROM migrations");
        let old = count();
        output(self.cmd().arg("artisan").args(install), true, 900);
        assert_eq!(self.tables(), tables);
        assert_eq!(key(&env_file), secret);
        assert_eq!(self.read("app/models/user.rs"), model);
        assert_eq!(
            self.read("stubs/webhook_fixture.stub"),
            "existing application stub\n"
        );
        assert_eq!(self.read("routes/web.rs"), routes);
        for (file, value) in customized {
            assert_eq!(fs::read_to_string(file).unwrap(), value);
        }
        assert_eq!(count(), old);
        match scenario {
            Scenario::Publish => self.publish(),
            Scenario::Roundtrip => roundtrip::verify(self),
            _ => {}
        }
    }
}
fn schema(driver: &str) -> &'static str {
    match driver {
        "mysql" => "DATABASE()",
        "pgsql" => "current_schema()",
        _ => unreachable!(),
    }
}
fn scenario(driver: &'static str, mode: Scenario) {
    let scratch = Scratch::new("webhook-install");
    let dir = scratch.application(&source());
    let target = if cfg!(windows) {
        dir.join("target/artisan-rebuild")
    } else {
        target_dir()
    };
    let initial = scratch
        .path()
        .join(format!("initial{}", env::consts::EXE_SUFFIX));
    let app = App {
        port: TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port(),
        db: db::Database::new(driver, scratch.path()),
        config: dir.join("fixture-config.json"),
        binary: target
            .join("debug")
            .join(format!("main{}", env::consts::EXE_SUFFIX)),
        initial,
        dir,
        target,
    };
    app.build();
    fs::copy(&app.binary, &app.initial).unwrap();
    app.exercise(mode);
}
macro_rules! matrix {
    ($name:ident,$mode:ident) => {
        mod $name {
            use super::*;
            #[test]
            fn sqlite() {
                let _guard = MAIN.lock().unwrap_or_else(|e| e.into_inner());
                scenario("sqlite", Scenario::$mode)
            }
            #[test]
            fn mysql() {
                let _guard = MAIN.lock().unwrap_or_else(|e| e.into_inner());
                db::isolated(concat!(stringify!($name), "::mysql"), "mysql", || {
                    scenario("mysql", Scenario::$mode)
                })
            }
            #[test]
            fn postgres() {
                let _guard = MAIN.lock().unwrap_or_else(|e| e.into_inner());
                db::isolated(concat!(stringify!($name), "::postgres"), "postgres", || {
                    scenario("pgsql", Scenario::$mode)
                })
            }
        }
    };
}
matrix!(client, Client);
matrix!(server, Server);
matrix!(publish, Publish);
matrix!(roundtrip_install, Roundtrip);
