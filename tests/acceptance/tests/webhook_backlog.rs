//! 正式应用的只读积压预演。每次预演前后都逐表比对独立数据库。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/docker_service.rs"]
pub mod service;
use acceptance::{Scratch, run};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
struct Fixture {
    root: Scratch,
    db: db::Database,
    binary: PathBuf,
    now: i64,
    receive: bool,
}
fn digest(value: &str) -> String {
    hex::encode(Sha256::digest(value))
}
impl Fixture {
    fn command(&self, args: &[&str], named: bool, offline: bool, ok: bool) -> String {
        let mut cmd = Command::new(&self.binary);
        for (key, _) in std::env::vars_os() {
            if [
                "APP_",
                "DB_",
                "CACHE_",
                "QUEUE_",
                "LOG_",
                "NEW_RELIC_",
                "OTEL_",
            ]
            .iter()
            .any(|prefix| key.to_string_lossy().starts_with(prefix))
            {
                cmd.env_remove(key);
            }
        }
        self.db.configure(&mut cmd);
        cmd.current_dir(self.root.path())
            .env("APP_BASE_PATH", self.root.path())
            .envs([
                ("APP_ENV", "production"),
                ("APP_LOCALE", "en"),
                ("APP_FALLBACK_LOCALE", "en"),
                ("CACHE_STORE", "array"),
                ("LOG_CHANNEL", "stderr"),
                ("QUEUE_CONNECTION", "database"),
                (
                    "APP_KEY",
                    "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
                ),
            ]);
        if named {
            cmd.env("DB_CONNECTION", "missing-default-fixture");
        }
        if offline {
            cmd.env("DB_QUEUE_TABLE", "unavailable_fixture_jobs");
        }
        let out = self.root.path().join("stdout");
        let err = self.root.path().join("stderr");
        let status = run(
            cmd.args(["artisan", "--no-ansi"])
                .args(args)
                .stdout(fs::File::create(&out).unwrap())
                .stderr(fs::File::create(&err).unwrap()),
            60,
        );
        let stderr = fs::read_to_string(err).unwrap();
        assert_eq!(status.success(), ok, "{args:?} {stderr}");
        if ok {
            fs::read_to_string(out).unwrap()
        } else {
            stderr
        }
    }
    fn snapshot(&self) -> Vec<Vec<String>> {
        if self.db.driver == "sqlite" {
            let conn = rusqlite::Connection::open_with_flags(
                self.root.path().join("db.sqlite"),
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .unwrap();
            let tables = self
                .db
                .column("SELECT name FROM sqlite_schema WHERE type='table' ORDER BY name");
            let mut snapshot = vec![
                self.db
                    .column("SELECT coalesce(sql,'') FROM sqlite_schema ORDER BY type,name"),
            ];
            for table in tables {
                let mut st = conn
                    .prepare(&format!("SELECT * FROM \"{}\"", table.replace('"', "\"\"")))
                    .unwrap();
                let n = st.column_count();
                let mut cursor = st.query([]).unwrap();
                let mut rows = vec![];
                while let Some(row) = cursor.next().unwrap() {
                    let values = (0..n).map(|i| row.get_ref(i).unwrap()).collect::<Vec<_>>();
                    rows.push(format!("{values:?}"));
                }
                snapshot.push(rows);
            }
            return snapshot;
        }
        let mut tables = vec![
            "webhook_deliveries",
            "webhook_delivery_attempts",
            "jobs",
            "failed_jobs",
        ];
        if self.receive {
            tables.extend([
                "webhook_calls",
                "webhook_dispatch_intents",
                "webhook_processing_attempts",
            ]);
        }
        tables
            .into_iter()
            .map(|table| {
                let key = if table == "webhook_dispatch_intents" {
                    "call_id"
                } else {
                    "id"
                };
                self.db
                    .column(&format!("SELECT * FROM {table} ORDER BY {key}"))
            })
            .collect()
    }
    fn readonly(
        &self,
        args: &[&str],
        named: bool,
        offline: bool,
        ok: bool,
        before: &[Vec<String>],
    ) -> String {
        let out = self.command(args, named, offline, ok);
        assert_eq!(self.snapshot(), before, "{args:?}");
        out
    }
    fn preview(&self, receive: bool, named: bool) {
        let before = self.snapshot();
        let command = if receive {
            "webhook-client:recover"
        } else {
            "webhook-server:recover"
        };
        let db = format!("--database={}", self.db.driver);
        for (scope, limit, n, oldest, more) in [
            ("acceptance", 2, 2, Some(self.now - 60), true),
            ("acceptance", 3, 3, Some(self.now - 60), false),
            ("empty", 3, 0, None, false),
        ] {
            let scope = format!("--scope={scope}");
            let limit = format!("--limit={limit}");
            let mut args = vec![command, &scope, &limit, "--pretend"];
            if named {
                args.insert(1, &db);
            }
            args.push("--backlog");
            let report = self.readonly(&args, named, true, true, &before);
            let expected = if receive {
                json!({"ready":n,"oldest_ready_at":oldest,"has_more":more})
            } else {
                json!({"candidates":n,"oldest_available_at":oldest,"has_more":more})
            };
            assert_eq!(parse(&report), expected);
            args.pop();
            let text = self.readonly(&args, named, true, true, &before);
            if receive {
                assert!(text.contains(&format!("可派发 {n} 条 Webhook 接收记录")));
            } else {
                let [raw]: [&str; 1] = text
                    .lines()
                    .filter_map(|l| l.find('{').map(|i| &l[i..]))
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap();
                assert_eq!(
                    parse(raw),
                    json!({"candidates":n,"queued":0,"retired":0,"skipped":0,"failed":0})
                );
            }
            if named {
                return;
            }
        }
        assert!(
            self.readonly(
                &[command, "--scope=acceptance", "--backlog"],
                false,
                true,
                false,
                &before
            )
            .contains("--pretend")
        );
    }
    fn seed(&self) {
        let (now, scope, other) = (self.now, digest("acceptance"), digest("other"));
        let rows = [
            ("ready", &scope, "pending", -60, 3600, None, None),
            ("expired", &scope, "pending", -30, -1, None, Some(3600)),
            (
                "running-expired",
                &scope,
                "running",
                -45,
                3600,
                Some(-1),
                None,
            ),
            (
                "running-active",
                &scope,
                "running",
                -120,
                3600,
                Some(3600),
                None,
            ),
            (
                "wake-reserved",
                &scope,
                "pending",
                -150,
                3600,
                None,
                Some(3600),
            ),
            ("other", &other, "pending", -180, 3600, None, None),
        ];
        for (key, scope, state, due, end, lease, wake) in rows {
            self.db.fixture_write(&format!("INSERT INTO webhook_deliveries (id,scope_key,snapshot,digest,state,maximum_tries,timeout_seconds,available_at,deadline,lease_until,next_wake_at) VALUES ('{key}','{scope}','private-snapshot','digest','{state}',3,10,{},{},{},{})",now+due,now+end,time(now,lease),time(now,wake)));
        }
    }
    fn inbound(&self) {
        let now = self.now;
        let rows = [
            ("ready", "acceptance", -60, None, None, None, 0),
            ("retry", "acceptance", -45, Some(-1), None, None, 1),
            ("next", "acceptance", -30, None, None, None, 0),
            ("leased", "acceptance", -120, None, Some(3600), None, 0),
            ("completed", "acceptance", -150, None, None, Some(-1), 0),
            ("exhausted", "acceptance", -180, Some(-1), None, None, 0),
            ("other", "other", -210, None, None, None, 0),
        ];
        for (id, scope, due, enqueued, lease, completed, budget) in rows {
            let key = digest(scope);
            self.db.fixture_write(&format!("INSERT INTO webhook_calls (id,scope,scope_key,name,revision,url,method,headers,raw_body,created_at,updated_at,processing_until,processed_at) VALUES ('{id}','{scope}','{key}','fixture','v1','http://localhost/','POST','{{}}','',{now},{now},{},{})",time(now,lease),time(now,completed)));
            self.db.fixture_write(&format!("INSERT INTO webhook_dispatch_intents (call_id,scope_key,route,available_at,enqueued_at,processing_requeues_left) VALUES ('{id}','{key}','{{}}',{},{},{budget})",now+due,time(now,enqueued)));
        }
        self.preview(true, false);
        let receipt = "00000000-0000-0000-0000-000000000001";
        let secret = "fixture-private-exception";
        self.db.fixture_write(&format!("INSERT INTO webhook_calls (id,scope,scope_key,name,revision,url,method,headers,raw_body,created_at,updated_at,exception) VALUES ('{receipt}','acceptance','{}','fixture','v1','http://localhost/','POST','{{}}','',{now},{now},'{secret}')",digest("acceptance")));
        for (id, n, start, end, outcome) in [
            ("inspect-first", 1, now - 30, now - 20, "expired"),
            ("inspect-second", 2, now - 10, now - 1, "failed"),
        ] {
            self.db.fixture_write(&format!("INSERT INTO webhook_processing_attempts (id,call_id,generation,started_at,finished_at,outcome) VALUES ('{id}','{receipt}',{n},{start},{end},'{outcome}')"));
        }
        let before = self.snapshot();
        let inspect = |opts: &[&str]| {
            let mut args = vec!["webhook-client:inspect", receipt];
            args.extend(opts);
            self.readonly(&args, false, true, true, &before)
        };
        let scope = "--scope=acceptance";
        let raw = inspect(&[scope]);
        assert!(!raw.contains(secret));
        let summary = parse(&raw);
        assert_eq!(summary["state"], "failed");
        assert_eq!(summary["id"], receipt);
        assert_eq!(summary["has_exception"], true);
        for (options, expected) in [
            (
                vec![scope, "--limit=1"],
                json!({"data":[{"generation":1,"started_at":now-30,"finished_at":now-20,"outcome":"expired"}],"next_after":1}),
            ),
            (
                vec![scope, "--after=1", "--limit=1"],
                json!({"data":[{"generation":2,"started_at":now-10,"finished_at":now-1,"outcome":"failed"}],"next_after":null}),
            ),
            (vec!["--scope=other"], json!({"data":[],"next_after":null})),
        ] {
            let mut args = vec!["--attempts"];
            args.extend(options);
            assert_eq!(parse(&inspect(&args)), expected);
        }
        assert_eq!(parse(&inspect(&["--scope=other"])), Value::Null);
    }
    fn transport(&self) {
        let before = self.snapshot();
        assert!(
            self.readonly(
                &["webhook-server:recover", "--scope=acceptance"],
                false,
                false,
                false,
                &before
            )
            .contains("delivery.policy")
        );
        let id = digest("transport-diagnostic-fixture");
        let now = self.now;
        self.db.fixture_write(&format!("INSERT INTO webhook_deliveries (id,scope_key,snapshot,digest,state,maximum_tries,timeout_seconds,available_at,deadline) VALUES ('{id}','{}','private-snapshot','digest','pending',3,10,{now},{})",digest("acceptance"),now+3600));
        for (key, n, t) in [
            ("diagnostic-measured", 1, "1234"),
            ("diagnostic-legacy", 2, "NULL"),
        ] {
            self.db.fixture_write(&format!("INSERT INTO webhook_delivery_attempts (id,delivery_id,number,outcome,started_at,finished_at,transfer_time_micros) VALUES ('{key}','{id}',{n},'unknown',{now},{now},{t})"));
        }
        let before = self.snapshot();
        for (scope, n, expected) in [
            (
                "acceptance",
                1,
                json!({"transfer_time_micros":1234,"transport_failure":null}),
            ),
            (
                "acceptance",
                2,
                json!({"transfer_time_micros":null,"transport_failure":null}),
            ),
            ("acceptance", 3, Value::Null),
            ("other", 1, Value::Null),
        ] {
            let raw = self.readonly(
                &[
                    "webhook-server:inspect",
                    &id,
                    &format!("--scope={scope}"),
                    &format!("--transport={n}"),
                ],
                false,
                false,
                true,
                &before,
            );
            assert_eq!(parse(&raw), expected);
        }
    }
}
fn parse(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}
fn time(now: i64, offset: Option<i64>) -> String {
    offset.map_or_else(|| "NULL".into(), |v| (now + v).to_string())
}
// 两种功能组合共用 target/debug/main，同一时刻只允许一种组合写入并运行。
static ENTRY: Mutex<()> = Mutex::new(());
fn check(driver: &'static str, receive: bool) {
    let features = if receive {
        &["webhook-client", "webhook-server"][..]
    } else {
        &["webhook-server"][..]
    };
    let binary = acceptance::build(&acceptance::source(), features);
    let root = Scratch::new("webhook-backlog");
    let db = db::Database::new(driver, root.path());
    let mut f = Fixture {
        root,
        db,
        binary,
        now: 0,
        receive,
    };
    f.command(&["migrate", "--force"], false, true, true);
    f.now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    f.seed();
    f.preview(false, false);
    if receive {
        f.inbound();
    }
    f.preview(false, true);
    if receive {
        f.preview(true, true);
    }
    f.transport();
}

macro_rules! matrix {
    ($module:ident,$receive:expr) => {
        mod $module {
            use super::*;
            #[test]
            fn sqlite() {
                let _guard = ENTRY.lock().unwrap_or_else(|e| e.into_inner());
                check("sqlite", $receive);
            }
            #[test]
            fn mysql() {
                let _guard = ENTRY.lock().unwrap_or_else(|e| e.into_inner());
                db::isolated(concat!(stringify!($module), "::mysql"), "mysql", || {
                    check("mysql", $receive)
                });
            }
            #[test]
            fn postgres() {
                let _guard = ENTRY.lock().unwrap_or_else(|e| e.into_inner());
                db::isolated(
                    concat!(stringify!($module), "::postgres"),
                    "postgres",
                    || check("pgsql", $receive),
                );
            }
        }
    };
}
matrix!(both, true);
matrix!(server, false);
