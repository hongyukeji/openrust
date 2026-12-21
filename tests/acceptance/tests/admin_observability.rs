//! 实际 Pail 捕获、Pulse 指标与 Telescope 异常走同一后台会话及独立采集进程。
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
use serde_json::{Value::Null, json};
use session::Session;
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const SECRET: &str = "private-fixture-body-302";
const PAIL: &str = "schemas/log-events";

struct Capture(Child);
impl Drop for Capture {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[test]
fn diagnostics_use_runtime_data_and_respect_permissions() {
    let src = source();
    let _provider = HostFile::edit(
        src.join("app/providers/app_service_provider.rs"),
        &[(
            "fn boot(&mut self, _app: &Application) -> HttpFuture<'_, ProviderResult> {\n        Box::pin(async {",
            r#"fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
            Box::pin(async move {
                use openrust::{auth::access::GateRegistry, http::{HttpError,Request}, support::facades::Gate};
                use openrust_telescope::Telescope;
                let access=app.make::<GateRegistry>().await?;
                access.define("viewPulse", |user, _| {
                    let allowed = matches!(user.get_auth_identifier(), openrust::auth::AuthIdentifier::Integer(1) | openrust::auth::AuthIdentifier::UnsignedInteger(1));
                    Box::pin(async move { Ok(allowed.into()) })
                });
                fn telescope(request:&mut Request)->HttpFuture<'_,Result<bool,HttpError>>{
                    Box::pin(async move {Ok(Gate::allows(request,"admin.exceptions.trace",&[]).await?)})
                }
                app.make::<Telescope>().await?.auth(telescope);
        "#,
        )],
    );
    let _web = HostFile::edit(
        src.join("routes/web.rs"),
        &[(
            "pub fn routes(route: &mut Router) {",
            r#"use openrust::{http::{HttpError,HttpFuture,Request,Response},support::facades::Log,log::LogContext};
        openrust_admin::register_page!(openrust_admin::LogEvents);

        fn probe(_: &mut Request)->HttpFuture<'_,Result<Response,HttpError>>{
            Box::pin(async {
                use openrust_pulse::facades::Pulse;
                let mut context=LogContext::new();
                context.insert("token".into(),serde_json::json!("private-fixture-body-302"));
                Log::warning("private-fixture-body-302",&context).map_err(|e|HttpError::Internal{source:e.into()})?;
                Pulse::record("slow_request","GET /operational-fixture",Some(51),None).await.map_err(|e|HttpError::Internal{source:e.into()})?.count().avg().max();
                Pulse::ingest().await.map_err(|e|HttpError::Internal{source:e.into()})?;
                Err(HttpError::Internal{source:std::io::Error::other("private-fixture-body-302").into()})
            })
        }
        pub fn routes(route: &mut Router) {
            route.get("/operational-fixture",probe);
        "#,
        )],
    );
    let bin = build(&src, &["admin"]);
    let scratch = Scratch::new("admin-observability");
    let root = scratch.path();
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
    let command = || {
        let mut cmd = site::command(&bin, root);
        db.configure(&mut cmd);
        cmd.envs([
            ("PULSE_ENABLED", "true"),
            ("TELESCOPE_ENABLED", "true"),
            ("TELESCOPE_QUEUE_CONNECTION", "sync"),
            ("PAIL_TESTS", "true"),
            ("LOG_LEVEL", "warning"),
            ("APP_DISABLED_RUNNERS", "queue,schedule"),
            ("APP_DEBUG", "false"),
        ]);
        cmd
    };
    assert!(run(command().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Writer','writer@example.test',password FROM users WHERE id=1");
    for user in ["1", "2"] {
        assert!(run(command().args(["artisan", "admin:user", user]), 30).success());
    }

    let a = http::Server::launch(&mut command());
    let b = http::Server::launch(&mut command());
    let mut actor = Session::login(&a, "admin");
    let mut outsider = Session::login(&b, "writer");
    let inactive = actor.call("GET", PAIL, Null, 200);
    assert!(inactive.to_string().contains("没有活动的 Pail 捕获"));
    let mut pail = Capture(
        command()
            .args(["artisan", "pail", "--timeout=35"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    wait_for(|| {
        std::fs::read_dir(root.join("storage/pail")).is_ok_and(|mut files| {
            files.any(|file| {
                file.is_ok_and(|entry| entry.path().extension().is_some_and(|ext| ext == "pail"))
            })
        })
    });
    let first = a.send("GET", "/operational-fixture", "application/json", None);
    assert_eq!(first.status(), 500);
    let reference = first.header("x-request-id").expect("HTTP 请求编号");
    let active = actor.call("GET", PAIL, Null, 200);
    let events = active["blocks"][0]["items"].as_array().unwrap();
    assert!(
        events.iter().any(|event| event[0]
            .as_str()
            .is_some_and(|s| s.contains("HTTP · WARNING"))
            && event[1]
                .as_str()
                .is_some_and(|s| s == format!("请求 {reference}"))),
        "{events:?}"
    );
    let text = active.to_string();
    assert!(!text.contains(SECRET));
    assert!(!text.contains("operational-fixture"));

    let dashboard = actor.call("GET", "dashboard", Null, 200);
    assert!(
        dashboard["links"]
            .as_array()
            .unwrap()
            .iter()
            .any(|link| link["name"] == "Pulse")
    );
    let dashboard = outsider.call("GET", "dashboard", Null, 200);
    assert!(
        !dashboard["links"]
            .as_array()
            .unwrap()
            .iter()
            .any(|link| link["name"] == "Pulse")
    );
    let metrics = web(&actor, "/pulse/api/metrics", 200);
    assert!(
        metrics.body.contains("operational-fixture"),
        "实际指标必须包含探针"
    );
    web(&outsider, "/pulse/api/metrics", 403);

    let mut browser = Command::new("node");
    browser
        .current_dir(&src)
        .arg("tests/admin/observability.mjs")
        .arg(format!("http://{}", a.address))
        .arg(reference);
    assert!(run(&mut browser, 30).success());

    let mut exceptions = actor.call("GET", "audit/exceptions", Null, 200);
    assert_eq!(exceptions["enabled"], true);
    if exceptions["items"].as_array().is_some_and(Vec::is_empty) {
        wait_for(|| {
            exceptions = actor.call("GET", "audit/exceptions", Null, 200);
            exceptions["items"]
                .as_array()
                .is_some_and(|items| !items.is_empty())
        });
    }
    assert!(!exceptions.to_string().contains(SECRET));
    let incident = exceptions["items"][0]["id"].as_str().unwrap();
    let trace = format!("audit/exceptions/{incident}/trace");
    let frames = actor.call("GET", &trace, Null, 200);
    assert!(!frames.to_string().contains(SECRET));
    let side = "SELECT id FROM admin_roles WHERE name='administrator'";
    let [role]: [String; 1] = db.column(side).try_into().unwrap();
    for ability in ["admin.pages.log-events.view", "admin.exceptions.trace"] {
        db.fixture_write(&format!(
            "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{ability}'"
        ));
    }
    actor.call("GET", PAIL, Null, 403);
    actor.call("GET", &trace, Null, 403);

    assert!(child::wait(&mut pail.0, 40).success());
    let fresh = http::Server::launch(command().env("TELESCOPE_ENABLED", "false"));
    let flags = Session::login(&fresh, "admin").call("GET", "audit/exceptions", Null, 200);
    assert_eq!(flags, json!({"enabled":false,"items":[],"next":null}));
}
fn web(session: &Session<'_>, path: &str, expected: u16) -> http::Reply {
    let cookie = session
        .cookies
        .values()
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    let reply = session
        .server
        .send("GET", path, "application/json", Some(("Cookie", &cookie)));
    assert_eq!(reply.status(), expected, "{path}");
    reply
}
fn wait_for(mut predicate: impl FnMut() -> bool) {
    let start = Instant::now();
    while !predicate() {
        assert!(
            start.elapsed() < Duration::from_secs(12),
            "等候诊断数据超时"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}
