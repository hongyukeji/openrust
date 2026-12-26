use super::app::{App, Process, capture, isolated, until};
use serde_json::Value;
use std::{net::TcpListener, process::Command};

#[path = "../../../../tests/support/live_http.rs"]
mod live_http;

#[test]
#[ignore = "需要 Chromium、Playwright 与独立 Redis 夹具"]
fn groups_in_native_dashboard() {
    isolated("workload::groups_in_native_dashboard", || {
        let mut app = App::new();
        app.var("HORIZON_PATH", "operations/horizon");
        app.var("HORIZON_PROBE_EMPTY_DEFAULTS", "1");
        app.prepare();
        let dashboard = "/operations/horizon";
        let endpoint = format!("{dashboard}/api/workload");
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
            .to_string();
        let mut command = app.artisan(&[
            "serve",
            "--host=127.0.0.1",
            &format!("--port={port}"),
            "--tries=0",
        ]);
        command.env("APP_PORT", &port);
        let server = live_http::Server::launch(&mut command);
        assert_eq!(server.send("GET", dashboard, "*/*", None).status(), 403);
        assert_eq!(server.send("GET", &endpoint, "*/*", None).status(), 403);

        let mut master =
            Process::start(app.artisan(&["horizon", "--environment=dashboard-workload"]));
        let pools = until(100, 20, || {
            master.alive();
            let response = server.send(
                "GET",
                &endpoint,
                "*/*",
                Some(("x-test-operator", "operator")),
            );
            assert_eq!(response.status(), 200);
            assert_eq!(response.header("cache-control"), Some("no-store"));
            let pools: Vec<Value> = serde_json::from_str(&response.body).unwrap();
            (pools.len() == 3 && pools.iter().all(|pool| pool["processes"] == 1)).then_some(pools)
        });
        let mut browser = Command::new("node");
        browser
            .current_dir(acceptance::source())
            .arg("vendor/openrust-horizon/tests/dashboard_browser.mjs")
            .arg(format!("http://{}{dashboard}", server.address))
            .arg("workload");
        let result = acceptance::run(&mut browser, 50);
        capture(app.artisan(&["horizon:terminate", "--wait"]), &[0], 35);
        master.finish(20, 0);
        assert_eq!(pools[0]["name"], "0,1");
        assert!(pools[0]["split_queues"].is_array());
        assert_eq!(pools[1]["name"], "1,0");
        assert!(pools[1]["split_queues"].is_object());
        assert_eq!(pools[2]["name"], "standalone");
        assert!(pools[2]["split_queues"].is_null());
        assert!(result.success(), "{result}");
    });
}
