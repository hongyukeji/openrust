//! 验证干净应用的真实完整安装。外部数据库和缓存由夹具预备，安装器不应自行调用 Docker。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/installed_sources.rs"]
mod installed;
#[path = "install_full/process.rs"]
mod process;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "install_full/users.rs"]
mod users;
use acceptance::{Scratch, source};
use process::Replica;
use std::{
    collections::BTreeSet,
    env, fs,
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};
use toml_edit::DocumentMut;
use uuid::Uuid;

static LOCK: Mutex<()> = Mutex::new(());
fn port() -> u16 {
    TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}
fn list(root: &Path, dir: &str) -> BTreeSet<PathBuf> {
    fs::read_dir(root.join(dir))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|s| s == "rs"))
        .collect()
}
#[derive(Clone)]
struct App {
    root: PathBuf,
    binary: PathBuf,
    artifacts: PathBuf,
    database_url: String,
    signature: String,
    port: u16,
    redis_port: u16,
    timeout: u64,
}
impl App {
    fn command(&self) -> Command {
        self.configured(&self.binary)
    }
    fn configured(&self, path: &Path) -> Command {
        let mut cmd = Command::new(path);
        cmd.current_dir(&self.root)
            .env("APP_BASE_PATH", &self.root)
            .env("APP_URL", format!("http://localhost:{}", self.port))
            .env("DB_URL", &self.database_url)
            .env("REDIS_PORT", self.redis_port.to_string())
            .env("REDIS_PREFIX", format!("{}:", self.signature))
            .env("CACHE_PREFIX", format!("{}:cache:", self.signature))
            .env("INIT_TEST_ARTIFACTS", &self.artifacts)
            .envs([
                ("APP_ENV", "local"),
                ("APP_DEBUG", "false"),
                ("APP_HOST", "127.0.0.1"),
                ("DB_PREFIX", "if_"),
                ("REDIS_HOST", "127.0.0.1"),
                ("USER_EMAIL_VERIFICATION", "false"),
                ("MAIL_MAILER", "log"),
                ("SMS_DRIVER", "log"),
                ("APP_DISABLED_RUNNERS", "queue,schedule,reverb,grpc"),
                ("REVERB_ENABLED", "false"),
                ("BCRYPT_ROUNDS", "4"),
                ("REDIS_QUEUE_RETRY_AFTER", "2"),
            ]);
        for key in [
            "APP_KEY",
            "APP_CONFIG_CACHE",
            "APP_PACKAGES_CACHE",
            "APP_ROUTES_CACHE",
            "APP_EVENTS_CACHE",
            "DATABASE_URL",
            "DB_CONNECTION",
            "CACHE_STORE",
            "SESSION_DRIVER",
            "QUEUE_CONNECTION",
            "REDIS_URL",
            "TRANSLATE_DRIVER",
            "APP_NAME",
            "USER_TWO_FACTOR",
        ] {
            cmd.env_remove(key);
        }
        #[cfg(unix)]
        {
            let paths = env::var_os("PATH").unwrap();
            let path = env::join_paths(
                [self.artifacts.clone()]
                    .into_iter()
                    .chain(env::split_paths(&paths)),
            )
            .unwrap();
            cmd.env("PATH", path)
                .env("INIT_COMPOSE_MARKER", self.artifacts.join("invoked"));
        }
        cmd
    }
    fn preflight(&self, before: &str) {
        let mut files = list(&self.root, "routes");
        files.insert(self.root.join("bootstrap/app.rs"));
        let originals = files
            .into_iter()
            .map(|p| {
                let bytes = fs::read(&p).unwrap();
                (p, bytes)
            })
            .collect::<Vec<_>>();
        let intact = || {
            assert!(!self.root.join(".env").exists());
            assert_eq!(
                fs::read_to_string(self.root.join("Cargo.toml")).unwrap(),
                before
            );
            for (path, content) in &originals {
                assert_eq!(&fs::read(path).unwrap(), content);
            }
        };
        assert!(self.cli(&["list"]).contains("install:full"));
        assert!(self.cli(&["install:full", "--help"]).contains("--dry-run"));
        let plan = self.cli(&["install:full", "--dry-run"]);
        for word in [
            "user-web",
            "webhook-server",
            "database=mysql",
            "localization-database",
            "translate",
            "inertia",
            "dry run",
        ] {
            assert!(plan.to_lowercase().contains(word), "{word}");
        }
        intact();
        let reject = |vars: &[(&str, &str)], expected: &str| {
            let msg = self.execute(&["install:full"], vars, Some(1));
            assert!(msg.contains(expected), "预期 {expected}，实际输出 {msg}");
            intact();
            msg
        };
        reject(&[("DB_CONNECTION", "pgsql")], "DB_CONNECTION 应为 mysql");
        reject(
            &[("APP_ENV", "production")],
            "production migrations require confirmation",
        );
        reject(
            &[("DB_URL", ""), ("DB_DATABASE", ""), ("DB_USERNAME", "")],
            "请提供现有 MySQL 库",
        );
        let unavailable =
            socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None).unwrap();
        unavailable
            .bind(&std::net::SocketAddr::from(([127, 0, 0, 1], 0)).into())
            .unwrap();
        let refused = unavailable
            .local_addr()
            .unwrap()
            .as_socket()
            .unwrap()
            .port();
        reject(
            &[(
                "DB_URL",
                &format!("mysql://fixture@127.0.0.1:{refused}/fixture"),
            )],
            "数据库连接预检失败",
        );
        let redis = reject(
            &[
                ("REDIS_HOST", "127.0.0.1"),
                ("REDIS_PORT", &refused.to_string()),
            ],
            "Redis 连接预检失败",
        );
        // 无 Redis 功能的初始二进制通过 Cargo 启动预检。只有子进程和父进程都报告
        // 连接失败才算通过，单独的父进程提示也可能源于依赖编译失败。
        assert!(redis.matches("Redis 连接预检失败").count() >= 2, "{redis}");
    }
    fn verify(self) {
        let root = &self.root;
        let manifest = root.join("Cargo.toml");
        let before = fs::read_to_string(&manifest).unwrap();
        self.preflight(&before);
        #[cfg(unix)]
        let message = self.invoke(
            &mut self.configured(&root.join("artisan")),
            &["install:full"],
            &[],
            Some(0),
        );
        #[cfg(windows)]
        let message = self.cli(&["install:full"]);
        assert!(message.contains("完整初始化通过"));
        installed::check(root);
        #[cfg(windows)]
        let app = &Self {
            binary: root.join("target/artisan-rebuild/debug/main.exe"),
            ..self.clone()
        };
        #[cfg(unix)]
        let app = &self;
        assert!(app.binary.is_file());
        let env_file = root.join(".env");
        let completed = fs::read_to_string(&env_file).unwrap();
        assert!(!completed.contains(&self.database_url));
        for value in [
            "DB_CONNECTION=mysql",
            "CACHE_STORE=redis",
            "SESSION_DRIVER=redis",
            "QUEUE_CONNECTION=redis",
        ] {
            assert!(completed.contains(value), "{value}");
        }
        assert!(
            completed
                .lines()
                .any(|s| s.starts_with("APP_KEY=") && s.len() > 8)
        );
        assert!(!completed.contains("TRANSLATE_DRIVER="));
        let after = fs::read_to_string(&manifest).unwrap();
        check_features(&before, &after);
        app.cli(&["init-full-test:translate"]);
        let files = list(root, "database/migrations");
        users::check(app);
        let web = root.join("routes/web.rs");
        let custom = fs::read_to_string(&web).unwrap()
            + "\n// Preserve existing application customization.\n";
        fs::write(&web, &custom).unwrap();
        let failed = app.execute(
            &["install:full"],
            &[(
                "CARGO",
                self.artifacts.join("missing-cargo").to_str().unwrap(),
            )],
            None,
        );
        assert!(
            failed.contains("Could not rebuild and run pending migrations")
                && !failed.contains("完整初始化通过")
        );
        let preserved = || {
            assert_eq!(fs::read_to_string(&web).unwrap(), custom);
            assert!(
                fs::read_to_string(&env_file).unwrap() == completed,
                "环境文件被修改"
            );
        };
        preserved();
        app.coordination();
        assert!(app.cli(&["install:full"]).contains("完整初始化通过"));
        preserved();
        assert_eq!(fs::read_to_string(&manifest).unwrap(), after);
        assert_eq!(list(root, "database/migrations"), files);
        assert!(!self.artifacts.join("invoked").exists());
        let mut check = acceptance::cargo();
        check.current_dir(root).args([
            "check",
            "--locked",
            "-p",
            "openrust",
            "--no-default-features",
        ]);
        assert!(acceptance::run(&mut check, 900).success());
    }
}
fn defaults(doc: &DocumentMut) -> BTreeSet<&str> {
    doc["features"]
        .get("default")
        .into_iter()
        .flat_map(|v| v.as_array().unwrap().iter())
        .map(|s| s.as_str().unwrap())
        .collect()
}
fn check_features(before: &str, after: &str) {
    let original: DocumentMut = before.parse().unwrap();
    let installed: DocumentMut = after.parse().unwrap();
    let mut expected = defaults(&original);
    let preset = [
        "admin",
        "sms",
        "search",
        "redis",
        "s3",
        "sqs",
        "sesv2",
        "ses",
        "dynamodb",
        "image",
        "avif",
        "bedrock",
        "ai",
        "ai-gateway",
        "chat",
        "content-moderation",
        "evm-wallet-vanity",
        "minijinja",
        "opentelemetry",
        "tinker",
        "web3",
        "activitylog",
        "cashier",
        "fortify",
        "grpc",
        "horizon",
        "inertia",
        "localization-database",
        "new-relic",
        "oidc",
        "pail",
        "passport",
        "pay",
        "pennant",
        "pulse",
        "reverb",
        "sanctum",
        "scout",
        "settings",
        "socialite",
        "telescope",
        "translate",
        "webhook-client",
        "webhook-server",
    ];
    expected.extend(preset);
    assert_eq!(defaults(&installed), expected);
    let mut visited = BTreeSet::new();
    let mut dependencies = BTreeSet::new();
    let mut pending = preset.to_vec();
    let features = &original["features"];
    while let Some(next) = pending.pop() {
        if !visited.insert(next) {
            continue;
        }
        for item in features[next].as_array().unwrap() {
            let name = item.as_str().unwrap();
            if let Some(dep) = name.strip_prefix("dep:") {
                dependencies.insert(dep);
            }
            if features.get(name).is_some() {
                pending.push(name);
            }
        }
    }
    for (name, meta) in original["dependencies"].as_table().unwrap() {
        if name.starts_with("openrust-")
            && meta.get("optional").and_then(|b| b.as_bool()) == Some(true)
        {
            assert!(dependencies.contains(name), "{name}");
        }
    }
}

fn install_timeout() -> u64 {
    let secs = env::var("TEST_INSTALL_FULL_TIMEOUT").map_or(3600, |s| s.parse().unwrap());
    assert!(secs > 0);
    secs
}
fn check(install: bool) {
    let source = source();
    let tmp = Scratch::new("full");
    let _db = db::Database::new("mysql", tmp.path());
    let service = service::Service::start("redis:8", &[6379], &[]);
    let binary = acceptance::build(&source, &[]);
    let root = tmp.application(&source);
    let console = root.join("bootstrap/app.rs");
    let original = fs::read_to_string(&console).unwrap();
    let include = r#"include!("../tests/support/init_full_console.rs");"#;
    let anchor = "    Application::configure()";
    assert!(!original.contains(include));
    assert_eq!(original.matches(anchor).count(), 1);
    if install {
        fs::write(&console,original.replace(anchor,&format!("{anchor}\n        .with_routing(|routing, _| {{ routing.commands(init_full_acceptance_commands); }})"))+ "\nuse openrust::{console::ConsoleError, support::facades::Artisan};\n"+include+"\n").unwrap();
    }
    let artifacts = tmp.path().join("artifacts");
    fs::create_dir(&artifacts).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for name in ["docker", "docker-compose"] {
            let path = artifacts.join(name);
            fs::write(
                &path,
                "#!/bin/sh\nprintf invoked > \"$INIT_COMPOSE_MARKER\"\nexit 89\n",
            )
            .unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let timeout = install_timeout();
    let app = App {
        root,
        binary,
        artifacts,
        database_url: env::var("TEST_MYSQL_URL").unwrap(),
        signature: format!("initfull{}", &Uuid::new_v4().simple().to_string()[..10]),
        port: port(),
        redis_port: service.address(6379).port(),
        timeout,
    };
    if install {
        app.verify();
    } else {
        app.preflight(&fs::read_to_string(app.root.join("Cargo.toml")).unwrap());
        assert_eq!(fs::read_to_string(console).unwrap(), original);
        assert!(!app.artifacts.join("invoked").exists());
    }
}
#[test]
fn preflight() {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    db::isolated_with_timeout("preflight", "mysql", install_timeout() * 7 + 900, || {
        check(false)
    });
}
#[test]
fn installation() {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    db::isolated_with_timeout(
        "installation",
        "mysql",
        install_timeout() * 11 + 1800,
        || check(true),
    );
}
