use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::Arc,
};

use openrust::{
    bus::DatabaseBatchRepository,
    config::Repository,
    database::{Connection, DatabaseManager},
};
use serde_json::json;

static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

struct Root(PathBuf);

impl Root {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "openrust-migrations-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir_all(path.join("database")).unwrap();
        fs::File::create(path.join("database/database.sqlite")).unwrap();
        for locale in ["en", "zh-Hans", "zh-Hant"] {
            fs::create_dir_all(path.join(format!("lang/{locale}"))).unwrap();
            fs::copy(
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
                    "vendor/openrust-framework/src/localization/lang/{locale}/schema.json"
                )),
                path.join(format!("lang/{locale}/schema.json")),
            )
            .unwrap();
        }
        Self(path)
    }

    fn run(&self, environment: &str, mysql: Option<&str>, args: &[&str]) -> Output {
        self.command(environment, mysql, args).output().unwrap()
    }

    fn command(&self, environment: &str, mysql: Option<&str>, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_main"));
        command
            .current_dir(&self.0)
            .env("APP_BASE_PATH", &self.0)
            .env("APP_ENV", environment)
            .env("APP_LOCALE", "en")
            .env("APP_FALLBACK_LOCALE", "en");
        if let Some(url) = mysql {
            command
                .env(
                    "DB_CONNECTION",
                    if url.starts_with("postgres") {
                        "pgsql"
                    } else {
                        "mysql"
                    },
                )
                .env("DB_URL", url);
        } else {
            command
                .env("DB_CONNECTION", "sqlite")
                .env_remove("DB_URL")
                .env("DB_DATABASE", self.0.join("database/database.sqlite"));
        }
        command.arg("artisan").args(args);
        // 本夹具验证应用迁移；包迁移另行验收，不能改变这里的回滚顺序。
        if matches!(
            args.first().copied(),
            Some(
                "migrate"
                    | "migrate:status"
                    | "migrate:rollback"
                    | "migrate:reset"
                    | "migrate:refresh"
                    | "migrate:fresh"
            )
        ) && !args.iter().any(|arg| arg.starts_with("--path"))
        {
            command.arg("--path=database/migrations");
        }
        command
    }

    fn connection(&self, mysql: Option<&str>) -> Connection {
        let config = mysql.map_or_else(
            || json!({"driver":"sqlite","database":"database/database.sqlite"}),
            |url| json!({"url":url}),
        );
        let manager = DatabaseManager::new(
            Arc::new(Repository::new(BTreeMap::from([(
                "database".into(),
                json!({"default":"verify","connections":{"verify":config}}),
            )]))),
            self.0.clone(),
        );
        manager.connection(None).unwrap()
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn success(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

use app::testing::migrations as application_migrations;

#[test]
fn migration_registry_matches_discovered_files_in_order() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    const MIGRATIONS: &[openrust::database::migrations::MigrationEntry] = application_migrations();
    let entries = MIGRATIONS;
    assert!(
        entries
            .iter()
            .any(|entry| entry.path.ends_with("create_users_table.rs"))
    );
    for entry in entries {
        assert!(root.join(entry.path).is_file(), "{}", entry.path);
    }
    let expected = std::fs::read_dir(root.join("database/migrations"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|file| {
            file.path().extension().is_some_and(|ext| ext == "rs")
                && file
                    .file_name()
                    .to_string_lossy()
                    .starts_with(|ch: char| ch.is_ascii_digit())
        })
        .count();
    assert_eq!(entries.len(), expected);
    assert!(entries.windows(2).all(|pair| pair[0].path < pair[1].path));
    assert_eq!(
        entries.iter().map(|entry| entry.path).collect::<Vec<_>>(),
        application_migrations()
            .iter()
            .map(|entry| entry.path)
            .collect::<Vec<_>>()
    );
}

async fn assert_application_migration_ledger(db: &Connection) {
    let recorded = db
        .table("migrations")
        .pluck_values("migration")
        .await
        .unwrap();
    assert_eq!(recorded.len(), application_migrations().len());
    // 根应用迁移须各执行一次，不能以总数相等掩盖遗漏或重复。
    for entry in application_migrations() {
        let name = std::path::Path::new(entry.path)
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap();
        let expected: openrust::database::Value = name.into();
        assert_eq!(
            recorded.iter().filter(|value| **value == expected).count(),
            1
        );
    }
}

fn sanctum_migration() -> Option<&'static str> {
    application_migrations()
        .iter()
        .find(|entry| {
            entry
                .path
                .ends_with("_create_personal_access_tokens_table.rs")
        })
        .map(|entry| entry.path)
}

#[cfg(feature = "sanctum")]
async fn verify_sanctum(root: &Root, mysql: Option<&str>, db: &Connection, path: &str) {
    let run = |args: &[&str]| success(root.run("local", mysql, args));
    let migration_name = std::path::Path::new(path)
        .file_stem()
        .unwrap()
        .to_str()
        .unwrap();
    let ledger = || {
        db.table("migrations")
            .r#where("migration", "like", "%create_personal_access_tokens_table")
    };
    assert_eq!(
        ledger().pluck_values("migration").await.unwrap(),
        [migration_name.into()]
    );
    let mut schema = db.get_schema_builder();
    let columns = schema.get_columns("personal_access_tokens").await.unwrap();
    assert_eq!(
        columns
            .iter()
            .map(|column| column.name.as_str())
            .collect::<Vec<_>>(),
        [
            "id",
            "tokenable_type",
            "tokenable_id",
            "name",
            "token",
            "abilities",
            "last_used_at",
            "expires_at",
            "created_at",
            "updated_at",
        ]
    );
    let indexes = schema.get_indexes("personal_access_tokens").await.unwrap();
    for (columns, unique) in [
        (&["id"][..], true),
        (&["tokenable_type", "tokenable_id"][..], false),
        (&["token"][..], true),
        (&["expires_at"][..], false),
    ] {
        assert!(
            indexes.iter().any(|index| {
                index.unique == unique
                    && index
                        .columns
                        .iter()
                        .map(Option::as_deref)
                        .eq(columns.iter().copied().map(Some))
            }),
            "missing index on {columns:?}"
        );
    }

    let token = "a".repeat(64);
    let insert = "INSERT INTO personal_access_tokens (tokenable_type, tokenable_id, name, token) VALUES (?, ?, ?, ?)";
    db.insert(
        insert,
        &[
            "app::models::User".into(),
            42.into(),
            "device".into(),
            token.as_str().into(),
        ],
    )
    .await
    .unwrap();
    assert!(
        db.insert(
            insert,
            &[
                "app::models::Other".into(),
                42.into(),
                "other".into(),
                token.as_str().into()
            ]
        )
        .await
        .is_err()
    );
    assert!(run(&["migrate", "--path", path]).contains("Nothing to migrate"));
    assert_eq!(
        db.table("personal_access_tokens")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    assert!(run(&["migrate:rollback", "--path", path, "--step=1"]).contains("DONE"));
    assert!(!schema.has_table("personal_access_tokens").await.unwrap());
    assert_eq!(ledger().count_column("*").await.unwrap(), 0);
    assert!(run(&["migrate", "--path", path]).contains("DONE"));
    assert_eq!(
        ledger().pluck_values("migration").await.unwrap(),
        [migration_name.into()]
    );
    assert!(schema.has_table("personal_access_tokens").await.unwrap());
    assert_eq!(
        db.table("personal_access_tokens")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    assert!(run(&["migrate:rollback", "--path", path, "--step=1"]).contains("DONE"));
    assert!(!schema.has_table("personal_access_tokens").await.unwrap());
    assert!(schema.has_table("users").await.unwrap());
    assert!(run(&["migrate", "--path", path]).contains("DONE"));
    verify_token_storage(db).await;
    db.table("personal_access_tokens").delete().await.unwrap();
    let now = jiff::Timestamp::now();
    for (name, age, expired) in [
        ("explicit", 60, Some(30)),
        ("young-expiry", 60, Some(2)),
        ("old-created", 30 * 60, None),
        ("active", 1, None),
    ] {
        let timestamp = |minutes| {
            (now - jiff::SignedDuration::from_mins(minutes))
                .strftime("%Y-%m-%d %H:%M:%S")
                .to_string()
        };
        db.insert(
            "INSERT INTO personal_access_tokens (tokenable_type, tokenable_id, name, token, created_at, expires_at) VALUES (?, ?, ?, ?, ?, ?)",
            &[
                "users".into(), 42.into(), name.into(), format!("{name:0<64}").into(),
                timestamp(age).into(),
                expired.map_or(openrust::database::Value::Null, |minutes| timestamp(minutes).into()),
            ],
        ).await.unwrap();
    }
    assert!(run(&["sanctum:prune-expired"]).contains("[24 hours]"));
    assert_eq!(
        db.table("personal_access_tokens")
            .count_column("*")
            .await
            .unwrap(),
        4
    );
    std::fs::write(root.0.join(".env"), "SANCTUM_EXPIRATION=60\n").unwrap();
    assert!(run(&["sanctum:prune-expired"]).contains("[24 hours]"));
    assert_eq!(
        db.table("personal_access_tokens")
            .count_column("*")
            .await
            .unwrap(),
        3
    );
    assert!(run(&["sanctum:prune-expired", "--hours=0"]).contains("[0 hours]"));
    assert_eq!(
        db.table("personal_access_tokens")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    std::fs::remove_file(root.0.join(".env")).unwrap();
    assert!(run(&["migrate:rollback", "--path", path, "--step=1"]).contains("DONE"));
}

#[cfg(feature = "sanctum")]
async fn verify_token_storage(db: &Connection) {
    use openrust::{database::Value, sanctum::PersonalAccessTokens};

    let store = PersonalAccessTokens::new(db.clone(), "fixture_");
    let expiry = jiff::Timestamp::new(1_900_000_000, 0).unwrap();
    let issued = store
        .create_token("users", 42, "browser", &["read"], Some(expiry))
        .await
        .unwrap();
    let (id, secret) = issued.plain_text_token.split_once('|').unwrap();
    assert_eq!(id, issued.access_token.id.to_string());
    let entropy_and_checksum = secret.strip_prefix("fixture_").unwrap();
    assert_eq!(entropy_and_checksum.len(), 48);
    assert!(
        entropy_and_checksum[..40]
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric())
    );
    assert_eq!(
        &entropy_and_checksum[40..],
        format!(
            "{:08x}",
            crc32fast_for_fixture(&entropy_and_checksum.as_bytes()[..40])
        )
    );

    let stored = db
        .table("personal_access_tokens")
        .first_row()
        .await
        .unwrap()
        .unwrap();
    let Some(Value::Text(hash)) = stored.get("token") else {
        panic!("missing digest")
    };
    assert_eq!(hash.len(), 64);
    assert!(hash.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_ne!(hash, secret);
    assert!(store.find_token(hash).await.unwrap().is_none());
    for credential in [issued.plain_text_token.as_str(), secret] {
        let token = store.find_token(credential).await.unwrap().unwrap();
        assert_eq!(token.id, issued.access_token.id);
        assert_eq!(
            (token.tokenable_type.as_str(), &token.tokenable_id),
            (
                "users",
                &openrust::auth::AuthIdentifier::UnsignedInteger(42)
            )
        );
        assert_eq!(token.expires_at, Some(expiry));
        assert!(token.can("read") && token.cant("write"));
        assert!(!token.is_expired(expiry - jiff::SignedDuration::from_secs(1), None));
        assert!(!token.is_expired(expiry, None));
        assert!(token.is_expired(expiry + jiff::SignedDuration::from_secs(1), None));
        assert!(token.is_expired(
            token.created_at.unwrap() + jiff::SignedDuration::from_mins(1),
            Some(jiff::SignedDuration::from_mins(1))
        ));
    }
    for invalid in [
        "",
        "junk",
        "+1|invalid",
        "18446744073709551616|invalid",
        "1|invalid",
    ] {
        assert!(store.find_token(invalid).await.unwrap().is_none());
    }
    let (a, b) = tokio::join!(
        store.create_token("users", 42, "one", &["*"], None),
        store.create_token("users", 42, "two", &["*"], None),
    );
    let (a, b) = (a.unwrap(), b.unwrap());
    assert_ne!(a.plain_text_token.as_str(), b.plain_text_token.as_str());
    assert!(a.access_token.can("write"));
    let id = issued.access_token.id;
    assert!(!store.revoke_token("other", 42, id.clone()).await.unwrap());
    assert!(!store.revoke_token("users", 43, id.clone()).await.unwrap());
    assert!(store.revoke_token("users", 42, id.clone()).await.unwrap());
    assert!(!store.revoke_token("users", 42, id.clone()).await.unwrap());
    assert!(
        store
            .find_token(&issued.plain_text_token)
            .await
            .unwrap()
            .is_none()
    );
}

#[cfg(feature = "sanctum")]
fn crc32fast_for_fixture(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |mut crc, byte| {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & 0_u32.wrapping_sub(crc & 1));
        }
        crc
    })
}

async fn verify(mysql: Option<&str>) {
    let root = Root::new();
    let db = root.connection(mysql);
    let mut schema = db.get_schema_builder();
    for name in [
        "personal_access_tokens",
        "job_chain_deliveries",
        "job_batches_continuations",
        "job_batches_additions",
        "job_batches_outbox",
        "job_batches_jobs",
        "job_batch_jobs",
        "job_batches",
        "failed_jobs",
        "jobs",
        "cache_locks",
        "cache",
        "sessions",
        "password_reset_tokens",
        "users",
        "migrations",
    ] {
        schema.drop_if_exists(name).await.unwrap();
    }
    let run = |args: &[&str]| root.run("local", mysql, args);
    assert_eq!(run(&["migrate:status"]).status.code(), Some(1));
    let cancelled = root.run("production", mysql, &["migrate", "--no-interaction"]);
    assert_eq!(cancelled.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&cancelled.stdout).contains("cancelled"));
    let cancelled = root.run(
        "production",
        mysql,
        &["migrate", "--graceful", "--no-interaction"],
    );
    assert_eq!(cancelled.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&cancelled.stdout).contains("cancelled"));
    assert!(!schema.has_table("migrations").await.unwrap());

    let preview = success(run(&["migrate", "--pretend"]));
    assert!(preview.contains("create table") && preview.contains("users"));
    assert!(preview.contains("job_batches"));
    assert!(!schema.has_table("users").await.unwrap());
    assert_eq!(db.table("migrations").count_column("*").await.unwrap(), 0);
    assert!(success(run(&["migrate:status", "--pending"])).contains("Pending"));
    let pending = run(&["migrate:status", "--pending=17"]);
    assert_eq!(pending.status.code(), Some(17));
    assert!(String::from_utf8_lossy(&pending.stdout).contains("Pending"));

    let path = "database/migrations/0001_01_01_000000_create_users_table.rs";
    let database = match mysql {
        Some(url) if url.starts_with("postgres") => "pgsql",
        Some(_) => "mysql",
        None => "sqlite",
    };
    assert!(
        success(root.run(
            "production",
            mysql,
            &["migrate", "--force", "--database", database, "--path", path]
        ))
        .contains("DONE")
    );
    assert!(success(run(&["migrate:status"])).contains("[1] Ran"));
    assert_eq!(db.table("migrations").count_column("*").await.unwrap(), 1);
    assert!(schema.has_table("users").await.unwrap());
    assert!(schema.has_table("sessions").await.unwrap());
    schema
        .create("cache", |table| {
            table.id();
        })
        .await
        .unwrap();
    let failed = run(&["migrate"]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&failed.stderr).contains("create_cache_table"));
    let graceful = success(run(&["migrate", "--graceful"]));
    assert!(graceful.contains("WARN") && graceful.contains("create_cache_table"));
    assert_eq!(db.table("migrations").count_column("*").await.unwrap(), 1);
    assert!(schema.has_table("users").await.unwrap());
    assert!(!schema.has_table("jobs").await.unwrap());
    schema.drop("cache").await.unwrap();
    let repaired = success(run(&["migrate", "--graceful"]));
    assert!(repaired.contains("DONE") && !repaired.contains("WARN"));
    assert!(schema.has_table("cache").await.unwrap());
    assert!(schema.has_table("cache_locks").await.unwrap());
    assert!(schema.has_table("jobs").await.unwrap());
    assert!(schema.has_table("failed_jobs").await.unwrap());
    assert!(
        schema
            .has_index("failed_jobs", "failed_jobs_failed_at_index")
            .await
            .unwrap()
    );
    assert!(schema.has_table("job_batches").await.unwrap());
    let preview = success(run(&["migrate:rollback", "--pretend"]));
    assert!(preview.contains("create_cache_table:") && !preview.contains("create_users_table:"));
    assert!(schema.has_table("cache").await.unwrap());
    let rollback = success(run(&["migrate:rollback"]));
    assert!(
        rollback.contains("create_cache_table DONE")
            && !rollback.contains("create_users_table DONE")
    );
    assert!(!schema.has_table("cache").await.unwrap());
    assert!(schema.has_table("users").await.unwrap());
    assert_eq!(db.table("migrations").count_column("*").await.unwrap(), 1);
    assert!(success(run(&["migrate"])).contains("create_cache_table DONE"));
    verify_batches(db.clone()).await;
    assert!(success(run(&["migrate"])).contains("Nothing to migrate"));
    let seed = [
        "migrate",
        "--seed",
        "--seeder=MissingMigrationFixtureSeeder",
    ];
    assert_eq!(run(&seed).status.code(), Some(1));
    let graceful = success(run(&[
        "migrate",
        "--graceful",
        "--seed",
        "--seeder=MissingMigrationFixtureSeeder",
    ]));
    assert!(graceful.contains("WARN") && graceful.contains("MissingMigrationFixtureSeeder"));
    assert!(success(run(&["migrate:status", "--pending=17"])).contains("No pending migrations"));
    assert_application_migration_ledger(&db).await;
    assert!(
        success(run(&["migrate:rollback", "--pretend", "--batch", "1"])).contains("drop table")
    );
    assert!(schema.has_table("users").await.unwrap());
    assert_eq!(
        schema.has_table("personal_access_tokens").await.unwrap(),
        sanctum_migration().is_some()
    );
    assert!(!schema.has_table("sms_deliveries").await.unwrap());
    if let Some(path) = sanctum_migration() {
        #[cfg(feature = "sanctum")]
        verify_sanctum(&root, mysql, &db, path).await;
        #[cfg(not(feature = "sanctum"))]
        assert!(success(run(&["migrate:rollback", "--path", path, "--step=1"])).contains("DONE"));
    }
    assert!(success(run(&["migrate:rollback", "--step=1"])).contains("create_jobs_table"));
    assert!(!schema.has_table("job_batches").await.unwrap());
    assert!(!schema.has_table("failed_jobs").await.unwrap());
    assert!(!schema.has_table("jobs").await.unwrap());
    let upgrade = success(run(&["migrate"]));
    assert!(upgrade.contains("create_jobs_table"));
    assert!(!upgrade.contains("create_failed_jobs_table"));
    if sanctum_migration().is_some() {
        assert!(
            success(run(&["migrate:rollback", "--step=1"]))
                .contains("create_personal_access_tokens_table")
        );
    }
    assert!(success(run(&["migrate:rollback", "--step=1"])).contains("create_jobs_table"));
    assert!(!schema.has_table("failed_jobs").await.unwrap());
    assert!(!schema.has_table("jobs").await.unwrap());
    assert!(schema.has_table("cache").await.unwrap());
    assert!(success(run(&["migrate:rollback", "--step=1"])).contains("DONE"));
    assert!(!schema.has_table("cache").await.unwrap());
    assert!(schema.has_table("users").await.unwrap());
    assert!(success(run(&["migrate:rollback", "--step=1"])).contains("DONE"));
    assert!(!schema.has_table("users").await.unwrap());
    assert_eq!(db.table("migrations").count_column("*").await.unwrap(), 0);

    success(run(&["migrate:refresh"]));
    assert!(schema.has_table("users").await.unwrap());
    db.statement(
        "insert into users (name, email, password) values ('Hold', 'hold@example.test', 'example')",
        &[],
    )
    .await
    .unwrap();
    let before = db.table("migrations").count_column("*").await.unwrap();
    let output = success(run(&["migrate:refresh", "--step=1"]));
    assert_eq!(
        output
            .lines()
            .filter(|line| line.ends_with(" DONE"))
            .count(),
        2
    );
    assert!(!output.contains("create_users_table DONE"));
    assert_eq!(db.table("users").count_column("*").await.unwrap(), 1);
    assert_eq!(
        db.table("migrations").count_column("*").await.unwrap(),
        before
    );
    let output = success(run(&["migrate:refresh", "--step=0"]));
    assert!(output.contains("create_users_table DONE"));
    assert_eq!(db.table("users").count_column("*").await.unwrap(), 0);
    if mysql.is_none() {
        db.unprepared(
            "create table extra (id integer); create view extra_view as select id from extra",
        )
        .await
        .unwrap();
        success(run(&["migrate:fresh", "--drop-views"]));
        assert!(!schema.has_table("extra").await.unwrap());
        assert!(db.select("select * from extra_view", &[]).await.is_err());
        assert!(schema.has_table("users").await.unwrap());
    }
    success(run(&["migrate:reset"]));
    assert!(!schema.has_table("users").await.unwrap());
    assert!(!schema.has_table("jobs").await.unwrap());
    assert_eq!(db.table("migrations").count_column("*").await.unwrap(), 0);
}

async fn verify_batches(db: Connection) {
    let repository = DatabaseBatchRepository::new(db.clone(), "job_batches").unwrap();
    let options =
        serde_json::from_value(json!({"allowFailures": true, "application": "example"})).unwrap();
    let batch = repository.store("reports", options).await.unwrap();
    assert_eq!(
        repository.find(&batch.id).await.unwrap(),
        Some(batch.clone())
    );
    assert!(batch.allows_failures());
    assert!(!batch.finished());
    assert_eq!(batch.progress(), 0);

    let batch_id = &batch.id;
    repository.increment_total_jobs(batch_id, 8).await.unwrap();
    let mut jobs = tokio::task::JoinSet::new();
    for index in 0..8 {
        let repository = repository.clone();
        let id = batch.id.clone();
        jobs.spawn(async move {
            repository
                .decrement_pending_jobs(&id, &format!("job-{index}"))
                .await
                .unwrap()
        });
    }
    while let Some(outcome) = jobs.join_next().await {
        assert!(outcome.unwrap().is_some());
    }
    let batch = repository
        .mark_as_finished(batch_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(batch.pending_jobs, 0);
    assert_eq!(batch.progress(), 100);
    let json = serde_json::to_value(&batch).unwrap();
    assert_eq!(json["processed_jobs"], 8);
    assert_eq!(json["progress"], 100);
    assert!(json["created_at"].as_str().unwrap().ends_with('Z'));
    assert!(json.get("failed_job_ids").is_none());
    assert!(json.get("options").is_none());
    assert_eq!(json.as_object().unwrap().len(), 10);
    assert!(batch.finished());
    assert!(
        repository
            .decrement_pending_jobs(batch_id, "underflow")
            .await
            .is_err()
    );
    assert_eq!(repository.find(batch_id).await.unwrap(), Some(batch));

    let pending = repository
        .increment_total_jobs(batch_id, 2)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(pending.pending_jobs, 2);
    assert!(!pending.finished());
    for _ in 0..2 {
        let failure = repository
            .increment_failed_jobs(batch_id, "job-failed")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(failure.pending_jobs, 2);
        assert!(failure.has_failures());
        assert_eq!(failure.failed_job_ids, ["job-failed"]);
    }
    let retried = repository
        .decrement_pending_jobs(batch_id, "job-failed")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(retried.failed_jobs, 2);
    assert!(retried.failed_job_ids.is_empty());
    let cancelled = repository.cancel(batch_id).await.unwrap().unwrap();
    assert!(cancelled.cancelled());
    assert!(cancelled.canceled());
    assert_eq!(cancelled.finished_at, cancelled.cancelled_at);
    assert!(repository.delete(batch_id).await.unwrap());
    assert!(repository.find(batch_id).await.unwrap().is_none());
    assert!(repository.cancel(batch_id).await.unwrap().is_none());
    verify_batch_storage(&db, &repository).await;
}

async fn verify_batch_storage(db: &Connection, repository: &DatabaseBatchRepository) {
    let limit = repository.store("limit", Default::default()).await.unwrap();
    let maximum = i32::MAX as u32;
    let full = repository
        .increment_total_jobs(&limit.id, maximum)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(full.total_jobs, u64::from(maximum));
    assert_eq!(full.pending_jobs, full.total_jobs);
    assert!(repository.increment_total_jobs(&limit.id, 1).await.is_err());
    assert_eq!(repository.find(&limit.id).await.unwrap(), Some(full));
    db.statement(
        "update job_batches set failed_jobs = ? where id = ?",
        &[(i32::MAX - 1).into(), limit.id.as_str().into()],
    )
    .await
    .unwrap();
    let failed = repository
        .increment_failed_jobs(&limit.id, "last")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(failed.failed_jobs, u64::from(maximum));
    assert_eq!(failed.failed_job_ids, ["last"]);
    assert!(
        repository
            .increment_failed_jobs(&limit.id, "overflow")
            .await
            .is_err()
    );
    assert_eq!(repository.find(&limit.id).await.unwrap(), Some(failed));
    assert!(repository.delete(&limit.id).await.unwrap());

    let options = serde_json::from_value(json!({"data": "x".repeat(70_000)})).unwrap();
    let batch = repository.store("large", options).await.unwrap();
    let ids: Vec<_> = (0..2000)
        .map(|i| format!("00000000-0000-0000-0000-{i:012}"))
        .collect();
    db.statement(
        "update job_batches set failed_job_ids = ? where id = ?",
        &[json!(ids).to_string().into(), batch.id.as_str().into()],
    )
    .await
    .unwrap();
    if db.get_driver_name() == "sqlite" {
        db.statement("create trigger guard_batch before update of options, failed_job_ids on job_batches begin select raise(abort, 'unexpected JSON update'); end", &[]).await.unwrap();
    }
    repository.increment_total_jobs(&batch.id, 1).await.unwrap();
    repository
        .decrement_pending_jobs(&batch.id, "other")
        .await
        .unwrap();
    if db.get_driver_name() == "sqlite" {
        db.statement("drop trigger guard_batch", &[]).await.unwrap();
    }
    let stored = repository.find(&batch.id).await.unwrap().unwrap();
    assert_eq!(stored.failed_job_ids, ids);
    assert_eq!(stored.options, batch.options);
    let cutoff = jiff::Timestamp::new(10, 0).unwrap();
    for size in [199_u64, 200, 201] {
        for i in 0..size {
            let id = format!("prune-{i}");
            db.statement("insert into job_batches (id,name,total_jobs,pending_jobs,failed_jobs,failed_job_ids,options,created_at,finished_at) values (?, 'old',1,0,0,'[]',?,1,2)", &[id.as_str().into(),json!({"member_tracking":i%2==0}).to_string().into()]).await.unwrap();
            if i % 2 == 0 {
                db.statement("insert into job_batch_jobs (batch_id,job_id,status) values (?, 'member','succeeded')", &[id.into()]).await.unwrap();
            }
        }
        if size == 199 && db.get_driver_name() == "sqlite" {
            db.statement("create trigger reject_parent before delete on job_batches begin select raise(abort, 'rollback'); end", &[]).await.unwrap();
            assert!(repository.prune(cutoff).await.is_err());
            assert_eq!(
                db.table("job_batch_jobs").count_column("*").await.unwrap(),
                100
            );
            db.statement("drop trigger reject_parent", &[])
                .await
                .unwrap();
        }
        assert_eq!(repository.prune(cutoff).await.unwrap(), size);
        assert_eq!(
            db.table("job_batch_jobs").count_column("*").await.unwrap(),
            0
        );
        assert!(repository.find(&batch.id).await.unwrap().is_some());
    }
    assert!(repository.delete(&batch.id).await.unwrap());
}

#[cfg(unix)]
#[test]
fn artisan_db_selects_postgres_endpoint_and_preserves_client_status() {
    use std::os::unix::fs::PermissionsExt;
    let root = Root::new();
    let client = root.0.join("psql");
    fs::write(&client, "#!/bin/sh\n[ \"$PGPASSWORD\" = probe-secret ] || exit 23\nprintf '%s\\n' \"$@\"\nexit 17\n").unwrap();
    fs::set_permissions(&client, fs::Permissions::from_mode(0o700)).unwrap();
    for (args, host) in [
        (&["db"][..], "direct.example"),
        (&["db", "pgsql", "--pooled"][..], "pool.example"),
        (&["db", "--read"][..], "pool.example"),
        (&["db", "--write"][..], "pool.example"),
    ] {
        let result = root
            .command("local", None, args)
            .env("PATH", &root.0)
            .env("DB_CONNECTION", "pgsql")
            .env("DB_HOST", "pool.example")
            .env("DB_DIRECT_HOST", "direct.example")
            .env("DB_DATABASE", "fixture")
            .env("DB_PASSWORD", "probe-secret")
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(17), "{args:?} {result:?}");
        let stdout = String::from_utf8(result.stdout).unwrap();
        assert!(stdout.contains(host), "{args:?} {stdout}");
        assert!(!stdout.contains("probe-secret"));
    }
    let missing = root
        .command("local", None, &["db"])
        .env("PATH", &root.0)
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("sqlite3"));
    let path = root.0.join("missing.sqlite");
    let absent = root
        .command("local", None, &["db"])
        .env("DB_DATABASE", &path)
        .output()
        .unwrap();
    assert_eq!(absent.status.code(), Some(1));
    assert!(!path.exists());
}

#[tokio::test]
async fn artisan_migrations_use_a_real_sqlite_ledger() {
    verify(None).await;
}

#[tokio::test]
async fn artisan_migrations_use_a_real_mysql_ledger() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    verify(Some(&url)).await;
}

#[test]
fn artisan_generates_a_migration_without_overwriting_it() {
    let root = Root::new();
    let args = [
        "make:migration",
        "CreateInventoryTable",
        "--path",
        "database/migrations",
    ];
    let output = success(root.run("local", None, &args));
    assert!(output.contains("create_inventory_table.rs"));
    let files: Vec<_> = fs::read_dir(root.0.join("database/migrations"))
        .unwrap()
        .collect();
    assert_eq!(files.len(), 1);
    let path = files.into_iter().next().unwrap().unwrap().path();
    let original = fs::read_to_string(&path).unwrap();
    assert!(original.contains("create(\"inventory\""));
    assert!(original.contains("openrust::migration!(transaction migrate);"));
    assert!(!original.contains("drop_if_exists"));
    #[cfg(unix)]
    assert_generated_migration_compiles(&root.0);
    assert_eq!(root.run("local", None, &args).status.code(), Some(1));
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

mod forward_only_inventory {
    use openrust::database::{DatabaseResult, migrations::MigrationContext};

    async fn migrate(context: &mut MigrationContext) -> DatabaseResult<()> {
        context
            .schema()
            .create("inventory", |table| {
                table.id();
            })
            .await
    }

    openrust::migration!(migrate);
}

mod reversible_cache {
    openrust::cache::tables!();
}

#[tokio::test]
async fn forward_only_migration_blocks_entire_rollback_selection() {
    use openrust::{database::migrations::MigrationEntry, testing::TestApp};
    const INVENTORY: &str = "database/migrations/2026_01_01_000001_create_inventory_table.rs";
    const CACHE: &str = "database/migrations/2026_01_01_000002_create_cache_table.rs";
    static MIGRATIONS: &[MigrationEntry] = &[
        MigrationEntry::new(INVENTORY, &forward_only_inventory::Definition),
        MigrationEntry::new(CACHE, &reversible_cache::Definition),
    ];
    let mut app = TestApp::create(|builder| {
        builder
            .with_migrations(MIGRATIONS)
            .with_config(|root, env| {
                let connection = match (env.get("TEST_POSTGRES_URL"), env.get("TEST_MYSQL_URL")) {
                    (Some(url), _) => json!({"driver":"pgsql","url":url}),
                    (_, Some(url)) => json!({"driver":"mysql","url":url}),
                    _ => json!({"driver":"sqlite","database":root.join("forward.sqlite")}),
                };
                Ok(BTreeMap::from([
                    ("app".into(), json!({"env":"testing","locale":"en"})),
                    (
                        "database".into(),
                        json!({"default":"fixture","connections":{"fixture":connection}}),
                    ),
                ]))
            })
    })
    .unwrap();
    fs::File::create(app.root().join("forward.sqlite")).unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let schema = || db.get_schema_builder();
    db.table("inventory")
        .insert(&[BTreeMap::from([("id".into(), 1i64.into())])])
        .await
        .unwrap();

    for command in ["migrate:rollback", "migrate:reset", "migrate:refresh"] {
        let result = app.artisan([command, "--force"]).await;
        result.assert_exit_code(1);
        assert!(
            result.stderr.contains("create_inventory_table"),
            "{result:?}"
        );
        assert!(result.stderr.contains("仅支持向前执行"), "{result:?}");
        assert_eq!(db.table("inventory").count_column("*").await.unwrap(), 1);
        assert!(schema().has_table("cache").await.unwrap());
        assert!(schema().has_table("cache_locks").await.unwrap());
        assert_eq!(db.table("migrations").count_column("*").await.unwrap(), 2);
    }

    app.artisan(["migrate:rollback", "--force", "--path", CACHE])
        .await
        .assert_successful();
    assert!(!schema().has_table("cache").await.unwrap());
    assert_eq!(db.table("inventory").count_column("*").await.unwrap(), 1);
    assert_eq!(db.table("migrations").count_column("*").await.unwrap(), 1);
}

#[tokio::test]
async fn mysql_fresh_wipes_the_selected_schema() {
    let Ok(url) = std::env::var("TEST_MYSQL_WIPE_URL") else {
        return;
    };
    let root = Root::new();
    let db = root.connection(Some(&url));
    let mut schema = db.get_schema_builder();
    let run = |args: &[&str]| root.run("local", Some(&url), args);
    success(run(&["db:wipe", "--drop-views"]));
    success(run(&["migrate"]));
    db.unprepared(
        "create table wipe_parent (id bigint primary key);          create table wipe_child (parent bigint references wipe_parent(id));          create view wipe_view as select id from wipe_parent",
    ).await.unwrap();
    success(run(&["migrate:fresh", "--drop-views", "--step"]));
    assert!(!schema.has_table("wipe_parent").await.unwrap());
    assert!(db.select("select * from wipe_view", &[]).await.is_err());
    assert!(schema.has_table("users").await.unwrap());
    assert!(schema.has_table("cache").await.unwrap());
    assert!(schema.has_table("cache_locks").await.unwrap());
    assert!(schema.has_table("jobs").await.unwrap());
    assert!(schema.has_table("failed_jobs").await.unwrap());
    assert!(schema.has_table("job_batches").await.unwrap());
    assert_application_migration_ledger(&db).await;
    success(run(&["db:wipe", "--drop-views"]));
    assert!(
        schema
            .get_tables(Some(db.get_database_name()))
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
#[cfg(feature = "redis")]
async fn mysql_artisan_migrate_isolated_coordinates_two_real_processes() {
    use openrust::redis::RedisManager;
    use std::{process::Stdio, time::Duration};

    let Ok(redis_url) = std::env::var("ACCEPTANCE_REDIS_URL") else {
        return;
    };
    let Ok(mysql) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    let root = Root::new();
    let db = root.connection(Some(&mysql));
    let prefix = format!("migration-isolation-{}:", std::process::id());
    let key = format!("{prefix}framework/command-migrate");
    let redis = RedisManager::from_repository(Arc::new(Repository::new(BTreeMap::from([(
        "database".into(),
        json!({"redis":{"default":{"url":redis_url}}}),
    )]))))
    .raw_connection(None)
    .unwrap();

    let command = |args: &[&str]| {
        let mut command = root.command("local", Some(&mysql), args);
        command
            .env("CACHE_STORE", "redis")
            .env("CACHE_PREFIX", &prefix)
            .env("REDIS_PREFIX", "")
            .env("REDIS_URL", &redis_url)
            .env("REDIS_CACHE_LOCK_CONNECTION", "default");
        command
    };
    let run = |args: &[&str]| command(args).output().unwrap();
    success(run(&["migrate:install"]));
    let invalid_default = command(&["migrate", "--isolated"])
        .env("CACHE_STORE", "missing")
        .output()
        .unwrap();
    assert_eq!(invalid_default.status.code(), Some(1));
    let stderr = String::from_utf8(invalid_default.stderr).unwrap();
    assert!(stderr.contains("默认缓存存储 `missing` 未定义"), "{stderr}");

    let unavailable = command(&["migrate", "--isolated"])
        .env("REDIS_CACHE_LOCK_CONNECTION", "missing")
        .output()
        .unwrap();
    assert_eq!(unavailable.status.code(), Some(1));
    assert!(
        String::from_utf8(unavailable.stderr)
            .unwrap()
            .contains("Command isolation lock")
    );
    assert_eq!(db.table("migrations").count_column("*").await.unwrap(), 0);

    let mut gate = db.begin_transaction().await.unwrap();
    // The empty InnoDB ledger range prevents the first process from recording a migration.
    gate.select("select id from migrations where id >= 0 for update", &[])
        .await
        .unwrap();
    let mut holder = tokio::process::Command::from(command(&["migrate", "--isolated"]))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let owner = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            assert!(
                holder.try_wait().unwrap().is_none(),
                "migration holder exited early"
            );
            if let Some(owner) = redis.get(&key).await.unwrap() {
                break owner;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("migration holder acquired the cache lock");
    let ttl = redis.command("TTL", &[key.as_bytes()]).await.unwrap();
    assert!(matches!(ttl, openrust::redis::Value::Int(3500..=3600)));
    assert!(
        success(run(&["migrate", "--isolated"]))
            .contains("The [migrate] command is already running.")
    );
    let skipped = run(&["migrate", "--isolated=19", "--database=mysql"]);
    assert_eq!(skipped.status.code(), Some(19));
    assert!(
        String::from_utf8(skipped.stdout)
            .unwrap()
            .contains("The [migrate] command is already running.")
    );
    assert_eq!(redis.get(&key).await.unwrap(), Some(owner));

    gate.roll_back(None).await.unwrap();
    let output = tokio::time::timeout(Duration::from_secs(15), holder.wait_with_output())
        .await
        .expect("migration holder finished after releasing the ledger")
        .unwrap();
    success(output);
    assert!(redis.get(&key).await.unwrap().is_none());
    assert!(db.table("migrations").count_column("*").await.unwrap() > 0);
    let failed = run(&["migrate", "--isolated", "--database=missing"]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(redis.get(&key).await.unwrap().is_none());
    assert!(success(run(&["migrate", "--isolated"])).contains("Nothing to migrate."));

    let database_cache = root
        .command("local", Some(&mysql), &["migrate", "--isolated"])
        .env("CACHE_STORE", "database")
        .env("CACHE_PREFIX", &prefix)
        .output()
        .unwrap();
    assert!(success(database_cache).contains("Nothing to migrate."));
    // 自动清理有自己的租约，迁移命令退出后只允许保留该行。
    let prune_key = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, b"cache:prune:cache")
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let lock_keys = db
        .table("cache_locks")
        .pluck::<String>("key")
        .await
        .unwrap();
    assert!(
        lock_keys.iter().all(|key| key == &prune_key),
        "迁移退出后仍有意外的锁：{lock_keys:?}"
    );
}

#[tokio::test]
async fn sqlite_artisan_creates_only_approved_missing_database_files() {
    let root = Root::new();
    let migration = application_migrations()[0].path;
    let target = root.0.join("database/app file.sqlite");
    let migrate = |path: &str, flags: &[&str]| {
        root.command("local", None, &["migrate", "--path", migration])
            .env("DB_DATABASE", path)
            .args(flags)
            .output()
            .unwrap()
    };
    let rejected = migrate("database/app file.sqlite", &["--no-interaction"]);
    assert_eq!(rejected.status.code(), Some(1));
    assert!(!target.exists());
    success(migrate(
        "database/app file.sqlite",
        &["--no-interaction", "--force"],
    ));
    assert!(target.is_file());
    assert!(
        success(migrate("database/app file.sqlite", &["--no-interaction"]))
            .contains("Nothing to migrate.")
    );

    for options in ["mode=ro", "immutable=1"] {
        let readonly = root
            .command("local", None, &["migrate", "--force"])
            .env(
                "DB_URL",
                format!("sqlite://database/readonly.sqlite?{options}"),
            )
            .output()
            .unwrap();
        assert_eq!(readonly.status.code(), Some(1));
        assert!(!root.0.join("database/readonly.sqlite").exists());
    }
    let url = root
        .command("local", None, &["migrate", "--force", "--path", migration])
        .env("DB_URL", "sqlite://database/url%20file.sqlite")
        .output()
        .unwrap();
    success(url);
    assert!(root.0.join("database/url file.sqlite").is_file());

    let directory = migrate("database", &["--force"]);
    assert_eq!(directory.status.code(), Some(1));
    assert!(root.0.join("database").is_dir());
    let orphan = migrate("absent/orphan.sqlite", &["--force"]);
    assert_eq!(orphan.status.code(), Some(1));
    assert!(!root.0.join("absent").exists());

    let corrupt = root.0.join("database/corrupt.sqlite");
    fs::write(&corrupt, "existing file").unwrap();
    let failed = migrate("database/corrupt.sqlite", &["--force"]);
    assert_eq!(failed.status.code(), Some(1));
    assert_eq!(fs::read_to_string(corrupt).unwrap(), "existing file");

    let fresh = root
        .command(
            "local",
            None,
            &["migrate:fresh", "--no-interaction", "--path", migration],
        )
        .env("DB_DATABASE", "database/fresh.sqlite")
        .output()
        .unwrap();
    success(fresh);
    assert!(root.0.join("database/fresh.sqlite").is_file());
}

#[tokio::test]
async fn sqlite_artisan_dumps_and_restores_schema_and_migration_history() {
    let source = Root::new();
    let database = source.connection(None);
    let migration = application_migrations()[0].path;
    let name = std::path::Path::new(migration)
        .file_stem()
        .unwrap()
        .to_str()
        .unwrap();
    success(source.run("local", None, &["migrate", "--path", migration]));
    database
        .unprepared(
            "CREATE TABLE snapshot_rows (id integer PRIMARY KEY AUTOINCREMENT, label text);
             CREATE INDEX snapshot_label ON snapshot_rows (label);
             CREATE VIEW snapshot_view AS SELECT label FROM snapshot_rows;
             CREATE TRIGGER snapshot_label_trim AFTER INSERT ON snapshot_rows BEGIN
                 UPDATE snapshot_rows SET label = trim(new.label) WHERE id = new.id;
             END;
             CREATE VIRTUAL TABLE snapshot_bounds USING rtree(id, min_x, max_x);
             INSERT INTO snapshot_rows (id, label) VALUES (99, 'business data to exclude');
             INSERT INTO snapshot_bounds VALUES (99, 0, 10)",
        )
        .await
        .unwrap();
    success(source.run("local", None, &["schema:dump"]));
    let snapshot = source.0.join("database/schema/sqlite-schema.sql");
    let dump = fs::read_to_string(&snapshot).unwrap();
    for expected in [
        "CREATE INDEX snapshot_label",
        "CREATE TRIGGER snapshot_label_trim",
        "CREATE VIRTUAL TABLE snapshot_bounds",
        name,
    ] {
        assert!(dump.contains(expected), "{expected}");
    }
    for excluded in [
        "sqlite_sequence",
        "snapshot_bounds_node",
        "business data to exclude",
    ] {
        assert!(!dump.contains(excluded), "{excluded}");
    }
    success(source.run(
        "local",
        None,
        &[
            "schema:dump",
            "--without-migration-data",
            "--path=structure.sql",
        ],
    ));
    assert!(
        !fs::read_to_string(source.0.join("structure.sql"))
            .unwrap()
            .contains(name)
    );
    for reserved in ["database/database.sqlite", "database/database.sqlite-wal"] {
        let result = source.run("local", None, &["schema:dump", "--path", reserved]);
        assert_eq!(result.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&result.stderr)
                .contains("snapshot path is a SQLite database file")
        );
    }
    assert_eq!(
        database
            .table("snapshot_rows")
            .count_column("*")
            .await
            .unwrap(),
        1
    );

    let target = Root::new();
    success(target.run("local", None, &["migrate:install"]));
    fs::write(
        target.0.join("broken.sql"),
        "CREATE TABLE partial_snapshot (id int); INVALID SQL;",
    )
    .unwrap();
    let failed = target.run("local", None, &["migrate", "--schema-path=broken.sql"]);
    assert_eq!(failed.status.code(), Some(1));
    let restored = target.connection(None);
    let mut schema = restored.get_schema_builder();
    assert!(!schema.has_table("partial_snapshot").await.unwrap());
    assert_eq!(
        restored
            .table("migrations")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    let path = snapshot.to_str().unwrap();
    let options = ["migrate", "--schema-path", path, "--path", migration];
    let output = success(target.run("local", None, &options));
    assert!(output.contains("Loading stored database schemas."));
    assert!(output.contains("Nothing to migrate."));
    assert!(schema.has_view("snapshot_view").await.unwrap());
    assert_eq!(
        restored
            .table("migrations")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        restored
            .table("snapshot_rows")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        restored
            .table("snapshot_bounds")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    restored
        .statement(
            "INSERT INTO snapshot_rows (label) VALUES (' trimmed ')",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(
        restored
            .table("snapshot_view")
            .value_untyped("label")
            .await
            .unwrap(),
        "trimmed".into()
    );
    assert_eq!(
        restored
            .table("snapshot_rows")
            .value_untyped("id")
            .await
            .unwrap(),
        1.into()
    );
    let fresh = success(target.run(
        "local",
        None,
        &[
            "migrate:fresh",
            "--drop-views",
            "--schema-path",
            path,
            "--path",
            migration,
        ],
    ));
    assert!(fresh.contains("Loading stored database schemas."));
    assert!(schema.has_view("snapshot_view").await.unwrap());
    assert_eq!(
        restored
            .table("snapshot_rows")
            .count_column("*")
            .await
            .unwrap(),
        0
    );

    let memory = success(
        target
            .command("local", None, &options)
            .env("DB_DATABASE", ":memory:")
            .output()
            .unwrap(),
    );
    assert!(memory.contains("Loading stored database schemas."));
    assert!(memory.contains("Nothing to migrate."));
}

#[tokio::test]
async fn mysql_artisan_dumps_and_restores_schema_and_migration_history() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    if std::env::var_os("TEST_SCHEMA_DUMP").is_none() {
        return;
    }
    artisan_dumps_and_restores_schema_and_migration_history("mysql", &url).await;
}

#[tokio::test]
async fn mariadb_artisan_dumps_and_restores_schema_and_migration_history() {
    let Ok(url) = std::env::var("TEST_MARIADB_SCHEMA_URL") else {
        assert!(std::env::var_os("REQUIRE_MARIADB_SCHEMA").is_none());
        return;
    };
    artisan_dumps_and_restores_schema_and_migration_history("mariadb", &url).await;
}

async fn artisan_dumps_and_restores_schema_and_migration_history(driver: &str, url: &str) {
    let root = Root::new();
    let db = root.connection(Some(url));
    let run = |args: &[&str]| {
        root.command("local", Some(url), args)
            .env("DB_CONNECTION", driver)
            .output()
            .unwrap()
    };
    let source = application_migrations()[0].path;
    let name = std::path::Path::new(source)
        .file_stem()
        .unwrap()
        .to_str()
        .unwrap();
    success(run(&["migrate", "--path", source]));
    db.statement(
        "create table snapshot_rows (id int auto_increment primary key, label varchar(60))",
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "insert into snapshot_rows (id, label) values (140, 'application data to exclude')",
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "create view snapshot_view as select label from snapshot_rows",
        &[],
    )
    .await
    .unwrap();
    db.unprepared("create trigger snapshot_row_insert before insert on snapshot_rows for each row set new.label = upper(new.label)")
        .await
        .unwrap();
    db.unprepared("create procedure snapshot_ready() select 1")
        .await
        .unwrap();
    success(run(&["schema:dump", "--database", driver]));
    let snapshot = root.0.join(format!("database/schema/{driver}-schema.sql"));
    let dump = fs::read_to_string(&snapshot).unwrap();
    assert!(dump.contains("CREATE TABLE `snapshot_rows`") && dump.contains("snapshot_view"));
    assert!(dump.contains("INSERT INTO `migrations`") && dump.contains(name));
    assert!(!dump.contains("application data to exclude") && !dump.contains("AUTO_INCREMENT=141"));
    success(run(&[
        "schema:dump",
        "--path=database/schema/structure.sql",
        "--without-migration-data",
    ]));
    let structure = fs::read_to_string(root.0.join("database/schema/structure.sql")).unwrap();
    assert!(structure.contains("CREATE TABLE `migrations`"));
    assert!(!structure.contains("INSERT INTO `migrations`"));
    assert_eq!(fs::read_to_string(&snapshot).unwrap(), dump);

    let source_path = root.0.join(source);
    let applications = source_path.parent().unwrap();
    fs::create_dir_all(applications).unwrap();
    fs::write(&source_path, "migration source").unwrap();
    fs::write(applications.join("mod.rs"), "module glue").unwrap();
    fs::write(applications.join("notes.txt"), "unrelated").unwrap();
    let conflicting_output = format!("--path={source}");
    assert_eq!(
        run(&["schema:dump", "--prune", &conflicting_output])
            .status
            .code(),
        Some(1)
    );
    assert_eq!(
        fs::read_to_string(&source_path).unwrap(),
        "migration source"
    );
    success(run(&["schema:dump", "--prune"]));
    assert!(!source_path.exists());
    assert!(applications.join("mod.rs").is_file() && applications.join("notes.txt").is_file());

    success(run(&["db:wipe", "--drop-views"]));
    let mut schema = db.get_schema_builder();
    assert!(success(run(&["migrate", "--pretend"])).contains(name));
    assert!(!schema.has_table("snapshot_rows").await.unwrap());
    let invalid = root.0.join("database/schema/invalid.sql");
    fs::write(&invalid, "THIS IS INVALID SQL;").unwrap();
    let failed = run(&["migrate", "--schema-path=database/schema/invalid.sql"]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&failed.stderr)
            .contains(&format!("database schema command {driver} failed"))
    );
    assert!(!schema.has_table("migrations").await.unwrap());

    let output = success(run(&["migrate"]));
    assert!(output.contains("Loading stored database schemas."));
    assert!(!output.contains(&format!("{name} DONE")));
    assert!(schema.has_table("snapshot_rows").await.unwrap());
    assert!(schema.has_view("snapshot_view").await.unwrap());
    assert_eq!(
        db.table("snapshot_rows").count_column("*").await.unwrap(),
        0
    );
    db.statement(
        "insert into snapshot_rows (label) values ('trigger restored')",
        &[],
    )
    .await
    .unwrap();
    assert_eq!(
        db.table("snapshot_rows")
            .value_untyped("label")
            .await
            .unwrap(),
        "TRIGGER RESTORED".into()
    );
    assert_eq!(db.scalar("select count(*) from information_schema.routines where routine_schema = database() and routine_name = 'snapshot_ready'", &[])
        .await
        .unwrap(), 1.into());
    assert!(db.table("migrations").count_column("*").await.unwrap() > 1);
    let output = success(run(&["migrate"]));
    assert!(output.contains("Nothing to migrate."));
    assert!(!output.contains("Loading stored database schemas."));
    let custom = root.0.join("database/schema/custom.sql");
    fs::rename(&snapshot, &custom).unwrap();
    let output = success(run(&[
        "migrate:fresh",
        "--drop-views",
        "--schema-path=database/schema/custom.sql",
    ]));
    assert!(output.contains("Loading stored database schemas."));
    assert!(!output.contains(&format!("{name} DONE")));
    assert!(schema.has_view("snapshot_view").await.unwrap());
    assert_eq!(
        db.table("snapshot_rows").count_column("*").await.unwrap(),
        0
    );

    let (endpoint, _) = url.rsplit_once('/').unwrap();
    let missing_name = "openrust-refresh-missing";
    let missing = format!("{endpoint}/{missing_name}");
    let failed = root
        .command("local", Some(&missing), &["migrate:refresh", "--force"])
        .env("DB_CONNECTION", driver)
        .output()
        .unwrap();
    assert_eq!(failed.status.code(), Some(1));
    assert!(
        !db.table("information_schema.schemata")
            .r#where("schema_name", "=", missing_name)
            .exists()
            .await
            .unwrap()
    );

    fs::rename(custom, snapshot).unwrap();
    success(run(&["db:wipe", "--drop-views"]));
    let output = success(run(&["migrate:refresh", "--no-interaction"]));
    assert!(output.contains("Loading stored database schemas."));
    assert!(!output.contains(&format!("{name} DONE")));
    assert!(schema.has_view("snapshot_view").await.unwrap());
    assert_eq!(
        db.table("snapshot_rows").count_column("*").await.unwrap(),
        0
    );
    assert!(db.table("migrations").count_column("*").await.unwrap() > 1);
}

#[tokio::test]
async fn mysql_artisan_creates_only_confirmed_missing_databases() {
    let Ok(url) = std::env::var("TEST_MYSQL_URL") else {
        assert!(std::env::var_os("REQUIRE_MYSQL").is_none());
        return;
    };
    if std::env::var_os("TEST_DATABASE_CREATION").is_none() {
        return;
    }
    let root = Root::new();
    let admin = root.connection(Some(&url));
    let exists = |name: &str| {
        let admin = admin.clone();
        let name = name.to_owned();
        async move {
            admin
                .table("information_schema.schemata")
                .r#where("schema_name", "=", name.as_str())
                .exists()
                .await
                .unwrap()
        }
    };
    let (endpoint, _) = url.rsplit_once('/').expect("MySQL fixture database");
    let name = "openrust-migrate-create";
    let target = format!("{endpoint}/{name}");
    assert!(!exists(name).await);
    let run = |environment, args: &[&str]| root.run(environment, Some(target.as_str()), args);

    assert_eq!(
        run("local", &["migrate", "--no-interaction"]).status.code(),
        Some(1)
    );
    assert_eq!(
        run("production", &["migrate", "--no-interaction"])
            .status
            .code(),
        Some(1)
    );
    assert_eq!(
        run("local", &["migrate", "--force", "--database=mysql::read"])
            .status
            .code(),
        Some(1)
    );
    assert!(!exists(name).await);

    let output = success(run(
        "production",
        &["migrate", "--database=mysql", "--force", "--no-interaction"],
    ));
    assert!(output.contains("create_users_table DONE"));
    assert!(exists(name).await);
    let created = root.connection(Some(target.as_str()));
    assert!(
        created
            .get_schema_builder()
            .has_table("users")
            .await
            .unwrap()
    );
    let recorded = created.table("migrations").count_column("*").await.unwrap();
    assert!(recorded > 0);
    assert!(
        success(run("local", &["migrate", "--no-interaction"])).contains("Nothing to migrate.")
    );
    assert_eq!(
        created.table("migrations").count_column("*").await.unwrap(),
        recorded
    );

    let denied_name = "openrust-create-denied";
    let (_, host) = endpoint
        .rsplit_once('@')
        .expect("MySQL fixture credentials");
    let denied = format!("mysql://migration_reader:fixture-password@{host}/{denied_name}");
    let failure = root.run("local", Some(denied.as_str()), &["migrate", "--force"]);
    assert_eq!(failure.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&failure.stderr).contains("database create database failed"));
    assert!(!exists(denied_name).await);

    let fresh_name = "openrust-fresh-create";
    let fresh_url = format!("{endpoint}/{fresh_name}");
    let fresh = |environment, args: &[&str]| root.run(environment, Some(&fresh_url), args);
    assert_eq!(
        fresh("production", &["migrate:fresh", "--no-interaction"])
            .status
            .code(),
        Some(1)
    );
    assert!(!exists(fresh_name).await);
    assert!(
        success(fresh("local", &["migrate:fresh", "--no-interaction"]))
            .contains("create_users_table DONE")
    );
    let fresh_db = root.connection(Some(&fresh_url));
    assert!(
        fresh_db
            .get_schema_builder()
            .has_table("users")
            .await
            .unwrap()
    );
    assert!(
        fresh_db
            .table("migrations")
            .count_column("*")
            .await
            .unwrap()
            > 0
    );

    let existing_name = "openrust-fresh-no-ledger";
    let existing_url = format!("{endpoint}/{existing_name}");
    admin
        .get_schema_builder()
        .create_database(existing_name)
        .await
        .unwrap();
    let existing = root.connection(Some(&existing_url));
    existing
        .statement(
            "create table independent_sentinel (id int primary key)",
            &[],
        )
        .await
        .unwrap();
    success(root.run(
        "local",
        Some(&existing_url),
        &["migrate:fresh", "--no-interaction"],
    ));
    assert!(
        existing
            .get_schema_builder()
            .has_table("independent_sentinel")
            .await
            .unwrap()
    );
    assert!(
        existing
            .get_schema_builder()
            .has_table("users")
            .await
            .unwrap()
    );
    // 测试先后使用默认驱动和 SQLx 时，各自从缺库状态开始。
    for name in [name, fresh_name, existing_name] {
        assert!(
            admin
                .get_schema_builder()
                .drop_database_if_exists(name)
                .await
                .unwrap()
        );
    }
}

mod generated_sessions {
    include!("../../vendor/openrust-framework/src/database/console/migrations/sessions.rs.stub");
}

#[tokio::test]
async fn independent_table_migrations_rollback_only_their_own_tables() {
    use openrust::{
        database::migrations::MigrationEntry,
        queue::{FailedJobsTable, JobBatchTables, JobsTable},
        testing::TestApp,
    };
    static MIGRATIONS: &[MigrationEntry] = &[
        MigrationEntry::new(
            "database/migrations/2026_01_01_000001_create_jobs_table.rs",
            &JobsTable,
        ),
        MigrationEntry::new(
            "database/migrations/2026_01_01_000002_create_job_batches_table.rs",
            &JobBatchTables,
        ),
        MigrationEntry::new(
            "database/migrations/2026_01_01_000003_create_failed_jobs_table.rs",
            &FailedJobsTable,
        ),
        MigrationEntry::new(
            "database/migrations/2026_01_01_000004_create_sessions_table.rs",
            &generated_sessions::Definition,
        ),
    ];
    let mut app = TestApp::create(|builder| {
        builder
            .with_migrations(MIGRATIONS)
            .with_config(|root, env| {
                let mut connection = match (env.get("TEST_POSTGRES_URL"), env.get("TEST_MYSQL_URL"))
                {
                    (Some(url), _) => json!({"driver":"pgsql","url":url}),
                    (_, Some(url)) => json!({"driver":"mysql","url":url}),
                    _ => json!({"driver":"sqlite","database":root.join("tables.sqlite")}),
                };
                connection["prefix"] = format!("tables_{}_", std::process::id()).into();
                Ok(BTreeMap::from([
                    ("app".into(), json!({"env":"testing","locale":"en"})),
                    (
                        "database".into(),
                        json!({"default":"fixture","connections":{"fixture":connection}}),
                    ),
                ]))
            })
    })
    .unwrap();
    fs::File::create(app.root().join("tables.sqlite")).unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let expected = if std::env::var_os("TEST_POSTGRES_URL").is_some() {
        "pgsql"
    } else if std::env::var_os("TEST_MYSQL_URL").is_some() {
        "mysql"
    } else {
        "sqlite"
    };
    assert_eq!(db.get_driver_name(), expected);
    for remaining in (0..=4).rev() {
        let mut schema = db.get_schema_builder();
        for (index, table) in [
            (1, "jobs"),
            (2, "job_batches"),
            (2, "job_batch_jobs"),
            (3, "failed_jobs"),
            (4, "sessions"),
        ] {
            assert_eq!(
                schema.has_table(table).await.unwrap(),
                index <= remaining,
                "{table} {remaining}"
            );
        }
        if remaining > 0 {
            app.artisan(["migrate:rollback", "--step=1", "--force"])
                .await
                .assert_successful();
        }
    }
}

#[test]
fn artisan_generates_independent_queue_and_session_tables() {
    let root = Root::new();
    let bundled = Root::new();
    let migrations = root.0.join("database/migrations");
    let existing = bundled.0.join("database/migrations");
    fs::create_dir(&migrations).unwrap();
    let comments = migrations.join("mod.rs");
    fs::write(
        &comments,
        "// openrust::queue::tables!();\n// schema.create(\"sessions\", |_| {});\n",
    )
    .unwrap();
    fs::create_dir(&existing).unwrap();
    for file in [
        "0001_01_01_000000_create_users_table.rs",
        "0001_01_01_000002_create_jobs_table.rs",
    ] {
        fs::copy(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("database/migrations")
                .join(file),
            existing.join(file),
        )
        .unwrap();
    }
    for (command, alias, table) in [
        ("make:queue-table", "queue:table", "jobs"),
        (
            "make:queue-batches-table",
            "queue:batches-table",
            "job_batches",
        ),
        (
            "make:queue-failed-table",
            "queue:failed-table",
            "failed_jobs",
        ),
        ("make:session-table", "session:table", "sessions"),
    ] {
        for name in [command, alias] {
            let help = success(root.run("local", None, &[name, "--help"]));
            assert!(help.contains(table), "{name} {help}");
            assert!(!help.contains("not implemented yet"));
        }
        success(root.run("local", None, &[alias]));
        let path = fs::read_dir(&migrations)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| {
                p.to_string_lossy()
                    .ends_with(&format!("_create_{table}_table.rs"))
            })
            .unwrap();
        let generated = fs::read(&path).unwrap();
        let renamed = migrations.join(format!("custom_{table}.rs"));
        fs::rename(&path, &renamed).unwrap();
        for app in [&root, &bundled] {
            let duplicate = app.run("local", None, &[command]);
            assert_eq!(duplicate.status.code(), Some(1));
            assert!(String::from_utf8_lossy(&duplicate.stderr).contains(table));
        }
        fs::rename(renamed, &path).unwrap();
        assert_eq!(fs::read(path).unwrap(), generated);
    }
    assert_eq!(fs::read_dir(&existing).unwrap().count(), 2);
    fs::remove_file(comments).unwrap();
    assert_eq!(fs::read_dir(&migrations).unwrap().count(), 4);
    #[cfg(unix)]
    assert_generated_migration_compiles(&root.0);
    let members = Root::new();
    let directory = members.0.join("database/migrations");
    fs::create_dir(&directory).unwrap();
    fs::write(
        directory.join("custom.rs"),
        r#"fn up() { schema.create("job_batch_jobs", |_| {}); }"#,
    )
    .unwrap();
    let conflict = members.run("local", None, &["make:queue-batches-table"]);
    assert_eq!(conflict.status.code(), Some(1));
    assert_eq!(fs::read_dir(directory).unwrap().count(), 1);
}

#[test]
fn artisan_generates_cache_tables_and_rejects_duplicate_migrations() {
    let root = Root::new();
    for name in ["make:cache-table", "cache:table"] {
        let help = success(root.run("local", None, &[name, "--help"]));
        assert!(help.contains("Create a migration for the cache database table"));
        assert!(!help.contains("not implemented yet"));
    }

    let output = success(root.run("local", None, &["cache:table"]));
    assert!(output.contains("Migration created successfully."));
    assert!(output.contains("Rebuild the application to include the migration."));
    let directory = root.0.join("database/migrations");
    let files: Vec<_> = fs::read_dir(&directory)
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(files.len(), 1);
    let path = files[0].path();
    assert!(
        path.file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("_create_cache_table.rs")
    );
    let source = fs::read_to_string(&path).unwrap();
    assert_eq!(source.trim(), "openrust::cache::tables!();");

    #[cfg(unix)]
    assert_generated_migration_compiles(&root.0);
    let duplicate = root.run("local", None, &["make:cache-table"]);
    assert_eq!(duplicate.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&duplicate.stderr).contains("Migration already exists."));
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
    assert_eq!(fs::read_to_string(path).unwrap(), source);

    let bundled = Root::new();
    let directory = bundled.0.join("database/migrations");
    fs::create_dir(&directory).unwrap();
    let path = directory.join("0001_01_01_000001_create_cache_table.rs");
    fs::write(&path, "bundled migration").unwrap();
    let duplicate = bundled.run("local", None, &["cache:table"]);
    assert_eq!(duplicate.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&duplicate.stderr).contains("Migration already exists."));
    assert_eq!(fs::read_to_string(path).unwrap(), "bundled migration");
}

#[tokio::test]
async fn artisan_migrations_use_a_real_postgres_ledger() {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    };
    verify(Some(&url)).await;
}

#[tokio::test]
async fn postgres_artisan_creates_approved_database_and_restores_snapshot() {
    let Ok(url) = std::env::var("TEST_POSTGRES_CREATION_URL") else {
        return;
    };
    let (endpoint, target) = url.rsplit_once('/').expect("PostgreSQL fixture endpoint");
    let (database, options) = target
        .split_once('?')
        .expect("PostgreSQL fixture database and driver options");
    let root = Root::new();
    let maintenance = root.connection(Some(&format!("{endpoint}/postgres?{options}")));
    let exists = || async {
        maintenance
            .table("pg_catalog.pg_database")
            .r#where("datname", "=", database)
            .exists()
            .await
            .unwrap()
    };
    assert!(!exists().await);
    let run = |args: &[&str]| root.run("local", Some(&url), args);
    for args in [
        &["migrate", "--no-interaction"][..],
        &["migrate", "--force", "--database=pgsql::read"][..],
    ] {
        assert_eq!(run(args).status.code(), Some(1));
        assert!(!exists().await);
    }
    let output = success(run(&["migrate", "--force", "--no-interaction"]));
    assert!(output.contains("create_users_table DONE"));
    assert!(exists().await);
    let connection = root.connection(Some(&url));
    assert_application_migration_ledger(&connection).await;
    connection
        .unprepared(
            "create table snapshot_probe (id integer); insert into snapshot_probe values (1)",
        )
        .await
        .unwrap();

    success(run(&["schema:dump", "--database=pgsql"]));
    let snapshot = root.0.join("database/schema/pgsql-schema.sql");
    let sql = fs::read_to_string(snapshot).unwrap();
    assert!(sql.contains("CREATE TABLE public.snapshot_probe"));
    assert!(sql.contains("public.migrations"));
    success(run(&["db:wipe"]));
    let output = success(run(&["migrate"]));
    assert!(output.contains("Loading stored database schemas."));
    assert!(output.contains("Nothing to migrate."));
    assert_application_migration_ledger(&connection).await;
    assert_eq!(
        connection
            .table("snapshot_probe")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn postgres_fresh_preserves_extensions_and_rebuilds_the_application_schema() {
    let Ok(url) = std::env::var("TEST_POSTGRES_WIPE_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES_WIPE").is_none());
        return;
    };
    let root = Root::new();
    let run = |args: &[&str]| success(root.run("local", Some(&url), args));
    let db = root.connection(Some(&url));
    run(&["migrate"]);
    db.unprepared(
        "create schema outside_wipe;
         create table outside_wipe.keep (id integer);
         create table spatial_ref_sys (id serial);
         create table events (id integer) partition by range (id);
         create table events_2026 partition of events for values from (1) to (100);
         create view app_view as select id from users;
         create materialized view app_materialized as select id from app_view;
         create materialized view standalone_materialized as select 1 as id;
         create sequence app_sequence;
         create type app_state as enum ('open', 'closed');
         create domain app_domain as app_state;
         create function app_add(integer, integer) returns integer language sql immutable as 'select $1 + $2';
         create aggregate app_sum(integer) (sfunc = app_add, stype = integer, initcond = '0');",
    )
    .await
    .unwrap();

    for _ in 0..2 {
        run(&["migrate:fresh"]);
        assert!(db.get_schema_builder().has_table("users").await.unwrap());
        assert!(
            db.get_schema_builder()
                .has_table("migrations")
                .await
                .unwrap()
        );
        let survived = db
            .scalar(
                "select to_regclass('public.pg_buffercache') is not null
                and to_regtype('public.hstore') is not null
                and to_regclass('public.extension_wipe_probe') is not null
                and to_regclass('outside_wipe.keep') is not null
                and to_regclass('public.spatial_ref_sys') is not null
                and to_regclass('public.spatial_ref_sys_id_seq') is not null",
                &[],
            )
            .await
            .unwrap();
        assert_eq!(survived, true.into());
        let removed = db
            .scalar(
                "select to_regclass('public.events') is null
                and to_regclass('public.events_2026') is null
                and to_regclass('public.app_view') is null
                and to_regclass('public.app_materialized') is null
                and to_regclass('public.standalone_materialized') is null
                and to_regclass('public.app_sequence') is null
                and to_regtype('public.app_state') is null
                and to_regtype('public.app_domain') is null
                and to_regprocedure('public.app_add(integer,integer)') is null
                and to_regprocedure('public.app_sum(integer)') is null",
                &[],
            )
            .await
            .unwrap();
        assert_eq!(removed, true.into());
    }
}

async fn assert_schema_and_ledger_commit_together(url: Option<&str>, triggers: &[&str]) {
    let root = Root::new();
    let db = root.connection(url);
    let schema = || db.get_schema_builder();
    success(root.run("local", url, &["migrate:install"]));
    db.unprepared("create table migration_test_gate (marker integer)")
        .await
        .unwrap();
    for trigger in triggers {
        db.unprepared(trigger).await.unwrap();
    }
    let block = "insert into migration_test_gate values (1)";
    let allow = "delete from migration_test_gate";
    for (name, tables) in [
        (
            "0001_01_01_000001_create_cache_table",
            &["cache", "cache_locks"][..],
        ),
        (
            "0001_01_01_000000_create_users_table",
            &["users", "password_reset_tokens", "sessions"][..],
        ),
    ] {
        let path = format!("--path=database/migrations/{name}.rs");
        db.unprepared(block).await.unwrap();
        for command in ["migrate", "migrate:rollback"] {
            if command == "migrate:rollback" {
                db.unprepared(allow).await.unwrap();
                success(root.run("local", url, &["migrate", &path]));
                db.unprepared(block).await.unwrap();
            }
            let expected = command == "migrate:rollback";
            let failed = root.run("local", url, &[command, &path, "--force"]);
            assert!(!failed.status.success(), "{failed:?}");
            assert!(
                String::from_utf8_lossy(&failed.stderr).contains("database execute failed"),
                "{failed:?}"
            );
            for table in tables {
                assert_eq!(
                    schema().has_table(table).await.unwrap(),
                    expected,
                    "{table}"
                );
            }
            assert_eq!(
                db.table("migrations")
                    .r#where("migration", "=", name)
                    .exists()
                    .await
                    .unwrap(),
                expected
            );
        }
        db.unprepared(allow).await.unwrap();
        success(root.run("local", url, &["migrate:rollback", &path, "--force"]));
        for table in tables {
            assert!(!schema().has_table(table).await.unwrap(), "{table}");
        }
    }
}

#[tokio::test]
async fn sqlite_migration_and_ledger_commit_together() {
    assert_schema_and_ledger_commit_together(
        None,
        &[
            "create trigger reject_migration_insert before insert on migrations \
             when exists (select 1 from migration_test_gate) begin select raise(abort, 'reject ledger mutation'); end;",
            "create trigger reject_migration_delete before delete on migrations \
             when exists (select 1 from migration_test_gate) begin select raise(abort, 'reject ledger mutation'); end;",
        ],
    ).await;
}

#[tokio::test]
async fn postgres_migration_and_ledger_commit_together() {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        assert!(std::env::var_os("REQUIRE_POSTGRES").is_none());
        return;
    };
    assert_schema_and_ledger_commit_together(
        Some(&url),
        &[
            "create function reject_migration_change() returns trigger language plpgsql as \
             $$begin if exists (select 1 from migration_test_gate) then raise exception 'reject ledger mutation'; \
             end if; if tg_op = 'DELETE' then return old; end if; return new; end;$$;",
            "create trigger reject_migration before insert or delete on migrations \
             for each row execute procedure reject_migration_change();",
        ],
    )
    .await;
}

// 直接编译实际生成物，避免旧方法名与旧字符串断言互相掩盖。
#[cfg(unix)]
fn assert_generated_migration_compiles(root: &std::path::Path) {
    let executable = std::env::current_exe().unwrap();
    let dependencies = executable.parent().unwrap();
    // Cargo 分包产物布局中，每个编译单元有独立 out。按本测试实际链接的
    // 指纹选中框架，避免多个 feature 同时存在时误取另一份最新构建。
    let mut paths = vec![dependencies.to_owned()];
    let framework_dir = if dependencies.ends_with("out") {
        let unit = dependencies.parent().unwrap();
        let build = unit.parent().unwrap().parent().unwrap();
        let metadata: serde_json::Value = serde_json::from_slice(
            &fs::read(unit.join("fingerprint/test-integration-test-migrations.json")).unwrap(),
        )
        .unwrap();
        let hash = metadata["deps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|dep| dep[1] == "openrust")
            .unwrap()[3]
            .as_u64()
            .unwrap();
        let fingerprint = format!("{:016x}", hash.swap_bytes());
        let mut selected = None;
        for package in fs::read_dir(build).unwrap().map(Result::unwrap) {
            if !package.path().is_dir() {
                continue;
            }
            for artifact in fs::read_dir(package.path()).unwrap().map(Result::unwrap) {
                let output = artifact.path().join("out");
                if !output.is_dir() {
                    continue;
                }
                if package.file_name() == "openrust-framework"
                    && fs::read_to_string(artifact.path().join("fingerprint/lib-openrust"))
                        .is_ok_and(|s| s.trim() == fingerprint)
                {
                    selected = Some(output.clone());
                }
                paths.push(output);
            }
        }
        selected.expect("当前迁移测试链接的框架产物")
    } else {
        dependencies.to_owned()
    };
    let framework = fs::read_dir(framework_dir)
        .unwrap()
        .map(Result::unwrap)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("libopenrust-")
                && path
                    .extension()
                    .is_some_and(|extension| extension == "rlib")
        })
        .max_by_key(|path| path.metadata().unwrap().modified().unwrap())
        .expect("framework rlib produced by Cargo");
    let arguments = root.join("dependencies.args");
    fs::write(
        &arguments,
        paths
            .iter()
            .map(|dir| format!("-Ldependency={}\n", dir.display()))
            .collect::<String>(),
    )
    .unwrap();
    let source = root.join("declarations.rs");
    let output = root.join("compiled");
    fs::create_dir(root.join("empty")).unwrap();
    fs::write(
        &source,
        concat!(
            "openrust::database::migrations!(pub fn entries = \"database/migrations\");\n",
            "openrust::database::migrations!(pub fn empty = \"empty\");\n",
        ),
    )
    .unwrap();
    fs::create_dir_all(&output).unwrap();
    let result = Command::new("rustc")
        .env("CARGO_MANIFEST_DIR", root)
        .args([
            "--edition=2024",
            "--crate-type=lib",
            "--crate-name=generated_migration",
            "--emit=metadata",
            "-Dnon_snake_case",
            "-Dnon_camel_case_types",
            "-Dnon_upper_case_globals",
        ])
        .arg(&source)
        .arg("--out-dir")
        .arg(&output)
        .arg(format!("@{}", arguments.display()))
        .arg("--extern")
        .arg(format!("openrust={}", framework.display()))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[cfg(unix)]
#[test]
fn artisan_generated_update_and_empty_migrations_compile() {
    let root = Root::new();
    for name in ["AddStatusToAccountsTable", "ReconcileAccounts"] {
        success(root.run("local", None, &["make:migration", name]));
    }
    success(root.run("local", None, &["make:notifications-table"]));
    let stubs = root.0.join("stubs");
    fs::create_dir_all(&stubs).unwrap();
    fs::write(
        stubs.join("migration.create.rs.stub"),
        concat!(
            "use openrust::database::{DatabaseResult, migrations::MigrationContext};\n",
            "pub async fn migrate({{connection}}: &mut MigrationContext) -> DatabaseResult<()> {\n",
            "    {{up}}\n",
            "}\n",
            "{{rollback}}\n",
            "{{registration}}\n",
        ),
    )
    .unwrap();
    success(root.run(
        "local",
        None,
        &["make:migration", "create_legacy_accounts_table"],
    ));
    assert_generated_migration_compiles(&root.0);
}
