use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const CLOUD_ENV: &str = "MANAGED_CLOUD";

struct AppRoot(PathBuf);

impl AppRoot {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("openrust-config-{}-{now}-{id}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn run(&self, arguments: &[&str], override_path: Option<&Path>) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_main"));
        command
            .arg("artisan")
            .args(arguments)
            .env("APP_BASE_PATH", &self.0)
            .env_remove("APP_ENV")
            .env_remove("APP_NAME")
            .env_remove("APP_CONFIG_CACHE")
            .env_remove("SESSION_DRIVER")
            .env_remove("SESSION_TABLE")
            .env_remove("BROADCAST_QUEUE_CONNECTION")
            .env_remove("MAIL_MAILER")
            .env_remove("HASH_DRIVER")
            .env_remove("BCRYPT_ROUNDS")
            .env_remove("SLACK_BOT_TOKEN")
            .env_remove("SLACK_BOT_USER_OAUTH_TOKEN")
            .env_remove("SLACK_SIGNING_SECRET")
            .env_remove("SLACK_CLIENT_ID")
            .env_remove("SLACK_CLIENT_SECRET")
            .env_remove(CLOUD_ENV);
        if let Some(path) = override_path {
            command.env("APP_CONFIG_CACHE", path);
        }
        command.output().unwrap()
    }

    fn cache(&self) -> PathBuf {
        self.0.join("storage/framework/config.json")
    }
}

impl Drop for AppRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn success(result: Output) -> String {
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

fn failed(result: Output) -> String {
    assert_eq!(result.status.code(), Some(1));
    String::from_utf8(result.stderr).unwrap()
}

#[test]
fn failed_driver_boot_reports_the_section_and_never_publishes_a_cache() {
    let root = AppRoot::new();
    for (key, value, section) in [
        ("SESSION_DRIVER", "missing-session", "会话"),
        (
            "BROADCAST_QUEUE_CONNECTION",
            "missing-broadcast-queue",
            "广播",
        ),
        ("MAIL_MAILER", "missing-mailer", "邮件"),
        ("HASH_DRIVER", "missing-driver", "密码哈希"),
        ("BCRYPT_ROUNDS", "2", "密码哈希"),
    ] {
        fs::write(root.0.join(".env"), format!("{key}={value}\n")).unwrap();
        let result = root.run(&["config:cache"], None);
        assert!(result.stdout.is_empty(), "{key}: {result:?}");
        let diagnostic = failed(result);
        assert!(
            diagnostic.contains(&format!("{section}配置无效")),
            "{key}: {diagnostic}"
        );
        assert!(!root.cache().exists(), "{key}");
    }
    fs::remove_file(root.0.join(".env")).unwrap();
    success(root.run(&["config:cache"], None));
    assert!(root.cache().is_file());
}

#[test]
fn artisan_checks_session_table_names_before_publishing_configuration() {
    let root = AppRoot::new();
    let config = root.0.join(".env");
    for table in [
        "session-table",
        "2sessions",
        "tenant.",
        "tenant.db.sessions",
    ] {
        fs::write(
            &config,
            format!("SESSION_DRIVER=database\nSESSION_TABLE={table}\n"),
        )
        .unwrap();
        let diagnostic = failed(root.run(&["config:cache"], None));
        assert!(
            diagnostic.contains("会话配置无效") && diagnostic.contains("session.table"),
            "{diagnostic}"
        );
        assert!(!root.cache().exists(), "{table}");
    }
    for (driver, canonical, table) in [
        ("DATABASE", "database", "tenant._sessions2"),
        ("FiLe", "file", "session-table"),
        ("array", "array", "session-table"),
    ] {
        fs::write(
            &config,
            format!("SESSION_DRIVER={driver}\nSESSION_TABLE={table}\n"),
        )
        .unwrap();
        success(root.run(&["config:cache"], None));
        let snapshot: serde_json::Value =
            serde_json::from_slice(&fs::read(root.cache()).unwrap()).unwrap();
        assert_eq!(snapshot["session"]["driver"], canonical);
        assert_eq!(snapshot["session"]["table"], table);
        success(root.run(&["config:clear"], None));
    }
}

#[test]
fn artisan_checks_redis_session_support_before_publishing_configuration() {
    let root = AppRoot::new();
    let config = root.0.join(".env");
    fs::write(&config, "SESSION_DRIVER=ReDiS\n").unwrap();

    let result = root.run(&["config:cache"], None);
    if openrust::foundation::starter::REDIS_ENABLED {
        success(result);
        let snapshot: serde_json::Value =
            serde_json::from_slice(&fs::read(root.cache()).unwrap()).unwrap();
        assert_eq!(snapshot["session"]["driver"], "redis");
    } else {
        let diagnostic = failed(result);
        assert!(
            diagnostic.contains("会话配置无效") && diagnostic.contains("`redis` feature"),
            "{diagnostic}"
        );
        assert!(!root.cache().exists());
        fs::write(&config, "SESSION_DRIVER=array\n").unwrap();
        success(root.run(&["config:cache"], None));
        assert!(root.cache().is_file());
    }
}

#[test]
fn artisan_freezes_configuration_until_cleared_and_bypasses_dotenv_on_cache_hit() {
    let root = AppRoot::new();
    let base = root.0.join(".env");
    fs::write(&base, "APP_NAME=Base\nAPP_ENV=local\n").unwrap();
    fs::write(
        root.0.join(".env.staging"),
        "APP_NAME=Staging\nAPP_ENV=staging\n",
    )
    .unwrap();

    let cached = success(root.run(&["config:cache", "--env=staging"], None));
    assert!(cached.contains("Configuration cached successfully"));
    let cache: serde_json::Value =
        serde_json::from_slice(&fs::read(root.cache()).unwrap()).unwrap();
    assert_eq!(cache["app"]["name"], "Staging");
    assert!(!root.0.join("bootstrap/cache").exists());

    fs::write(&base, "APP_ENV=\"unterminated\n").unwrap();
    assert!(success(root.run(&["env"], None)).contains("staging"));
    success(root.run(&["config:clear"], None));
    assert!(!root.cache().exists());
    assert!(failed(root.run(&["env"], None)).contains("invalid environment file syntax"));

    fs::write(&base, "APP_ENV=production\nAPP_NAME=Updated\n").unwrap();
    success(root.run(&["config:clear"], None));
    assert!(success(root.run(&["env"], None)).contains("production"));
}

#[test]
fn artisan_caches_slack_credentials_and_prefers_the_current_bot_token() {
    let root = AppRoot::new();
    let dotenv = root.0.join(".env");
    let read = || -> serde_json::Value {
        let config: serde_json::Value =
            serde_json::from_slice(&fs::read(root.cache()).unwrap()).unwrap();
        config["services"]["slack"].clone()
    };
    fs::write(&dotenv, "SLACK_BOT_USER_OAUTH_TOKEN=legacy\nSLACK_BOT_TOKEN=current\nSLACK_SIGNING_SECRET=signing\nSLACK_CLIENT_ID=client\nSLACK_CLIENT_SECRET=secret\n").unwrap();
    success(root.run(&["config:cache"], None));
    let slack = read();
    assert_eq!(slack["timeout"], 10);
    assert_eq!(slack["notifications"]["bot_user_oauth_token"], "current");
    assert_eq!(slack["signing_secret"], "signing");
    assert_eq!(slack["client_id"], "client");
    assert_eq!(slack["client_secret"], "secret");

    fs::write(
        &dotenv,
        "SLACK_BOT_USER_OAUTH_TOKEN=legacy\nSLACK_CLIENT_ID=updated\n",
    )
    .unwrap();
    let show = || success(root.run(&["config:show", "services.slack.client_id"], None));
    assert_eq!(show().trim(), "services.slack.client_id  client");
    success(root.run(&["config:cache"], None));
    assert_eq!(show().trim(), "services.slack.client_id  updated");
    let slack = read();
    assert_eq!(slack["notifications"]["bot_user_oauth_token"], "legacy");
    assert!(slack["signing_secret"].is_null());
    assert!(slack["client_secret"].is_null());
}

#[test]
fn artisan_caches_the_managed_cloud_setting_with_explicit_opt_out() {
    let root = AppRoot::new();
    let dotenv = root.0.join(".env");
    let read = || -> serde_json::Value {
        serde_json::from_slice(&fs::read(root.cache()).unwrap()).unwrap()
    };

    fs::write(&dotenv, format!("{CLOUD_ENV}=1\n")).unwrap();
    success(root.run(&["config:cache"], None));
    assert_eq!(read()["app"]["managed_cloud"], true);

    fs::write(&dotenv, format!("{CLOUD_ENV}=0\n")).unwrap();
    let show = || success(root.run(&["config:show", "app.managed_cloud"], None));
    assert_eq!(show().trim(), "app.managed_cloud  true");
    success(root.run(&["config:cache"], None));
    assert_eq!(read()["app"]["managed_cloud"], false);
    assert_eq!(show().trim(), "app.managed_cloud  false");
    fs::remove_file(&dotenv).unwrap();
    success(root.run(&["config:cache"], None));
    assert_eq!(read()["app"]["managed_cloud"], false);
}

#[test]
fn artisan_honors_the_selected_cache_path_without_removing_other_caches() {
    let root = AppRoot::new();
    let base = root.0.join(".env");
    let relative = Path::new("custom/config.json");
    let fallback = root.0.join(relative);
    let override_path = root.0.join("other/settings.json");
    fs::write(
        &base,
        "APP_CONFIG_CACHE=custom/config.json\nAPP_ENV=custom\n",
    )
    .unwrap();

    success(root.run(&["config:cache"], None));
    assert!(fallback.is_file());
    assert!(!root.cache().exists());
    assert!(success(root.run(&["env"], Some(relative))).contains("custom"));
    success(root.run(&["config:cache"], Some(&override_path)));
    assert!(override_path.is_file());
    success(root.run(&["config:clear"], Some(&override_path)));
    assert!(!override_path.exists());
    assert!(fallback.is_file());

    fs::write(
        &base,
        "APP_CONFIG_CACHE=custom/config.json\nAPP_ENV=updated\n",
    )
    .unwrap();
    assert!(success(root.run(&["env"], None)).contains("custom"));
    success(root.run(&["config:clear"], None));
    assert!(success(root.run(&["env"], None)).contains("updated"));
}

#[test]
fn artisan_does_not_publish_a_partial_snapshot_or_silently_clear_a_corrupt_cache() {
    let root = AppRoot::new();
    let source = root.0.join(".env");
    fs::write(&source, "APP_ENV=local\n").unwrap();
    success(root.run(&["config:cache"], None));
    fs::write(&source, "APP_ENV=\"unterminated\n").unwrap();

    assert!(
        failed(root.run(&["config:cache"], None))
            .contains("Unable to build the fresh configuration cache")
    );
    assert!(!root.cache().exists());
    let parent = root.cache().parent().unwrap().to_owned();
    assert!(fs::read_dir(parent).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".config-cache-")
    }));

    let corrupt = "redact-this-invalid-payload";
    fs::write(root.cache(), corrupt).unwrap();
    let error = failed(root.run(&["config:clear"], None));
    assert!(error.contains("invalid configuration cache"));
    assert!(!error.contains(corrupt));
    assert_eq!(fs::read_to_string(root.cache()).unwrap(), corrupt);
}
