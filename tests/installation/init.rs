use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

#[path = "../support/extension_installation.rs"]
mod extension_installation;

struct TestProject(std::path::PathBuf);

impl TestProject {
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestProject {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn project() -> TestProject {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let sequence = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let name = format!("openrust-init-{}-{nonce}-{sequence}", std::process::id());
    let root = TestProject(std::env::temp_dir().join(name));
    fs::create_dir(root.path()).unwrap();
    for (name, content) in [
        (
            "Cargo.toml",
            "[package]\nname = \"fixture\"\nversion = \"0.0.0\"\n\n[features]\nsanctum=[]\ngrpc=[]\nsms=[]\nredis=[]\nsearch=[]\ninertia=[]\nreverb=[]\npassport=[]\nfortify=[]\nsocialite=[]\noidc=[]\n",
        ),
        ("bootstrap/app.rs", "custom bootstrap\n"),
        (
            "routes/mod.rs",
            "pub(crate) mod console;\npub(crate) mod web;\n",
        ),
        ("config/mod.rs", "custom config\n"),
        (
            ".env",
            "APP_ENV=local\nAPP_KEY=01234567890123456789012345678901\nAPI_PREFIX=api/admin\n",
        ),
    ] {
        let path = root.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    root
}

fn run(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_main"))
        .arg("artisan")
        .args(args)
        .env("APP_BASE_PATH", root)
        .output()
        .unwrap()
}

#[test]
fn init_plan_is_read_only() {
    let root = project();
    let result = run(
        root.path(),
        &[
            "install:init",
            "--dry-run",
            "--force",
            "--without-migration",
            "--no-interaction",
        ],
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = String::from_utf8_lossy(&result.stdout);
    assert!(output.contains("API / Sanctum"));
    assert!(output.contains("Dry run: no files"));
    assert!(output.contains("broadcasting channels"));
    assert_eq!(
        fs::read_to_string(root.path().join(".env")).unwrap(),
        "APP_ENV=local\nAPP_KEY=01234567890123456789012345678901\nAPI_PREFIX=api/admin\n"
    );
    assert!(!root.path().join("tmp").exists());
    assert!(!root.path().join("routes/api.rs").exists());
    assert!(!root.path().join("database").exists());
}

#[test]
fn extension_listing_and_install_plan_use_the_manifest_without_editing_it() {
    let root = project();
    let manifest = root.path().join("Cargo.toml");
    let mut source = fs::read_to_string(&manifest).unwrap();
    source.push_str("default=[\"bundle\"]\nbundle=[\"sms\"]\n");
    fs::write(&manifest, &source).unwrap();
    let env = fs::read(root.path().join(".env")).unwrap();

    let result = run(root.path(), &["install:list", "--no-interaction"]);
    assert!(result.status.success(), "{result:?}");
    let output = String::from_utf8_lossy(&result.stdout);
    let sms = if cfg!(feature = "sms") {
        "sms: 已启用，当前二进制已编译"
    } else {
        "sms: 已启用，待重编译"
    };
    assert!(output.contains(sms), "{output}");

    let result = run(
        root.path(),
        &["install:inertia", "--dry-run", "--no-interaction"],
    );
    assert!(result.status.success(), "{result:?}");
    assert!(
        String::from_utf8_lossy(&result.stdout).contains("将启用 inertia"),
        "{result:?}"
    );
    assert_eq!(fs::read_to_string(manifest).unwrap(), source);
    assert_eq!(fs::read(root.path().join(".env")).unwrap(), env);
    assert!(!root.path().join("tmp").exists());
}

#[test]
fn extension_install_failure_leaves_the_existing_sources_untouched() {
    let root = project();
    let paths = ["Cargo.toml", ".env", "bootstrap/app.rs", "routes/mod.rs"];
    let before = paths.map(|path| fs::read(root.path().join(path)).unwrap());
    let result = Command::new(env!("CARGO_BIN_EXE_main"))
        .args(["artisan", "install:sms", "--no-interaction"])
        .env("APP_BASE_PATH", root.path())
        .env("CARGO", root.path().join("missing-cargo"))
        .output()
        .unwrap();
    assert!(!result.status.success(), "{result:?}");
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("无法运行隔离编译"),
        "{result:?}"
    );
    assert_eq!(
        paths.map(|path| fs::read(root.path().join(path)).unwrap()),
        before
    );
}

#[test]
fn extension_uninstall_reports_a_transitive_depender_without_writing() {
    let root = project();
    let manifest = root.path().join("Cargo.toml");
    let mut source = fs::read_to_string(&manifest).unwrap();
    source.push_str(
        "default=[\"bundle\",\"ai\"]\nbundle=[\"ai-gateway\"]\nai-gateway=[\"ai\"]\nai=[]\n",
    );
    fs::write(&manifest, &source).unwrap();

    let result = run(
        root.path(),
        &["uninstall:ai", "--dry-run", "--no-interaction"],
    );
    assert!(!result.status.success(), "{result:?}");
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("default → bundle → ai-gateway → ai"),
        "{result:?}"
    );
    let result = run(
        root.path(),
        &["uninstall:ai", "--purge", "--no-interaction"],
    );
    assert!(!result.status.success(), "{result:?}");
    assert!(String::from_utf8_lossy(&result.stderr).contains("--purge"));
    assert_eq!(fs::read_to_string(manifest).unwrap(), source);
    assert!(!root.path().join("tmp").exists());
}

#[test]
#[cfg(feature = "redis")]
fn redis_cannot_be_disabled_while_a_case_insensitive_session_driver_uses_it() {
    let root = project();
    let manifest = root.path().join("Cargo.toml");
    let mut source = fs::read_to_string(&manifest).unwrap();
    source.push_str("default=[\"redis\"]\n");
    fs::write(&manifest, &source).unwrap();

    let uninstall = || {
        run(
            root.path(),
            &["uninstall:redis", "--dry-run", "--no-interaction"],
        )
    };
    assert!(uninstall().status.success());
    assert!(run(root.path(), &["config:cache"]).status.success());
    let cache = root.path().join("storage/framework/config.json");
    let mut settings: serde_json::Value =
        serde_json::from_slice(&fs::read(&cache).unwrap()).unwrap();
    settings["session"]["driver"] = serde_json::json!("ReDiS");
    let snapshot = serde_json::to_vec(&settings).unwrap();
    fs::write(&cache, &snapshot).unwrap();

    let result = uninstall();
    assert_eq!(result.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("配置 session.driver 仍使用 redis"),
        "{result:?}"
    );
    assert_eq!(fs::read_to_string(manifest).unwrap(), source);
    assert_eq!(fs::read(cache).unwrap(), snapshot);
}

#[test]
fn official_features_have_management_commands_even_when_not_compiled() {
    let root = project();
    fs::write(
        root.path().join("bootstrap/app.rs"),
        include_str!("../../bootstrap/app.rs"),
    )
    .unwrap();
    let manifest = root.path().join("Cargo.toml");
    let result = run(root.path(), &["list", "--no-interaction"]);
    assert!(result.status.success(), "{result:?}");
    let actual = String::from_utf8_lossy(&result.stdout);
    assert!(actual.contains("install:list"));
    // 使用 Cargo 实际识别的 feature，避免漏掉多行数组或不同的 TOML 排版。
    let metadata = Command::new(env!("CARGO"))
        .args(["metadata", "--locked", "--no-deps", "--format-version", "1"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(metadata.status.success(), "{metadata:?}");
    let metadata: serde_json::Value = serde_json::from_slice(&metadata.stdout).unwrap();
    let app = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == env!("CARGO_PKG_NAME"))
        .unwrap();
    let features = app["features"].as_object().unwrap();
    // Excel 是 Admin 的弱依赖开关，两种后台预设都要提供，不能单独启用后台。
    assert_eq!(
        features["admin-excel"],
        serde_json::json!(["openrust-admin?/excel"])
    );
    for (preset, dependency) in [
        ("admin", "admin-api"),
        ("admin-api", "admin-excel"),
        ("admin-api", "dep:openrust-admin"),
    ] {
        assert!(
            features[preset]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item == dependency),
            "{preset} 缺少 {dependency}"
        );
    }
    let mut bare = String::from("[package]\nname=\"fixture\"\nversion=\"0.0.0\"\n[features]\n");
    for (name, deps) in features {
        if name != "default" {
            bare.push_str(&format!("{name:?} = {deps}\n"));
        }
    }
    fs::write(&manifest, &bare).unwrap();
    let listing = run(
        root.path(),
        &["install:list", "--no-ansi", "--no-interaction"],
    );
    assert!(listing.status.success(), "{listing:?}");
    let listing = String::from_utf8(listing.stdout).unwrap();
    let listed = listing
        .lines()
        .filter_map(|line| line.split_once(':')?.0.split_whitespace().last())
        .collect::<std::collections::BTreeSet<_>>();
    let managed = features
        .keys()
        .map(String::as_str)
        .filter(|name| !matches!(*name, "default" | "standalone" | "admin-excel"))
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(listed, managed);
    for name in managed {
        for action in ["install", "uninstall"] {
            let command = format!("{action}:{name}");
            assert!(
                actual
                    .lines()
                    .any(|line| line.split_whitespace().next() == Some(command.as_str())),
                "{command} is missing"
            );
            let help = run(root.path(), &["help", &command, "--no-interaction"]);
            assert!(help.status.success(), "{help:?}");
            let source = if action == "install" {
                bare.clone()
            } else {
                format!("{bare}default=[{name:?}]\n")
            };
            fs::write(&manifest, &source).unwrap();
            let preview = run(root.path(), &[&command, "--dry-run", "--no-interaction"]);
            assert!(preview.status.success(), "{command}: {preview:?}");
            assert_eq!(fs::read_to_string(&manifest).unwrap(), source);
        }
    }
    assert!(!root.path().join("tmp").exists());
}

#[cfg(unix)]
#[tokio::test]
async fn extension_uninstall_protects_jobs_outside_the_default_queue_and_failed_retries() {
    use openrust::{
        config::{
            Repository,
            database::{ConnectionConfig, SqliteOptions},
        },
        database::DatabaseManager,
    };
    use std::sync::Arc;

    let root = project();
    let manifest = root.path().join("Cargo.toml");
    let mut source = fs::read_to_string(&manifest).unwrap();
    source.push_str("default=[\"sms\"]\n");
    fs::write(&manifest, &source).unwrap();
    let database = root.path().join("extension.sqlite");
    let environment = root.path().join(".env");
    let mut dotenv = fs::read_to_string(&environment).unwrap();
    dotenv.push_str(&format!(
        "DB_CONNECTION=sqlite\nDB_DATABASE={}\nQUEUE_CONNECTION=database\nQUEUE_FAILED_DRIVER=database-uuids\n",
        database.display()
    ));
    fs::write(&environment, &dotenv).unwrap();
    fs::File::create_new(&database).unwrap();
    let manager = DatabaseManager::new(Arc::new(Repository::new(Default::default())), root.path());
    let connection = manager
        .connect(ConnectionConfig::sqlite(
            SqliteOptions::new().filename(&database),
        ))
        .unwrap();
    connection.unprepared("CREATE TABLE jobs (id INTEGER PRIMARY KEY, queue TEXT, reserved_at INTEGER, available_at INTEGER);
           CREATE TABLE failed_jobs (id INTEGER PRIMARY KEY);
           INSERT INTO jobs VALUES (1, 'custom', NULL, 0), (2, 'later', NULL, 9999999999), (3, 'reserved', 1, 0);").await.unwrap();
    let stopped = run(root.path(), &["uninstall:sms", "--no-interaction"]);
    assert!(String::from_utf8_lossy(&stopped.stderr).contains("--offline"));
    let blocked = run(
        root.path(),
        &["uninstall:sms", "--offline", "--no-interaction"],
    );
    assert!(!blocked.status.success(), "{blocked:?}");
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("队列连接 database"));
    assert_eq!(
        connection
            .table("jobs")
            .order_by("id")
            .pluck::<i64>("id")
            .await
            .unwrap(),
        [1, 2, 3]
    );
    connection
        .unprepared("DELETE FROM jobs; INSERT INTO failed_jobs VALUES (4);")
        .await
        .unwrap();
    let blocked = run(
        root.path(),
        &["uninstall:sms", "--offline", "--no-interaction"],
    );
    assert!(!blocked.status.success(), "{blocked:?}");
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("可人工重试的失败任务"));
    assert_eq!(
        connection
            .table("failed_jobs")
            .pluck::<i64>("id")
            .await
            .unwrap(),
        [4]
    );
    connection
        .unprepared(
            "DELETE FROM failed_jobs;
           CREATE TABLE workflow_runs (id INTEGER PRIMARY KEY, finished_at TIMESTAMP);
           INSERT INTO workflow_runs VALUES (5, NULL);",
        )
        .await
        .unwrap();
    let blocked = run(
        root.path(),
        &["uninstall:sms", "--offline", "--no-interaction"],
    );
    assert!(!blocked.status.success(), "{blocked:?}");
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("还有未完成的运行"));
    assert_eq!(
        connection
            .table("workflow_runs")
            .pluck::<i64>("id")
            .await
            .unwrap(),
        [5]
    );
    assert_eq!(fs::read_to_string(manifest).unwrap(), source);
    assert_eq!(fs::read_to_string(environment).unwrap(), dotenv);
    assert!(!root.path().join("target").exists());
}

#[test]
fn extension_uninstall_checks_the_resolved_cargo_graph() {
    let root = project();
    let database = root.path().join("database/database.sqlite");
    fs::create_dir(database.parent().unwrap()).unwrap();
    fs::write(&database, []).unwrap();
    let dotenv = "APP_ENV=local\nAPP_KEY=01234567890123456789012345678901\nDB_CONNECTION=sqlite\n";
    fs::write(root.path().join(".env"), dotenv).unwrap();
    let manifest = root.path().join("Cargo.toml");
    let source = "[workspace]\n[package]\nname=\"fixture\"\nversion=\"0.0.0\"\n\
        [features]\ndefault=[\"sms\"]\nsms=[\"dep:openrust-sms\"]\n\
        [dependencies]\nopenrust-sms={package=\"probe-addon\",path=\"addon\",optional=true}\n\
        probe-consumer={path=\"consumer\"}\n";
    fs::write(&manifest, source).unwrap();
    for (directory, cargo, rust) in [
        ("src", None, "fn main() {}"),
        (
            "addon/src",
            Some("[package]\nname=\"probe-addon\"\nversion=\"0.0.0\"\n"),
            "",
        ),
        (
            "consumer/src",
            Some(
                "[package]\nname=\"probe-consumer\"\nversion=\"0.0.0\"\n\
                  [dependencies]\nprobe-addon={path=\"../addon\"}\n",
            ),
            "",
        ),
    ] {
        let directory = root.path().join(directory);
        fs::create_dir_all(&directory).unwrap();
        let name = if let Some(cargo) = cargo {
            fs::write(directory.parent().unwrap().join("Cargo.toml"), cargo).unwrap();
            "lib.rs"
        } else {
            "main.rs"
        };
        fs::write(directory.join(name), rust).unwrap();
    }
    let lock = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(root.path())
        .args(["generate-lockfile", "--offline"])
        .output()
        .unwrap();
    assert!(lock.status.success(), "{lock:?}");
    let lockfile = fs::read(root.path().join("Cargo.lock")).unwrap();
    let result = run(
        root.path(),
        &["uninstall:sms", "--offline", "--no-interaction"],
    );
    assert!(!result.status.success(), "{result:?}");
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("fixture → probe-consumer → probe-addon"),
        "{result:?}"
    );
    assert_eq!(fs::read_to_string(manifest).unwrap(), source);
    assert_eq!(fs::read(root.path().join("Cargo.lock")).unwrap(), lockfile);
}

#[test]
fn extension_uninstall_checks_production_without_development_dependency_features() {
    let root = project();
    let database = root.path().join("database/database.sqlite");
    fs::create_dir(database.parent().unwrap()).unwrap();
    fs::write(&database, []).unwrap();
    fs::write(
        root.path().join(".env"),
        "APP_ENV=local\nAPP_KEY=01234567890123456789012345678901\nDB_CONNECTION=sqlite\n",
    )
    .unwrap();
    let manifest = root.path().join("Cargo.toml");
    let source = "[workspace]\n[package]\nname=\"fixture\"\nversion=\"0.0.0\"\nedition=\"2024\"\n\
        [features]\ndefault=[\"sms\"]\nsms=[\"probe-addon/sms\"]\n\
        [dependencies]\nprobe-addon={path=\"addon\"}\n\
        [dev-dependencies]\nprobe-addon={path=\"addon\",features=[\"sms\"]}\n";
    fs::write(&manifest, source).unwrap();
    for (path, content) in [
        (
            "src/lib.rs",
            "pub fn deliver() -> probe_addon::Delivery { probe_addon::Delivery }\n",
        ),
        (
            "addon/Cargo.toml",
            "[package]\nname=\"probe-addon\"\nversion=\"0.0.0\"\n\n[features]\nsms=[]\n",
        ),
        (
            "addon/src/lib.rs",
            "#[cfg(feature = \"sms\")] pub struct Delivery;\n",
        ),
    ] {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    let cargo = || {
        let mut command = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        let target = root.path().join("target/proof");
        command
            .current_dir(root.path())
            .env("CARGO_TARGET_DIR", &target)
            .env("CARGO_BUILD_BUILD_DIR", &target);
        command
    };
    let lock = cargo()
        .args(["generate-lockfile", "--offline"])
        .output()
        .unwrap();
    assert!(lock.status.success(), "{lock:?}");
    let combined = cargo()
        .args([
            "check",
            "--locked",
            "--no-default-features",
            "--all-targets",
        ])
        .output()
        .unwrap();
    assert!(combined.status.success(), "{combined:?}");

    let stopped = run(
        root.path(),
        &["uninstall:sms", "--offline", "--no-interaction"],
    );
    assert!(!stopped.status.success(), "{stopped:?}");
    let failure = String::from_utf8_lossy(&stopped.stderr);
    assert!(
        failure.contains("隔离编译失败") && failure.contains("probe_addon::Delivery"),
        "{stopped:?}"
    );
    assert_eq!(fs::read_to_string(manifest).unwrap(), source);
}

#[test]
fn init_connection_failure_preserves_existing_configuration() {
    let root = project();
    let original = "APP_ENV=local\nDB_CONNECTION=mysql\nDB_HOST=127.0.0.1\nDB_PORT=1\nDB_DATABASE=missing\nDB_USERNAME=test\nAPP_KEY=01234567890123456789012345678901\n";
    fs::write(root.path().join(".env"), original).unwrap();
    let result = run(root.path(), &["install:init", "--no-interaction"]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("数据库连接预检失败"));
    assert_eq!(
        fs::read_to_string(root.path().join(".env")).unwrap(),
        original
    );
    assert!(!root.path().join("routes/api.rs").exists());
}

#[test]
fn init_sqlite_probe_preserves_source_when_database_is_a_directory() {
    let root = project();
    let original = "APP_ENV=local\nDB_CONNECTION=sqlite\nDB_DATABASE=database/nested/blocked.sqlite\nAPP_KEY=01234567890123456789012345678901\n";
    fs::write(root.path().join(".env"), original).unwrap();
    fs::create_dir_all(root.path().join("database/nested/blocked.sqlite")).unwrap();
    let result = run(
        root.path(),
        &["install:init", "--no-interaction", "--without-migration"],
    );
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("数据库连接预检失败"));
    assert_eq!(
        fs::read_to_string(root.path().join(".env")).unwrap(),
        original
    );
    assert!(!root.path().join("routes/api.rs").exists());
}

#[test]
#[cfg(feature = "redis")]
fn init_validates_the_redis_connection_for_a_mixed_case_session_driver() {
    let root = project();
    let environment = root.path().join(".env");
    let manifest = root.path().join("Cargo.toml");
    let original = fs::read(&manifest).unwrap();
    let dotenv = "APP_ENV=local\nAPP_KEY=01234567890123456789012345678901\nDB_CONNECTION=sqlite\nDB_DATABASE=database/init.sqlite\nSESSION_DRIVER=ReDiS\nSESSION_CONNECTION=missing-session-redis\n";
    fs::write(&environment, dotenv).unwrap();

    let result = run(
        root.path(),
        &[
            "install:init",
            "--dry-run",
            "--no-interaction",
            "--without-migration",
        ],
    );
    assert!(result.status.success(), "{result:?}");
    let result = run(
        root.path(),
        &["install:init", "--no-interaction", "--without-migration"],
    );
    assert_eq!(result.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("Redis 连接配置无效"),
        "{result:?}"
    );
    assert_eq!(fs::read_to_string(environment).unwrap(), dotenv);
    assert_eq!(fs::read(manifest).unwrap(), original);
    assert!(!root.path().join("routes/api.rs").exists());
}

#[test]
fn init_checks_the_configured_writer_before_redis_and_source_changes() {
    let root = project();
    let original = "APP_ENV=local\nAPP_KEY=01234567890123456789012345678901\nCACHE_STORE=redis\nREDIS_HOST=127.0.0.1\nREDIS_PORT=1\n";
    fs::write(root.path().join(".env"), original).unwrap();
    let probe = |settings: &[(&str, &str)], expected: &str| {
        let result = Command::new(env!("CARGO_BIN_EXE_main"))
            .args([
                "artisan",
                "install:init",
                "--no-interaction",
                "--without-migration",
            ])
            .env("APP_BASE_PATH", root.path())
            .env_remove("DATABASE_URL")
            .envs(settings.iter().copied())
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(
            !result.status.success() && error.contains(expected),
            "{error}"
        );
        assert_eq!(
            fs::read_to_string(root.path().join(".env")).unwrap(),
            original
        );
        assert!(!root.path().join("routes/api.rs").exists());
    };
    let redis = "Redis 连接预检失败";
    probe(
        &[
            ("DB_CONNECTION", "sqlite"),
            ("DB_DATABASE", "nested/init.sqlite"),
        ],
        redis,
    );
    assert!(root.path().join("nested/init.sqlite").is_file());
    for (driver, variable) in [
        ("mysql", "TEST_INIT_MYSQL_URL"),
        ("pgsql", "TEST_INIT_POSTGRES_URL"),
    ] {
        let Ok(url) = std::env::var(variable) else {
            assert!(std::env::var_os("REQUIRE_INIT_SERVERS").is_none());
            continue;
        };
        probe(&[("DB_CONNECTION", driver), ("DB_URL", &url)], redis);
        let unavailable = if driver == "mysql" {
            "mysql://invalid@127.0.0.1:1/missing"
        } else {
            "postgres://invalid@127.0.0.1:1/missing"
        };
        probe(
            &[
                ("DB_CONNECTION", driver),
                ("DB_URL", unavailable),
                ("DB_WRITE_URL", &url),
            ],
            redis,
        );
        probe(
            &[
                ("DB_CONNECTION", driver),
                ("DB_URL", &url),
                ("DB_WRITE_URL", unavailable),
            ],
            "数据库连接预检失败",
        );
    }
}

#[test]
fn init_checks_the_process_database_url_before_mutating_source() {
    let root = project();
    let original = "APP_ENV=local\nAPP_KEY=01234567890123456789012345678901\nDB_CONNECTION=sqlite\nDB_URL=sqlite:legacy.sqlite\n";
    fs::write(root.path().join(".env"), original).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_main"))
        .args([
            "artisan",
            "install:init",
            "--no-interaction",
            "--without-migration",
        ])
        .env("APP_BASE_PATH", root.path())
        .env("DATABASE_URL", "sqlite:missing.sqlite?mode=ro")
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("数据库连接预检失败"));
    assert_eq!(
        fs::read_to_string(root.path().join(".env")).unwrap(),
        original
    );
    assert!(!root.path().join("legacy.sqlite").exists());
    assert!(!root.path().join("routes/api.rs").exists());
}

#[test]
fn init_validates_project_and_exposes_help() {
    let root = project();
    fs::write(root.path().join("Cargo.toml"), "[broken").unwrap();
    let result = run(root.path(), &["install:init", "--dry-run"]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("Invalid Cargo.toml"));
    let help = run(root.path(), &["help", "install:init"]);
    assert!(help.status.success());
    let output = String::from_utf8_lossy(&help.stdout);
    for flag in ["--force", "--dry-run", "--without-migration"] {
        assert!(output.contains(flag));
    }
}

#[test]
fn individual_installer_rejects_concurrent_source_mutation() {
    let root = project();
    fs::create_dir(root.path().join("tmp")).unwrap();
    let lock = fs::File::create(root.path().join("tmp/artisan-source.lock")).unwrap();
    lock.lock().unwrap();
    let result = run(root.path(), &["install:grpc"]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("Cannot acquire installation lock"));
    assert!(!root.path().join("routes/grpc.rs").exists());
    drop(lock);
    fs::write(
        root.path().join("bootstrap/app.rs"),
        ".with_middleware(|_, _| {})\n",
    )
    .unwrap();
    extension_installation::cargo_fixture(root.path(), "fixture");
    let retry = run(root.path(), &["install:grpc"]);
    assert!(
        retry.status.success(),
        "{}",
        String::from_utf8_lossy(&retry.stderr)
    );
    assert!(root.path().join("routes/grpc.rs").exists());
}

#[test]
fn production_init_requires_explicit_force() {
    let root = project();
    fs::write(
        root.path().join(".env"),
        "APP_ENV=production\nDB_CONNECTION=mysql\nDB_HOST=127.0.0.1\nDB_PORT=1\n",
    )
    .unwrap();
    let result = run(root.path(), &["install:init", "--no-interaction"]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("production migrations require"));
    assert!(!root.path().join("tmp").exists());
}

#[test]
fn installation_commands_are_discoverable_only_under_install() {
    let root = project();
    let before = fs::read(root.path().join(".env")).unwrap();
    let list = run(root.path(), &["list", "install"]);
    assert!(list.status.success(), "{list:?}");
    let commands = String::from_utf8_lossy(&list.stdout);
    for command in ["install:init", "install:full"] {
        assert!(commands.contains(command), "{commands}");
        let help = run(root.path(), &["help", command]);
        assert!(help.status.success(), "{help:?}");
        let usage = String::from_utf8_lossy(&help.stdout);
        assert!(
            usage.contains(command) && usage.contains("--dry-run"),
            "{usage}"
        );
    }
    for removed in ["init", "init:full"] {
        for args in [
            vec![removed],
            vec![removed, "--dry-run"],
            vec!["help", removed],
        ] {
            let output = run(root.path(), &args);
            assert_eq!(output.status.code(), Some(1), "{args:?} {output:?}");
        }
    }
    assert_eq!(fs::read(root.path().join(".env")).unwrap(), before);
    assert!(!root.path().join("tmp/artisan-source.lock").exists());
}

#[test]
fn invalid_existing_key_is_rejected_without_rotation() {
    let root = project();
    let text = "APP_ENV=local\nAPP_KEY=do-not-rotate-me\n";
    fs::write(root.path().join(".env"), text).unwrap();
    let result = run(root.path(), &["install:init", "--no-interaction"]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("Existing keys were preserved"));
    assert_eq!(fs::read_to_string(root.path().join(".env")).unwrap(), text);
    assert!(!root.path().join("tmp").exists());
}

#[test]
fn sms_credentials_are_required_without_writing_configuration() {
    for (driver, key) in [
        ("aliyun", "SMS_ALIYUN_ACCESS_KEY_ID"),
        ("tencent", "SMS_TENCENT_SECRET_ID"),
        ("twilio", "SMS_TWILIO_ACCOUNT_SID"),
        ("vonage", "SMS_VONAGE_API_KEY"),
        ("smsbao", "SMS_SMSBAO_USERNAME"),
        ("yunpian", "SMS_YUNPIAN_API_KEY"),
    ] {
        let root = project();
        let original = format!("APP_ENV=local\nSMS_DRIVER={driver}\n");
        fs::write(root.path().join(".env"), &original).unwrap();
        assert!(
            run(
                root.path(),
                &["install:init", "--dry-run", "--extensions=api"]
            )
            .status
            .success()
        );
        let result = run(
            root.path(),
            &["install:init", "--no-interaction", "--extensions=sms"],
        );
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains(key));
        assert_eq!(
            fs::read_to_string(root.path().join(".env")).unwrap(),
            original
        );
        assert!(!root.path().join("tmp").exists());
    }
}

#[test]
fn init_reads_selected_environment_without_touching_the_default_file() {
    let root = project();
    let default = fs::read_to_string(root.path().join(".env")).unwrap();
    let selected = "APP_ENV=local\nDB_CONNECTION=pgsql\nAPP_KEY=01234567890123456789012345678901\n";
    fs::write(root.path().join(".env.acceptance"), selected).unwrap();
    let result = run(
        root.path(),
        &["install:init", "--dry-run", "--env=acceptance"],
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stdout).contains("database=pgsql"));
    assert!(String::from_utf8_lossy(&result.stdout).contains(".env.acceptance:"));
    assert_eq!(
        fs::read_to_string(root.path().join(".env")).unwrap(),
        default
    );
    assert_eq!(
        fs::read_to_string(root.path().join(".env.acceptance")).unwrap(),
        selected
    );
    assert!(!root.path().join("tmp").exists());
}

#[test]
fn init_selects_extensions_and_adds_reverb_channel_dependency() {
    let root = project();
    let result = run(
        root.path(),
        &["install:init", "--dry-run", "--extensions=grpc,grpc"],
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = String::from_utf8_lossy(&result.stdout);
    assert!(output.contains("Selected extensions: grpc."));
    assert!(output.contains("routes/grpc.rs:"));
    assert!(!output.contains("routes/api.rs:"));
    assert!(!output.contains("routes/channels.rs:"));
    let result = run(
        root.path(),
        &["install:init", "--dry-run", "--extensions=reverb"],
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = String::from_utf8_lossy(&result.stdout);
    assert!(output.contains("Selected extensions: reverb,broadcasting."));
    assert!(output.contains("routes/channels.rs:"));
    assert!(!output.contains("routes/api.rs:"));
    assert!(!root.path().join("tmp").exists());
}

#[test]
fn init_rejects_unknown_extensions_before_mutating_files() {
    let root = project();
    let original = fs::read(root.path().join(".env")).unwrap();
    for choice in ["typo", "api,", "all,api", ""] {
        let result = run(
            root.path(),
            &[
                "install:init",
                "--no-interaction",
                &format!("--extensions={choice}"),
            ],
        );
        assert!(!result.status.success(), "unexpected success for {choice}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(
            error.contains("Unknown initialization extension") || error.contains("on its own"),
            "{error}"
        );
        assert_eq!(fs::read(root.path().join(".env")).unwrap(), original);
        assert!(!root.path().join("tmp").exists());
        assert!(!root.path().join("routes/api.rs").exists());
    }
}

#[test]
fn init_requires_reverb_selection_for_active_reverb_configuration() {
    let root = project();
    for setting in ["REVERB_ENABLED=true", "BROADCAST_CONNECTION=reverb"] {
        let original = format!("APP_ENV=local\n{setting}\n");
        fs::write(root.path().join(".env"), &original).unwrap();
        let result = run(
            root.path(),
            &["install:init", "--dry-run", "--extensions=api"],
        );
        assert!(!result.status.success());
        // 未编入驱动时，应用启动会先于 install:init 校验默认广播连接。
        let expected = if !cfg!(feature = "reverb") && setting == "BROADCAST_CONNECTION=reverb" {
            "Unknown broadcast driver 'reverb'"
        } else {
            "Reverb is configured but was not selected"
        };
        assert!(
            String::from_utf8_lossy(&result.stderr).contains(expected),
            "{setting}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            fs::read_to_string(root.path().join(".env")).unwrap(),
            original
        );
        assert!(!root.path().join("tmp").exists());
    }
}

#[test]
fn init_complete_profile_plan_and_authentication_dependencies_are_read_only() {
    let root = project();
    let original = fs::read(root.path().join(".env")).unwrap();
    for (selection, expected) in [
        (
            "all",
            "passport,fortify,passkeys,socialite,precognition,oidc,sso",
        ),
        ("passkeys", "passkeys,fortify"),
        ("passport", "passport,api"),
        ("sso", "sso,oidc,fortify"),
    ] {
        let result = run(
            root.path(),
            &[
                "install:init",
                "--dry-run",
                "--force",
                &format!("--extensions={selection}"),
            ],
        );
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let output = String::from_utf8_lossy(&result.stdout);
        assert!(output.contains(expected), "{output}");
        assert!(!output.contains("not ready"));
        assert_eq!(fs::read(root.path().join(".env")).unwrap(), original);
        assert!(!root.path().join("tmp").exists());
    }
    fs::write(
        root.path().join("Cargo.toml"),
        "[package]\nname='missing-feature'\nversion='0.0.0'\n",
    )
    .unwrap();
    let result = run(
        root.path(),
        &["install:init", "--dry-run", "--extensions=passport"],
    );
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("must declare"));
    assert!(!root.path().join("tmp").exists());
}

#[test]
fn init_preflights_passkey_origins_before_source_or_connection_changes() {
    let root = project();
    let original = fs::read_to_string(root.path().join(".env")).unwrap();
    for origin in [
        "http://127.0.0.1:8000",
        "https://127.0.0.1",
        "https://[::1]",
        "http://example.test",
        "https://example.test/frontend",
        "https://user:secret@example.test",
        "https://example.test#fragment",
    ] {
        let configured = format!(
            "{original}APP_URL={}\n",
            serde_json::to_string(origin).unwrap()
        );
        fs::write(root.path().join(".env"), &configured).unwrap();
        let result = run(root.path(), &["install:init", "--no-interaction"]);
        assert!(!result.status.success(), "{origin}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(
            error.contains("Passkeys requires an exact HTTPS APP_URL"),
            "{origin}: {error}"
        );
        assert_eq!(
            fs::read_to_string(root.path().join(".env")).unwrap(),
            configured
        );
        assert!(!root.path().join("tmp").exists());
        let fortify = run(
            root.path(),
            &["install:init", "--dry-run", "--extensions=fortify"],
        );
        assert!(fortify.status.success(), "{origin}");
    }
    for origin in ["http://localhost:8000", "https://example.test"] {
        fs::write(
            root.path().join(".env"),
            format!("{original}APP_URL={origin}\n"),
        )
        .unwrap();
        assert!(
            run(root.path(), &["install:init", "--dry-run"])
                .status
                .success()
        );
    }
}

#[test]
fn init_uses_the_first_repeated_environment_like_application_boot() {
    let root = project();
    for (name, database) in [("first", "mysql"), ("second", "pgsql")] {
        fs::write(root.path().join(format!(".env.{name}")), format!("APP_ENV=local\nAPP_KEY=01234567890123456789012345678901\nDB_CONNECTION={database}\n")).unwrap();
    }
    let result = run(
        root.path(),
        &["install:init", "--dry-run", "--env=first", "--env=second"],
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = String::from_utf8_lossy(&result.stdout);
    assert!(output.contains("database=mysql"), "{output}");
    assert!(output.contains(".env.first:"));
    assert!(!root.path().join("tmp").exists());
}

fn user_project() -> TestProject {
    let root = project();
    for (relative, source) in [
        ("bootstrap/app.rs", include_str!("../../bootstrap/app.rs")),
        (
            "bootstrap/providers.rs",
            include_str!("../../bootstrap/providers.rs"),
        ),
        (
            "app/providers/mod.rs",
            include_str!("../../app/providers/mod.rs"),
        ),
        (
            "app/models/user.rs",
            include_str!("../../app/models/user.rs"),
        ),
    ] {
        let target = root.path().join(relative);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, source).unwrap();
    }
    root
}
#[test]
fn user_starter_dry_run_selects_only_requested_authentication_dependencies() {
    for (profile, selected) in [("full", "user-web"), ("api", "user-api")] {
        let root = user_project();
        let before = fs::read(root.path().join(".env")).unwrap();
        let output = run(
            root.path(),
            &[
                "install:init",
                "--dry-run",
                "--starter-kit",
                profile,
                "--no-interaction",
            ],
        );
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(text.contains(selected));
        assert!(text.contains("用户认证套件"));
        assert!(!text.contains("Selected extensions: api,broadcasting"));
        assert_eq!(before, fs::read(root.path().join(".env")).unwrap());
        assert!(!root.path().join("config/user.rs").exists());
    }
}
#[test]
fn user_starter_invalid_environment_fails_before_writes() {
    for value in [
        "USER_REGISTRATION=invalid",
        "USER_TOKEN_EXPIRATION_DAYS=0",
        "USER_STARTER_PROFILE=api",
    ] {
        let root = user_project();
        let previous = fs::read_to_string(root.path().join(".env")).unwrap() + value + "\n";
        fs::write(root.path().join(".env"), &previous).unwrap();
        let output = run(
            root.path(),
            &["install:init", "--starter-kit=full", "--no-interaction"],
        );
        assert!(!output.status.success(), "{value}");
        assert_eq!(
            previous,
            fs::read_to_string(root.path().join(".env")).unwrap()
        );
        assert!(!root.path().join("config/user.rs").exists());
    }
}

#[test]
fn user_starter_process_key_is_validated_without_persisting_deployment_secrets() {
    for key in [
        "01234567890123456789012345678901",
        "",
        "null",
        "not-a-valid-key",
    ] {
        let root = user_project();
        let text = fs::read_to_string(root.path().join(".env"))
            .unwrap()
            .replace("APP_KEY=01234567890123456789012345678901", "APP_KEY=");
        fs::write(root.path().join(".env"), &text).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_main"))
            .args([
                "artisan",
                "install:init",
                "--starter-kit=full",
                "--dry-run",
                "--no-interaction",
            ])
            .env("APP_BASE_PATH", root.path())
            .env("APP_KEY", key)
            .output()
            .unwrap();
        assert_eq!(
            output.status.success(),
            key.len() == 32,
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(fs::read_to_string(root.path().join(".env")).unwrap(), text);
        assert!(!root.path().join("config/user.rs").exists());
    }
}

#[test]
fn user_starter_process_cipher_and_previous_keys_use_the_same_encryption_configuration() {
    for (cipher, key, previous, valid) in [
        ("AES-128-CBC", "0123456789012345", "", true),
        ("AES-128-GCM", "0123456789012345", "abcdefghijklmnop", true),
        (
            "AES-256-CBC",
            "01234567890123456789012345678901",
            "invalid",
            false,
        ),
        ("invalid", "01234567890123456789012345678901", "", false),
    ] {
        let root = user_project();
        let before = fs::read(root.path().join(".env")).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_main"))
            .args([
                "artisan",
                "install:init",
                "--starter-kit=full",
                "--dry-run",
                "--no-interaction",
            ])
            .env("APP_BASE_PATH", root.path())
            .env("APP_KEY", key)
            .env("APP_CIPHER", cipher)
            .env("APP_PREVIOUS_KEYS", previous)
            .output()
            .unwrap();
        assert_eq!(
            output.status.success(),
            valid,
            "{cipher}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(fs::read(root.path().join(".env")).unwrap(), before);
        assert!(!root.path().join("config/user.rs").exists());
    }
}

#[test]
fn user_starter_process_feature_configuration_is_checked_before_writes() {
    for (name, value) in [
        ("USER_REGISTRATION", "invalid"),
        ("USER_TOKEN_EXPIRATION_DAYS", "0"),
        ("USER_STARTER_PROFILE", "api"),
        ("API_PREFIX", ""),
    ] {
        let root = user_project();
        let before = fs::read(root.path().join(".env")).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_main"))
            .args([
                "artisan",
                "install:init",
                "--starter-kit=full",
                "--no-interaction",
            ])
            .env("APP_BASE_PATH", root.path())
            .env(name, value)
            .output()
            .unwrap();
        assert!(!output.status.success(), "{name}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains(name) && error.contains("尚未修改文件"),
            "{error}"
        );
        assert_eq!(fs::read(root.path().join(".env")).unwrap(), before);
        assert!(!root.path().join("config/user.rs").exists());
    }
}

#[test]
fn user_starter_validates_the_selected_api_prefix_before_loading_routes() {
    for arguments in [
        vec!["--env", "acceptance", "install:full", "--dry-run"],
        vec![
            "install:init",
            "--env=acceptance",
            "--starter-kit=api",
            "--extensions=passkeys",
            "--dry-run",
        ],
    ] {
        let root = user_project();
        let env_file = root.path().join(".env.acceptance");
        let base = fs::read_to_string(root.path().join(".env")).unwrap();
        let selected = base.replace("API_PREFIX=api/admin", "API_PREFIX=//");
        fs::write(&env_file, &selected).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_main"))
            .arg("artisan")
            .args(arguments)
            .env("APP_BASE_PATH", root.path())
            .env_remove("API_PREFIX")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains("API_PREFIX") && error.contains("尚未修改文件"),
            "{error}"
        );
        assert_eq!(fs::read_to_string(&env_file).unwrap(), selected);
        assert_eq!(fs::read_to_string(root.path().join(".env")).unwrap(), base);
        assert!(!root.path().join("config/user.rs").exists());
    }
}
