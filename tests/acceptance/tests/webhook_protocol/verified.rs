//! 相同范围、不同配置修订的两个进程共享配额，另两个进程验证隔离和缓存故障。
use super::*;
use std::{
    collections::BTreeMap,
    process::Child,
    thread,
    time::{Instant, SystemTime},
};
const SECRET: &str = "route-private-key";
const WORKER: &[&str] = &[
    "queue:work",
    "database",
    "--queue=webhook-receipts",
    "--once",
];
fn submit(app: &App, route: &str, profile: &str, body: &str, valid: bool) -> (u16, Option<u32>) {
    let sig = if valid {
        signature(SECRET, body.as_bytes())
    } else {
        "0".repeat(64)
    };
    let res = http::request(
        app.addr,
        "POST",
        &format!("/api/{route}/{profile}"),
        "application/json",
        [
            ("Content-Type", "application/octet-stream"),
            ("Signature", &sig),
        ],
        body,
        Duration::from_secs(15),
    )
    .unwrap();
    assert!(!res.body.contains(SECRET));
    (
        res.status(),
        res.header("Retry-After").map(|s| s.parse().unwrap()),
    )
}
fn signed(app: &App, body: &str) -> (u16, Option<u32>) {
    submit(app, "package", "verified-quota", body, true)
}
fn scalar(db: &db::Database, sql: &str) -> String {
    let [value] = db.column(sql).try_into().expect("应返回单行");
    value
}
struct Worker(Child);
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn worker_controls(first: &App, second: &App) {
    let db = first.db();
    let dispatch = |app: &App, profile: &str, body: &str| {
        assert_eq!(submit(app, "package", profile, body, true), (200, None));
        scalar(
            db,
            &format!(
                "SELECT id FROM webhook_calls WHERE name='{profile}' AND raw_body='{}'",
                B64.encode(body)
            ),
        )
    };
    let inspect =
        |id: &str| second.json(&["webhook-client:inspect", id, "--scope=webhook-acceptance"]);
    let released = |id: &str| {
        let diag = inspect(id);
        assert_eq!(diag["generation"], 0);
        assert_eq!(diag["state"], "received");
        let job = |field: &str| {
            scalar(
                db,
                &format!("SELECT {field} FROM jobs WHERE payload LIKE '%{id}%'"),
            )
        };
        assert_eq!(job("attempts"), "1");
        assert!(
            job("available_at").parse::<u64>().unwrap()
                > SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap()
                    .as_secs()
        );
    };
    let wake = || db.fixture_write("UPDATE jobs SET available_at=0");
    let rated = dispatch(first, "worker-rate", "first-rate-slot");
    let delayed = dispatch(second, "worker-rate", "blocked-while-rate-limited");
    first.cli(WORKER);
    second.cli(WORKER);
    assert_eq!(inspect(&rated)["state"], "completed");
    released(&delayed);
    first.cli(&["cache:clear"]);
    wake();
    second.cli(WORKER);
    assert_eq!(inspect(&delayed)["state"], "completed");

    let held = dispatch(first, "worker-lock", "hold-worker-lock");
    let blocked = dispatch(second, "worker-lock", "wait-for-shared-worker-lock");
    let gate = first.root.path().join("worker-lock");
    fs::create_dir(&gate).unwrap();
    let mut child = Worker(
        first
            .cmd()
            .arg("artisan")
            .args(WORKER)
            .env("FIXTURE_QUEUE_LOCK_BARRIER", &gate)
            .spawn()
            .unwrap(),
    );
    let until = Instant::now() + Duration::from_secs(7);
    while !gate.join("entered").exists() {
        assert!(
            child.0.try_wait().unwrap().is_none() && Instant::now() < until,
            "首个 Worker 没有持锁"
        );
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(inspect(&held)["state"], "processing");
    second.cli(WORKER);
    assert!(child.0.try_wait().unwrap().is_none());
    released(&blocked);
    fs::write(gate.join("release"), []).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(Instant::now() < deadline, "持锁 Worker 未正常结束");
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(inspect(&held)["state"], "completed");
    wake();
    second.cli(WORKER);
    assert_eq!(inspect(&blocked)["state"], "completed");
    assert_empty(db);
}
fn assert_empty(db: &db::Database) {
    for table in ["jobs", "failed_jobs"] {
        assert_eq!(scalar(db, &format!("SELECT COUNT(*) FROM {table}")), "0");
    }
}
fn run_quota(driver: &'static str, redis: bool) {
    let root = Scratch::new("webhook-shared");
    let db = std::sync::Arc::new(db::Database::new(driver, root.path()));
    let cache = redis.then(|| redis_service::redis8(15));
    let observe = |app: &App| app.root.path().join("receipts.jsonl");
    let node = |name: &str, revision: &str, scope: &str, broken: bool| {
        let mut app = App::new(name, None);
        app.database = Some(db.clone());
        app.vars.extend([
            ("APP_URL", format!("http://{}", app.addr)),
            (
                "APP_ROUTES_CACHE",
                app.root.path().join("routes.json").to_str().unwrap().into(),
            ),
            (
                "FIXTURE_RECEIPT_OBSERVATION",
                observe(&app).to_str().unwrap().into(),
            ),
            ("CACHE_STORE", "database".into()),
            ("QUEUE_CONNECTION", "database".into()),
            ("CACHE_PREFIX", "isolated-webhook-verified-rate".into()),
            ("FIXTURE_SPATIE_SECRET", SECRET.into()),
            ("FIXTURE_VERIFIED_RATE_SCOPE", scope.into()),
            ("FIXTURE_VERIFIED_RATE_REVISION", revision.into()),
        ]);
        if broken {
            app.vars
                .push(("DB_CACHE_TABLE", "missing_webhook_quota_cache".into()));
        } else if let Some(cache) = &cache {
            app.vars.extend([
                ("CACHE_STORE", "redis".into()),
                ("REDIS_URL", format!("redis://{}", cache.address(6379))),
            ]);
        }
        app
    };
    let first = node("first", "one", "webhook-acceptance", false);
    let second = node("second", "two", "webhook-acceptance", false);
    let other = node("other", "one", "webhook-custom", false);
    let broken = node("broken", "one", "webhook-acceptance", true);
    first.cli(&["migrate", "--force"]);
    for app in [&second, &other, &broken] {
        app.cli(&["config:cache"]);
        app.cli(&["route:cache"]);
    }
    let display = second.cli(&["config:show", "webhook-client"]);
    assert!(display.contains("verified_requests_per_minute") && !display.contains(SECRET));
    let apps = [&first, &second, &other, &broken];
    let _servers = apps.map(App::server);
    for _ in 0..4 {
        assert_eq!(
            submit(&first, "package", "verified-quota", "signed", false),
            (500, None)
        );
        assert_eq!(signed(&second, "ignore-for-quota"), (200, None));
    }
    let count = |table: &str| scalar(&db, &format!("SELECT COUNT(*) FROM {table}"));
    assert_eq!(count("webhook_calls"), "0");
    assert_eq!(signed(&broken, "signed"), (500, None));
    assert_eq!(
        submit(&first, "received", "verified-quota", "signed", true),
        (500, None)
    );
    assert_eq!(count("jobs"), "0");
    assert_eq!(signed(&first, "initial"), (200, None));
    let results = thread::scope(|scope| {
        let tasks: Vec<_> = (0..9)
            .map(|i| {
                let app = apps[i % 2];
                scope.spawn(move || signed(app, &format!("valid-{i}")))
            })
            .collect();
        tasks
            .into_iter()
            .map(|task| task.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(
        results.iter().filter(|r| r.0 == 200).count(),
        2,
        "{results:?}"
    );
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, (429, Some(1..=60))))
            .count(),
        7,
        "{results:?}"
    );
    assert_eq!(count("webhook_calls WHERE name='verified-quota'"), "3");
    assert_eq!(
        submit(&first, "received", "verified-other", "signed", true),
        (200, None)
    );
    assert_eq!(
        submit(&second, "package", "verified-other", "signed", true).0,
        429
    );
    assert_eq!(signed(&other, "signed"), (200, None));
    assert_eq!(count("webhook_calls"), "5");
    assert_eq!(count("jobs"), "5");
    let mut outcomes = BTreeMap::new();
    for app in apps {
        for line in fs::read_to_string(observe(app)).unwrap().lines() {
            let v: Value = serde_json::from_str(line).unwrap();
            *outcomes
                .entry(v["outcome"].as_str().unwrap().to_owned())
                .or_insert(0) += 1;
        }
    }
    assert_eq!(
        outcomes,
        BTreeMap::from([
            ("accepted".into(), 5),
            ("invalid_signature".into(), 4),
            ("ignored".into(), 4),
            ("failed".into(), 2),
            ("rate_limited".into(), 8)
        ])
    );
    for id in db.column("SELECT id FROM webhook_calls ORDER BY id") {
        let scope = scalar(
            &db,
            &format!("SELECT scope FROM webhook_calls WHERE id='{id}'"),
        );
        let result = second.json(&["webhook-client:inspect", &id, "--scope", &scope]);
        assert_eq!(result["id"], id);
        assert_eq!(result["state"], "received");
    }
    for _ in 0..5 {
        second.cli(WORKER);
    }
    assert_empty(&db);
    worker_controls(&first, &second);
}
macro_rules! cases {
    ($backend:ident,$redis:expr) => {
        mod $backend {
            use super::*;
            #[test]
            fn sqlite() {
                run_quota("sqlite", $redis)
            }
            #[test]
            fn mysql() {
                db::isolated(
                    concat!("verified::", stringify!($backend), "::mysql"),
                    "mysql",
                    || run_quota("mysql", $redis),
                )
            }
            #[test]
            fn postgres() {
                db::isolated(
                    concat!("verified::", stringify!($backend), "::postgres"),
                    "postgres",
                    || run_quota("pgsql", $redis),
                )
            }
        }
    };
}
cases!(database, false);
cases!(redis, true);
