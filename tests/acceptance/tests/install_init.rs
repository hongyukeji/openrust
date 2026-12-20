//! 交互终端验收和真实安装都在独立的应用副本中执行。
#![cfg(unix)]

#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/installed_sources.rs"]
mod installed;
#[path = "install_init/probes.rs"]
mod probes;
#[path = "../../support/pty.rs"]
pub mod pty;
#[path = "../../support/docker_service.rs"]
pub mod service;
use acceptance::{Scratch, run, source};
use sha2::{Digest, Sha256};
use std::{
    env, fs, net::TcpListener, os::unix::fs::PermissionsExt, path::Path, process::Command,
    sync::Mutex,
};
use url::Url;

const EXTENSIONS: &str = "--extensions=api,broadcasting,reverb,grpc";
static LOCK: Mutex<()> = Mutex::new(());

#[test]
fn api() {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    db::isolated("api", "mysql", || verify(false, false, false));
}
#[test]
fn integrations() {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    db::isolated("integrations", "mysql", || verify(true, true, true));
}
fn file(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}
fn migration_names(app: &Path) -> Vec<String> {
    let mut names = fs::read_dir(app.join("database/migrations"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".rs"))
        .collect::<Vec<_>>();
    names.sort();
    names
}
fn values(path: &Path, keys: &[&str]) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|s| keys.iter().any(|key| s.starts_with(key)))
        .map(String::from)
        .collect()
}
fn key(path: &Path) -> String {
    let entries = values(path, &["APP_KEY="]);
    assert_eq!(entries.len(), 1);
    assert_ne!(entries[0], "APP_KEY=");
    entries.into_iter().next().unwrap()
}
fn verify(integrations: bool, redis: bool, interactive: bool) {
    let src = source();
    let temp = Scratch::new("install-init");
    let db = db::Database::new("mysql", temp.path());
    let url = Url::parse(&env::var("TEST_MYSQL_URL").unwrap()).unwrap();
    // 预置的 .env 在 Artisan 解析参数前生效，初始程序要有对应的队列和广播驱动。
    // 应用清单仍保持干净，由安装器按实际选择写入默认功能。
    let mut initial = Vec::new();
    if redis {
        initial.push("redis");
    }
    if integrations {
        initial.push("reverb");
    }
    let binary = acceptance::build(&src, &initial);
    let app = temp.application(&src);
    let mail = integrations.then(probes::Mail::listen);
    let cache = redis.then(|| service::Service::start("redis:8", &[6379], &[]));
    let mut overrides = vec![
        "DB_CONNECTION=mysql".into(),
        format!("DB_HOST={}", url.host_str().unwrap()),
        format!("DB_PORT={}", url.port().unwrap()),
        format!("DB_DATABASE={}", url.path().trim_start_matches('/')),
        format!("DB_USERNAME={}", url.username()),
        format!("DB_PASSWORD={}", url.password().unwrap()),
        "APP_NAME=\"Init acceptance\"".into(),
        "API_PREFIX=api".into(),
        "MAIL_FROM_ADDRESS=hello@example.test".into(),
    ];
    if let Some(cache) = &cache {
        overrides.extend(
            [
                "CACHE_STORE=redis",
                "SESSION_DRIVER=redis",
                "QUEUE_CONNECTION=redis",
                "REDIS_HOST=127.0.0.1",
                "REDIS_DB=0",
            ]
            .map(String::from),
        );
        overrides.push(format!("REDIS_PORT={}", cache.address(6379).port()));
    }
    let port = TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    if let Some(mail) = &mail {
        overrides.extend(
            [
                "REVERB_ENABLED=true",
                "REVERB_SERVER_HOST=127.0.0.1",
                "REVERB_HOST=127.0.0.1",
                "REVERB_SCHEME=http",
                "BROADCAST_CONNECTION=reverb",
                "MAIL_MAILER=smtp",
                "MAIL_HOST=127.0.0.1",
                "MAIL_SCHEME=smtp",
                "MAIL_USERNAME=null",
                "MAIL_PASSWORD=null",
            ]
            .map(String::from),
        );
        overrides.extend([
            format!("REVERB_SERVER_PORT={port}"),
            format!("REVERB_PORT={port}"),
            format!("MAIL_PORT={}", mail.port),
        ]);
    }
    let template = fs::read_to_string(app.join(".env.example")).unwrap();
    let lines = template
        .lines()
        .filter(|s| {
            !overrides
                .iter()
                .any(|o| s.split('=').next() == o.split('=').next())
        })
        .chain(overrides.iter().map(String::as_str))
        .collect::<Vec<_>>();
    let environment = app.join(".env");
    file(&environment, &(lines.join("\n") + "\n"));
    let routes = ["routes/channels.rs", "routes/grpc.rs"].map(|p| app.join(p));
    let before = routes.each_ref().map(|p| fs::read(p).ok());
    let cmd = || {
        let mut command = Command::new(&binary);
        command.current_dir(&app).env("APP_BASE_PATH", &app);
        command
    };
    let install = |extensions: &str, extra: &[&str], ok: bool| {
        let status = run(
            cmd()
                .args(["artisan", "install:init", extensions, "--no-interaction"])
                .args(extra),
            900,
        );
        assert_eq!(status.success(), ok, "{status}");
    };
    if integrations {
        let pristine = fs::read(&environment).unwrap();
        assert!(!run(cmd().args(["artisan", "list"]), 30).success());
        install(EXTENSIONS, &["--dry-run"], true);
        assert_eq!(fs::read(&environment).unwrap(), pristine);
        assert!(!run(cmd().args(["artisan", "list"]), 30).success());
        let invalid = String::from_utf8(pristine.clone())
            .unwrap()
            .replace(&format!("DB_PORT={}\n", url.port().unwrap()), "DB_PORT=1\n");
        assert_ne!(pristine, invalid.as_bytes());
        file(&environment, &invalid);
        let failed = cmd()
            .args(["artisan", "install:init", EXTENSIONS, "--no-interaction"])
            .output()
            .unwrap();
        assert!(!failed.status.success());
        assert!(String::from_utf8_lossy(&failed.stderr).contains("数据库连接预检失败"));
        assert_eq!(fs::read(&environment).unwrap(), invalid.as_bytes());
        file(&environment, std::str::from_utf8(&pristine).unwrap());
    }
    install(
        if integrations {
            EXTENSIONS
        } else {
            "--extensions=api"
        },
        &[],
        true,
    );
    installed::check(&app);
    if !integrations {
        assert_eq!(routes.each_ref().map(|p| fs::read(p).ok()), before);
    }
    let secret = key(&environment);
    let credentials = || {
        values(
            &environment,
            &["REVERB_APP_ID=", "REVERB_APP_KEY=", "REVERB_APP_SECRET="],
        )
    };
    let saved = credentials();
    if integrations {
        assert_eq!(saved.len(), 3);
    }
    let migrations = migration_names(&app);
    db.fixture_write("INSERT INTO users (id,name,email,password,created_at,updated_at) VALUES (9871,'API acceptance','init@example.test','not-used',NOW(),NOW())");
    let hash = hex::encode(Sha256::digest(b"init-acceptance-token"));
    db.fixture_write(&format!("INSERT INTO personal_access_tokens (id,tokenable_type,tokenable_id,name,token,abilities,created_at,updated_at) VALUES (9871,'app::models::User',9871,'acceptance','{hash}','[\"*\"]',NOW(),NOW())"));
    probes::api(&app, false, None);
    let text = fs::read_to_string(&environment).unwrap();
    assert!(text.contains("\nAPI_PREFIX=api\n"));
    file(
        &environment,
        &text.replacen("\nAPI_PREFIX=api\n", "\nAPI_PREFIX=api/admin\n", 1),
    );
    install(EXTENSIONS, &["--force"], true);
    assert!(routes.iter().all(|p| p.is_file()));
    installed::check(&app);
    assert_eq!(key(&environment), secret);
    assert_eq!(migration_names(&app), migrations);
    assert_eq!(credentials(), saved);
    assert_eq!(
        values(&environment, &["API_PREFIX="]),
        ["API_PREFIX=api/admin"]
    );
    if interactive {
        probes::interactive(&mut cmd());
        assert_eq!(key(&environment), secret);
        assert!(
            fs::read_to_string(&environment)
                .unwrap()
                .contains("Init acceptance 中文")
        );
    }
    let normal = fs::read_to_string(&environment).unwrap();
    file(
        &environment,
        &format!("{normal}\nDB_PREFIX={}\n", "x".repeat(100)),
    );
    install(EXTENSIONS, &[], false);
    assert!(app.join("routes/api.rs").is_file());
    assert_eq!(migration_names(&app), migrations);
    assert_eq!(key(&environment), secret);
    file(&environment, &normal);
    let alternate = app.join(".env.acceptance");
    let production = normal
        .lines()
        .map(|s| {
            if s.starts_with("APP_KEY=") {
                "APP_KEY="
            } else if s.starts_with("APP_ENV=") {
                "APP_ENV=production"
            } else {
                s
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    file(&alternate, &(production + "\n"));
    install(EXTENSIONS, &["--env=acceptance", "--force"], true);
    assert_eq!(normal, fs::read_to_string(&environment).unwrap());
    assert_ne!(key(&alternate), secret);
    if redis {
        assert!(
            run(
                cmd().args(["artisan", "queue:work", "redis", "--stop-when-empty"]),
                20
            )
            .success()
        );
    }
    probes::api(&app, true, integrations.then_some((port, &saved)));
    if let Some(mail) = mail {
        mail.verify();
    }
}
