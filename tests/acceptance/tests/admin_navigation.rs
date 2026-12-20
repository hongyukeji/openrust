//! 发现真实管理员侧栏并验证桌面站内切换与窄屏直达。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "admin/modes.rs"]
mod modes;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;
use acceptance::{Scratch, build, source};
use modes::Host;
use session::Session;
#[path = "../../support/http_fixture.rs"]
pub mod fixture;
use acceptance::run;
use serde_json::{Value, json};
use std::process::Command;

#[test]
fn sidebar_and_tabs() {
    let src = source();
    let features = ["admin", "blog", "forum"];
    let binary = build(&src, &features);
    let tmp = Scratch::new("admin-navigation");
    let mut host = Host::new(tmp.path().join("site"), "sqlite");
    host.check(&binary, &features, &Value::Null);
    let node = host.launch(&binary);
    let bridge = fixture::Fixture::default();
    let screenshot = tmp.path().join("failure.png");
    let (status, _) = bridge.respond(
        2,
        |i, req| {
            assert_eq!(req.method, "POST");
            assert_eq!(req.uri, ["/seed", "/total"][i]);
            let mut api = Session::login(&node, "admin");
            if i == 0 {
                for n in 0..16 {
                    api.call(
                        "POST",
                        "blog-articles",
                        json!({"title":format!("Tab state {n}"),"content":"Body"}),
                        201,
                    );
                }
                fixture::Reply::json(json!({"created":16}))
            } else {
                let response = api.envelope("GET", "blog-articles?per_page=20", Value::Null, 200);
                let total = response["meta"]["total"].as_u64().unwrap();
                assert!(total > 16);
                fixture::Reply::json(json!({"total":total}))
            }
        },
        || {
            let result = run(
                Command::new("node")
                    .current_dir(&src)
                    .arg("tests/admin/navigation.mjs")
                    .arg(format!("http://{}", node.address))
                    .arg(bridge.url())
                    .arg(&screenshot),
                360,
            );
            if !result.success() && screenshot.is_file() {
                let path = std::env::temp_dir()
                    .join(format!("admin-navigation-{}.png", std::process::id()));
                std::fs::rename(&screenshot, &path).unwrap();
                eprintln!("侧栏失败截图保存在 {}", path.display());
            }
            result
        },
    );
    assert!(status.success());
}
