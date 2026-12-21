//! 后台遥测状态与同一实际操作的 OTLP 出口证据。
use super::{
    collector::Collector,
    db, http,
    records::{Signals, attrs},
    run, site,
};
use acceptance::{HostFile, Scratch, build, source};
use serde_json::Value::Null;
use std::{
    process::Command,
    time::{Duration, Instant},
};

#[test]
fn telemetry_page_correlates_requests_without_exposing_credentials() {
    let src = source();
    let _route = HostFile::edit(
        src.join("routes/web.rs"),
        &[(
            "pub fn routes(route: &mut Router) {",
            r#"openrust_admin::register_page!(openrust_admin::TelemetryStatus);
pub fn routes(route: &mut Router) {
    route.get("/telemetry-probe", async || "telemetry probe");
    route.get("/telemetry-fixture/flush", async || {
        let agent = openrust::support::facades::App::make::<openrust_new_relic::NewRelic>().await.unwrap();
        let _ = agent.flush().await;
        openrust::http::StatusCode::NO_CONTENT
    });"#,
        )],
    );
    let binary = build(&src, &["admin"]);
    let scratch = Scratch::new("admin-telemetry");
    let root = scratch.path();
    let driver = match (
        std::env::var_os("REQUIRE_MYSQL"),
        std::env::var_os("REQUIRE_POSTGRES"),
    ) {
        (None, None) => "sqlite",
        (Some(_), None) => "mysql",
        (None, Some(_)) => "pgsql",
        _ => panic!("一次只使用一个隔离数据库"),
    };
    let db = db::Database::new(driver, root);
    let command = || {
        let mut cmd = site::command(&binary, root);
        for (name, _) in std::env::vars_os() {
            if name
                .to_str()
                .is_some_and(|name| name.starts_with("OTEL_") || name.starts_with("NEW_RELIC_"))
            {
                cmd.env_remove(name);
            }
        }
        db.configure(&mut cmd);
        cmd.envs([
            ("APP_DISABLED_RUNNERS", "queue,schedule"),
            ("TELESCOPE_ENABLED", "false"),
            ("LOG_LEVEL", "warning"),
        ]);
        cmd
    };
    assert!(run(command().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    assert!(run(command().args(["artisan", "admin:user", "1"]), 30).success());
    let before = http::Server::launch(&mut command());
    let mut inactive = super::session::Session::login(&before, "admin");
    let endpoint = "schemas/telemetry-status";
    let page = inactive.call("GET", endpoint, Null, 200).to_string();
    assert!(page.contains("未配置追踪导出") && page.contains("未启用遥测采集"));

    let otlp = Collector::new();
    let new_relic = Collector::new();
    let enabled = || {
        let mut cmd = command();
        cmd.env("OTEL_EXPORTER_OTLP_ENDPOINT", &otlp.origin)
            .env(
                "OTEL_EXPORTER_OTLP_HEADERS",
                "authorization=telemetry-fixture-header",
            )
            .env("OTEL_BSP_SCHEDULE_DELAY", "100")
            .env("NEW_RELIC_COLLECTOR_ENDPOINT", &new_relic.origin)
            .env("NEW_RELIC_LICENSE_KEY", "telemetry-fixture-license")
            .env("NEW_RELIC_ENABLED", "true")
            .env("NEW_RELIC_TRACE_SAMPLE_RATIO", "1");
        cmd
    };
    let active = http::Server::launch(&mut enabled());
    let mut actor = super::session::Session::login(&active, "admin");
    let page = actor.call("GET", endpoint, Null, 200).to_string();
    assert!(page.contains("已配置追踪导出") && page.contains("本进程尝试导出"));
    for secret in [
        &otlp.origin,
        &new_relic.origin,
        "telemetry-fixture-header",
        "telemetry-fixture-license",
    ] {
        assert!(!page.contains(secret));
    }

    let foreign = "external-fixture-correlation-id";
    let trace = "1234567890abcdef1234567890abcdef";
    let parent = format!("00-{trace}-1234567890abcdef-01");
    let ignored = active.send_headers(
        "GET",
        "/telemetry-probe",
        "text/plain",
        [("traceparent", parent.as_str()), ("x-request-id", foreign)],
    );
    assert_eq!(ignored.status(), 200);
    assert_eq!(ignored.header("x-request-id"), Some(foreign));
    let reply = active.send("GET", "/telemetry-probe", "text/plain", None);
    assert_eq!(reply.status(), 200);
    let id = reply.header("x-request-id").unwrap();
    let rendered = actor.request("GET", endpoint, Null);
    assert_eq!(rendered.status(), 200);
    let page_id = rendered.header("x-request-id").unwrap();
    let flush = active.send("GET", "/telemetry-fixture/flush", "text/plain", None);
    assert_eq!(flush.status(), 204);

    let spans_match = |signals: Signals| {
        let mut seen_generated = false;
        let mut seen_foreign = false;
        let mut seen_admin = false;
        for (_, span) in &signals.spans {
            let values = attrs(&span.attributes);
            let key = &values["openrust.request.id"];
            if span.name == "GET /api/admin/v1/schemas/telemetry-status" && key == page_id {
                seen_admin = true;
            }
            if span.name == "GET /telemetry-probe" && hex::encode(&span.trace_id) == trace {
                assert!(key.is_null(), "{values:?}");
                seen_foreign = true;
            }
            if span.name == "GET /telemetry-probe" && key == id {
                seen_generated = true;
            }
        }
        seen_foreign && seen_generated && seen_admin
    };
    let values = std::cell::RefCell::new(String::new());
    await_export(
        || {
            let ot = otlp.native_signals();
            let nr = new_relic.signals(0);
            let sample = |signals: &Signals| {
                signals
                    .spans
                    .iter()
                    .filter(|(_, span)| span.kind == 2)
                    .map(|(_, span)| {
                        (
                            span.name.clone(),
                            hex::encode(&span.trace_id),
                            attrs(&span.attributes)["openrust.request.id"].clone(),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            *values.borrow_mut() = format!(
                "ot={:?}, nr={:?}, metrics={}, id={id}, page={page_id}",
                sample(&ot),
                sample(&nr),
                nr.metrics.len()
            );
            spans_match(ot) && !nr.metrics.is_empty() && spans_match(nr)
        },
        || values.borrow().clone(),
    );
    for collector in [&otlp, &new_relic] {
        for batch in &collector.state().records {
            let payload = String::from_utf8_lossy(&batch.bytes);
            assert!(!payload.contains(foreign));
            assert!(!payload.contains("telemetry-fixture-header"));
            assert!(!payload.contains("telemetry-fixture-license"));
            if batch.path == "/v1/metrics" {
                assert!(!payload.contains("openrust.request.id"));
            }
        }
    }
    new_relic.respond("/v1/traces", &[400]);
    let failed_export = actor.request("GET", endpoint, Null);
    assert_eq!(failed_export.status(), 200);
    let flush = active.send("GET", "/telemetry-fixture/flush", "text/plain", None);
    assert_eq!(flush.status(), 204);
    let page = actor.call("GET", endpoint, Null, 200);
    let counters = page["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["title"] == "New Relic")
        .unwrap()["items"]
        .as_array()
        .unwrap();
    for label in ["本进程尝试导出", "本进程导出失败"] {
        let count = counters.iter().find(|item| item[0] == label).unwrap()[1]
            .as_str()
            .unwrap()
            .parse::<u64>()
            .unwrap();
        assert!(count > 0, "{label}");
    }
    let mut chrome = Command::new("node");
    chrome
        .current_dir(&src)
        .arg("tests/admin/telemetry.mjs")
        .arg(format!("http://{}", active.address));
    assert!(run(&mut chrome, 30).success());
    let [role]: [String; 1] = db
        .column("SELECT id FROM admin_roles WHERE name='administrator'")
        .try_into()
        .unwrap();
    db.fixture_write(&format!("DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='admin.pages.telemetry-status.view'"));
    actor.call("GET", endpoint, Null, 403);
    inactive.call("GET", endpoint, Null, 403);
}

fn await_export(mut received: impl FnMut() -> bool, debug: impl Fn() -> String) {
    let limit = Instant::now() + Duration::from_secs(30);
    while !received() {
        assert!(
            Instant::now() < limit,
            "等待隔离 OTLP 出口超时: {}",
            debug()
        );
        std::thread::sleep(Duration::from_millis(120));
    }
}
