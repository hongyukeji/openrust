//! 管理后台通过原有队列接口使用独立 ElasticMQ。本测试只访问回环服务。
#[path = "../../support/redis_service.rs"]
pub mod cache;
#[path = "../../support/child.rs"]
mod child;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;

use acceptance::{HostFile, Scratch, build, run, source};
use serde_json::{Value, Value::Null, json};
use session::Session;
use std::{
    process::Command,
    time::{Duration, Instant},
};

static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn sqs_retry_and_worker() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let src = source();
    let bin = build(&src, &["admin-api"]);
    let scratch = Scratch::new("admin-sqs");
    let root = scratch.path();
    let config = root.join("elasticmq.conf");
    std::fs::write(
        &config,
        "include classpath(\"application.conf\")\nqueues.reports {}\n",
    )
    .unwrap();
    let mq = service::Service::elasticmq(&config);
    let addr = format!("http://{}", mq.address(9324));
    let deadline = Instant::now() + Duration::from_secs(30);
    let listing = format!("{addr}/?Action=ListQueues");
    let prefix = loop {
        let out = Command::new("curl")
            .args([
                "--noproxy",
                "*",
                "--max-time",
                "3",
                "--fail",
                "--silent",
                &listing,
            ])
            .output()
            .unwrap();
        if out.status.success() {
            let xml = String::from_utf8(out.stdout).unwrap();
            if let Some((_, url)) = xml.split_once("<QueueUrl>")
                && let Some((url, _)) = url.split_once("</QueueUrl>")
                && let Some((_, path)) = url
                    .split_once("://")
                    .and_then(|(_, rest)| rest.split_once('/'))
                && let Some((prefix, "reports")) = path.rsplit_once('/')
            {
                break format!("{addr}/{prefix}");
            }
        }
        assert!(Instant::now() < deadline, "ElasticMQ 未创建 reports 队列");
        std::thread::sleep(Duration::from_millis(100));
    };
    let driver = match (
        std::env::var_os("REQUIRE_POSTGRES"),
        std::env::var_os("REQUIRE_MYSQL"),
    ) {
        (Some(_), None) => "pgsql",
        (None, Some(_)) => "mysql",
        (None, None) => "sqlite",
        _ => panic!("一次只使用一个隔离数据库"),
    };
    let fixture = db::Database::new(driver, root);
    let app = || {
        let mut cmd = site::command(&bin, root);
        fixture.configure(&mut cmd);
        cmd.envs([
            ("QUEUE_CONNECTION", "sqs"),
            ("SQS_QUEUE", "reports"),
            ("SQS_PREFIX", prefix.as_str()),
            ("AWS_ENDPOINT_URL_SQS", addr.as_str()),
            ("AWS_ACCESS_KEY_ID", "fixture-only"),
            ("AWS_SECRET_ACCESS_KEY", "fixture-only"),
            ("APP_DISABLED_RUNNERS", "queue,schedule"),
            ("AWS_EC2_METADATA_DISABLED", "true"),
        ]);
        for key in [
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "http_proxy",
            "https_proxy",
            "all_proxy",
        ] {
            cmd.env_remove(key);
        }
        cmd
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    fixture.fixture_write(site::ACCOUNT);
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    let a = http::Server::launch(&mut app());
    let b = http::Server::launch(&mut app());
    let mut admin = Session::login(&a, "admin");
    let mut peer = Session::login(&b, "admin");
    let queue = "dashboard/queue";
    let pending = |client: &mut Session<'_>, count| {
        let view = client.call("GET", queue, Null, 200);
        assert_eq!(view["connection"], "sqs");
        assert_eq!(view["queue"], "reports");
        assert_eq!(view["sizes"]["pending"], count);
        assert_eq!(view["controllable"], true);
    };
    pending(&mut admin, json!(0));
    let id = "22222222-2222-4222-9222-000000000301";
    let payload = json!({"version":1,"uuid":id,"name":"fixture.missing","data":{"private":"fixture-token"},"options":{"backoff":[],"max_tries":1}});
    fixture.fixture_write(&format!("INSERT INTO failed_jobs(uuid,connection,queue,payload,exception,failed_at) VALUES('{id}','sqs','reports','{payload}','fixture failure',CURRENT_TIMESTAMP)"));
    let path = "dashboard/failures/retry";
    let retry = json!({"ids":[id]});
    let [role]: [String; 1] = fixture
        .column("SELECT id FROM admin_roles WHERE name='administrator'")
        .try_into()
        .unwrap();
    let ability = "admin.failures.retry";
    fixture.fixture_write(&format!(
        "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{ability}'"
    ));
    admin.call("POST", path, retry.clone(), 403);
    pending(&mut peer, json!(0));
    fixture.fixture_write(&format!(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{ability}')"
    ));
    let result = admin.call("POST", path, retry.clone(), 200);
    assert_eq!(result["items"][0]["status"], "queued");
    let repeated = peer.call("POST", path, retry, 200);
    assert_eq!(repeated["items"][0]["status"], "missing");
    pending(&mut peer, json!(1));
    admin.call("POST", "dashboard/queue/pause", json!({}), 204);
    let paused = peer.call("GET", queue, Null, 200);
    assert_eq!(paused["paused"], true);
    let work = |opts| {
        assert!(
            run(
                app().args([
                    "artisan",
                    "queue:work",
                    "sqs",
                    "--force",
                    "--memory=256",
                    opts
                ]),
                60
            )
            .success()
        );
    };
    work("--stop-when-empty");
    pending(&mut peer, json!(1));
    admin.call("POST", "dashboard/queue/resume", json!({}), 204);
    work("--once");
    pending(&mut peer, json!(0));
    assert_eq!(fixture.column("SELECT uuid FROM failed_jobs"), vec![id]);
    let failure = peer.call("GET", "dashboard/failures", Null, 200);
    assert!(!failure.to_string().contains("fixture-token"));
}

struct HorizonProcess(std::process::Child);

impl Drop for HorizonProcess {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[test]
fn redis_scopes_and_horizon() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let src = source();
    let _provider = HostFile::edit(
        src.join("app/providers/app_service_provider.rs"),
        &[(
            "fn boot(&mut self, _app: &Application) -> HttpFuture<'_, ProviderResult> {\n        Box::pin(async {",
            r#"fn boot(&mut self, _app: &Application) -> HttpFuture<'_, ProviderResult> {
            Box::pin(async {
                use openrust::support::facades::{Config, Gate};
                use openrust::http::{HttpError, Request};
                fn authorized(request: &mut Request) -> HttpFuture<'_, Result<bool, HttpError>> {
                    Box::pin(async move { Ok(Gate::allows(request, "admin.system.view", &[]).await?) })
                }
                openrust_horizon::Horizon::auth(authorized)?;
                Config::set("horizon.memory_limit", serde_json::json!(512))?;
                Config::set("horizon.defaults.supervisor-1.memory", serde_json::json!(512))?;
                Config::set("admin.cache_scopes", serde_json::json!({"front-page":"front"}))?;
                Config::set("admin.cache_locks", serde_json::json!({"refresh":"refresh"}))?;
            "#,
        )],
    );
    let bin = build(&src, &["admin-api"]);
    let scratch = Scratch::new("admin-horizon");
    let root = scratch.path();
    let redis = cache::redis8(30);
    let url = format!("redis://{}/0", redis.address(6379));
    let driver = match (
        std::env::var_os("REQUIRE_POSTGRES"),
        std::env::var_os("REQUIRE_MYSQL"),
    ) {
        (Some(_), None) => "pgsql",
        (None, Some(_)) => "mysql",
        (None, None) => "sqlite",
        _ => panic!("一次只使用一个隔离数据库"),
    };
    let db = db::Database::new(driver, root);
    let app = || {
        let mut cmd = site::command(&bin, root);
        db.configure(&mut cmd);
        cmd.envs([
            ("APP_DISABLED_RUNNERS", "queue,schedule"),
            ("REDIS_URL", url.as_str()),
            ("REDIS_PREFIX", ""),
            ("CACHE_STORE", "redis"),
            ("CACHE_PREFIX", "admin-test:"),
            ("QUEUE_CONNECTION", "redis"),
            ("REDIS_QUEUE", "default"),
            ("HORIZON_PREFIX", "admin-horizon-test:"),
            ("APP_ENV", "local"),
        ]);
        cmd
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    let a = http::Server::launch(&mut app());
    let b = http::Server::launch(&mut app());
    let mut actor = Session::login(&a, "admin");
    let mut peer = Session::login(&b, "admin");
    let mut conn = redis::Client::open(url.as_str())
        .unwrap()
        .get_connection()
        .unwrap();
    for key in [
        "admin-test:front",
        "admin-test:front:adjacent",
        "other-test:front",
        "admin-test:refresh",
    ] {
        redis::cmd("SET")
            .arg(key)
            .arg("local-fixture")
            .query::<()>(&mut conn)
            .unwrap();
    }
    let cache = actor.call("GET", "dashboard/cache", Null, 200);
    assert_eq!(cache["configured_driver"], "redis");
    assert_eq!(cache["scopes"], json!(["front-page"]));
    assert_eq!(cache["locks"], json!(["refresh"]));
    let lock = peer.call("GET", "dashboard/cache/refresh/lock", Null, 200);
    assert_eq!(lock, json!({"locked":true}));
    assert!(!cache.to_string().contains("local-fixture"));
    actor.call(
        "POST",
        "dashboard/cache/front-page/invalidate",
        json!({"key":"other-test:front"}),
        422,
    );
    peer.call(
        "POST",
        "dashboard/cache/front-page/invalidate",
        json!({}),
        204,
    );
    for (key, expected) in [
        ("admin-test:front", 0),
        ("admin-test:front:adjacent", 1),
        ("other-test:front", 1),
        ("admin-test:refresh", 1),
    ] {
        assert_eq!(
            redis::cmd("EXISTS")
                .arg(key)
                .query::<i32>(&mut conn)
                .unwrap(),
            expected,
            "{key}"
        );
    }

    let dashboard = "dashboard";
    let link = |actor: &mut Session<'_>| {
        actor.call("GET", dashboard, Null, 200)["links"]
            .as_array()
            .unwrap()
            .iter()
            .any(|link| link["name"] == "Horizon")
    };
    assert!(link(&mut actor));
    let stats = |session: &Session<'_>, expected| {
        let cookie = session
            .cookies
            .values()
            .cloned()
            .collect::<Vec<_>>()
            .join("; ");
        let response = session.server.send(
            "GET",
            "/horizon/api/stats",
            "application/json",
            Some(("Cookie", &cookie)),
        );
        assert_eq!(response.status(), expected, "{}", response.body);
        if expected == 200 {
            serde_json::from_str::<Value>(&response.body).unwrap()
        } else {
            Null
        }
    };
    assert_eq!(stats(&peer, 200)["processes"], 0);
    let mut master = HorizonProcess(app().args(["artisan", "horizon"]).spawn().unwrap());
    let wait_until = |session: &Session<'_>, predicate: &dyn Fn(&Value) -> bool| {
        let start = Instant::now();
        loop {
            let status = stats(session, 200);
            if predicate(&status) {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "{status}");
            std::thread::sleep(Duration::from_millis(150));
        }
    };
    wait_until(&peer, &|data| {
        data["processes"].as_u64().unwrap_or_default() > 0
    });
    let original = "22222222-2222-4222-9222-000000000302";
    let job = json!({"version":1,"uuid":original,"name":"fixture.horizon-missing","data":{},"options":{"backoff":[],"max_tries":1}});
    db.fixture_write(&format!("INSERT INTO failed_jobs(uuid,connection,queue,payload,exception,failed_at) VALUES('{original}','redis','default','{job}','horizon fixture',CURRENT_TIMESTAMP)"));
    let retried = actor.call(
        "POST",
        "dashboard/failures/retry",
        json!({"ids":[original]}),
        200,
    );
    assert_eq!(retried["items"][0]["status"], "queued");
    wait_until(&peer, &|data| {
        data["failedJobs"].as_u64().unwrap_or_default() > 0
    });
    assert_eq!(db.column("SELECT uuid FROM failed_jobs"), vec![original]);
    let [role]: [String; 1] = db
        .column("SELECT id FROM admin_roles WHERE name='administrator'")
        .try_into()
        .unwrap();
    db.fixture_write(&format!(
        "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='admin.system.view'"
    ));
    assert!(!link(&mut actor));
    stats(&peer, 403);
    assert!(run(app().args(["artisan", "horizon:terminate"]), 30).success());
    assert!(child::wait(&mut master.0, 20).success());
}
