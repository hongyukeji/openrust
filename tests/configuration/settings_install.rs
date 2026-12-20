//! 同一应用分别在启用和关闭 Settings 的构建下验收。
#[path = "../support/live_http.rs"]
mod live_http;

use openrust::{
    config::Repository,
    database::{DatabaseManager, Value},
    testing::TestApp,
};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    net::TcpListener,
    process::{Child, Command},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

fn wait(child: &mut Child, seconds: u64) -> std::process::ExitStatus {
    let until = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            panic!("等待子进程超时");
        }
        thread::sleep(Duration::from_millis(20));
    }
}

#[tokio::test]
async fn discovery_migrations_cached_http_and_rollback() {
    let app = TestApp::create(|app| app).unwrap();
    let root = app.root();
    let database = root.join("database.sqlite");
    fs::File::create_new(&database).unwrap();
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let command = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_main"));
        cmd.current_dir(root)
            .env("APP_BASE_PATH", root)
            .env("APP_ENV", "testing")
            .env("APP_KEY", "a".repeat(32))
            .env("APP_DEBUG", "false")
            .env("APP_HOST", "127.0.0.1")
            .env("APP_PORT", port.to_string())
            .env("APP_URL", format!("http://127.0.0.1:{port}"))
            .env("DB_CONNECTION", "sqlite")
            .env("DB_DATABASE", &database)
            .env("DB_URL", "")
            .env("DB_PREFIX", "")
            .env("CACHE_STORE", "array")
            .env("SESSION_DRIVER", "array")
            .env("QUEUE_CONNECTION", "sync")
            .env("APP_CONFIG_CACHE", root.join("config.json"))
            .env("APP_PACKAGES_CACHE", root.join("packages.json"));
        cmd
    };
    let artisan = |args: &[&str]| {
        let log = root.join("artisan.log");
        let mut child = command()
            .arg("artisan")
            .args(args)
            .stdout(fs::File::create(&log).unwrap())
            .spawn()
            .unwrap();
        let status = wait(&mut child, 30);
        let output = fs::read_to_string(&log).unwrap();
        assert!(status.success(), "{args:?} {status} {output}");
        output
    };
    let read_json = |name: &str| {
        serde_json::from_slice::<serde_json::Value>(&fs::read(root.join(name)).unwrap()).unwrap()
    };
    artisan(&["package:discover"]);
    let enabled = cfg!(feature = "settings");
    assert_eq!(
        read_json("packages.json")
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["name"] == "openrust-settings"),
        enabled
    );
    artisan(&["list"]);
    let db=DatabaseManager::new(Arc::new(Repository::new(BTreeMap::from([("database".into(),json!({"default":"verify","connections":{"verify":{"driver":"sqlite","database":database}}}))]))),root.to_owned()).connection(None).unwrap();
    let absent = || async {
        assert!(
            db.select("select name from sqlite_master where name='settings'", &[])
                .await
                .unwrap()
                .is_empty()
        );
    };
    absent().await;
    artisan(&["migrate", "--force"]);
    if !enabled {
        absent().await;
        return;
    }
    let columns = db
        .select("pragma table_info(settings)", &[])
        .await
        .unwrap()
        .iter()
        .map(|row| row.try_get::<String>("name").unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        columns,
        [
            "id",
            "group",
            "name",
            "locked",
            "payload",
            "created_at",
            "updated_at"
        ]
        .map(str::to_owned)
        .into()
    );
    assert_eq!(
        db.scalar("select count(*) from settings", &[])
            .await
            .unwrap(),
        0.into()
    );
    assert!(artisan(&["migrate:status"]).contains("create_settings_table"));
    let title = "Administrator website";
    db.statement(
        r#"insert into settings ("group",name,locked,payload) values (?,?,?,?)"#,
        &[
            "site".into(),
            "name".into(),
            0.into(),
            json!(title).to_string().into(),
        ],
    )
    .await
    .unwrap();
    artisan(&["migrate", "--force"]);
    let Value::Text(stored) = db
        .scalar(
            r#"select payload from settings where "group"=? and name=?"#,
            &["site".into(), "name".into()],
        )
        .await
        .unwrap()
    else {
        panic!("重跑后设置丢失")
    };
    assert_eq!(serde_json::from_str::<String>(&stored).unwrap(), title);
    artisan(&["config:cache"]);
    let cached = read_json("config.json").to_string();
    assert!(!cached.contains("__settings_version") && !cached.contains(title));
    let mut server = live_http::Server::launch(&mut command());
    let response = server.send("GET", "/up", "application/json", None);
    assert_eq!(response.status(), 200, "{}", response.body);
    assert!(response.header("content-type").is_some());
    #[cfg(unix)]
    assert!(
        Command::new("kill")
            .arg("-INT")
            .arg(server.child.id().to_string())
            .status()
            .unwrap()
            .success()
    );
    #[cfg(not(unix))]
    server.child.kill().unwrap();
    wait(&mut server.child, 15);
    artisan(&["config:clear"]);
    artisan(&["migrate:rollback", "--force"]);
    absent().await;
    artisan(&["migrate", "--force"]);
    assert_eq!(
        db.scalar("select count(*) from settings", &[])
            .await
            .unwrap(),
        0.into()
    );
}
