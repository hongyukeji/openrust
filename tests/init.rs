use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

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
fn init_connection_failure_preserves_existing_configuration() {
    let root = project();
    let original = "APP_ENV=local\nDB_CONNECTION=mysql\nDB_HOST=127.0.0.1\nDB_PORT=1\nDB_DATABASE=missing\nDB_USERNAME=test\nAPP_KEY=01234567890123456789012345678901\n";
    fs::write(root.path().join(".env"), original).unwrap();
    let result = run(root.path(), &["install:init", "--no-interaction"]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("Database connection"));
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
    assert!(String::from_utf8_lossy(&result.stderr).contains("Database connection"));
    assert_eq!(
        fs::read_to_string(root.path().join(".env")).unwrap(),
        original
    );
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
    let redis = "Redis connection check failed";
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
            "Database connection",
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
    assert!(String::from_utf8_lossy(&result.stderr).contains("Database connection"));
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
        ("bootstrap/app.rs", include_str!("../bootstrap/app.rs")),
        (
            "bootstrap/providers.rs",
            include_str!("../bootstrap/providers.rs"),
        ),
        (
            "app/providers/mod.rs",
            include_str!("../app/providers/mod.rs"),
        ),
        ("app/models/user.rs", include_str!("../app/models/user.rs")),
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
