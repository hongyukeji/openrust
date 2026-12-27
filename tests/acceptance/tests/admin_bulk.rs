//! 三库共用一次生成和编译的文章宿主，验证跨页选择、表单与并发发布。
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
#[path = "admin/article.rs"]
pub mod article;
#[path = "../../support/http_fixture.rs"]
pub mod fixture;
use acceptance::run;
use serde_json::{Value::Null, json};
use std::{
    env,
    path::Path,
    process::Command,
    sync::{Barrier, OnceLock},
    thread,
};
const PUBLISH: &str = "articles/bulk/publish";
fn race(a: &Session, b: &Session) {
    let barrier = Barrier::new(2);
    let send = |session: &Session, ids: [i32; 2]| {
        let cookie = session
            .cookies
            .values()
            .cloned()
            .collect::<Vec<_>>()
            .join("; ");
        let body = json!({"ids":ids}).to_string();
        barrier.wait();
        session
            .server
            .send_body(
                "POST",
                &format!("/api/admin/v1/{PUBLISH}"),
                "application/json",
                [
                    ("Cookie", cookie.as_str()),
                    ("Content-Type", "application/json"),
                    ("X-CSRF-TOKEN", session.token.as_str()),
                ],
                &body,
            )
            .status()
    };
    let mut results = thread::scope(|scope| {
        let first = scope.spawn(|| send(a, [2, 3]));
        let second = send(b, [3, 2]);
        [first.join().unwrap(), second]
    });
    results.sort_unstable();
    assert_eq!(results, [200, 404]);
}
fn verify(bin: &Path, driver: &'static str) {
    let tmp = Scratch::new("admin-bulk");
    let mut host = Host::new(tmp.path().join("site"), driver);
    host.db.generator_schema(db::GeneratorSchema::BulkArticles);
    host.check(bin, &["admin"], &Null);
    let node = host.launch(bin);
    let mut api = Session::login(&node, "admin");
    for i in 1..=12 {
        api.call(
            "POST",
            "articles",
            json!({"title":format!("Item {i:02}"),"content":"Body"}),
            201,
        );
    }
    host.db
        .fixture_write("UPDATE articles SET status='DRAFT' WHERE id=2");
    api.call("POST", PUBLISH, json!({"ids":[1,2]}), 404);
    assert_eq!(
        host.db
            .column("SELECT status FROM articles WHERE id IN (1,2) ORDER BY id"),
        ["draft", "DRAFT"]
    );
    host.db
        .fixture_write("UPDATE articles SET status='draft' WHERE id=2");
    let bridge = fixture::Fixture::new();
    let screenshot = tmp.path().join("failure.png");
    let saved = OnceLock::new();
    let (status, _) = bridge.respond(
        5,
        |step, req| {
            let mut api = Session::login(&node, "admin");
            assert_eq!(req.method, "POST");
            let mut data = json!({});
            match step {
                0 => {
                    assert_eq!(req.uri, "/list");
                    let entries = api.call("GET", "articles?per_page=20", Null, 200);
                    let mut ids = entries
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|v| v["status"] == "published")
                        .map(|v| v["id"].as_u64().unwrap())
                        .collect::<Vec<_>>();
                    ids.sort_unstable();
                    assert_eq!(ids, [1, 11]);
                }
                1 => {
                    assert_eq!(req.uri, "/blocked");
                    api.call("POST", "articles/11/actions/publish", json!({}), 404);
                    api.call("POST", PUBLISH, json!({"ids":[2,11]}), 404);
                    assert_eq!(api.call("GET", "articles/2", Null, 200)["status"], "draft");
                }
                2 => {
                    assert_eq!(req.uri, "/published");
                    assert_eq!(
                        api.call("GET", "articles/12", Null, 200)["status"],
                        "published"
                    );
                }
                3 => {
                    assert_eq!(req.uri, "/record");
                    let records = api.call("GET", "articles?search=Workflow", Null, 200);
                    assert_eq!(records.as_array().unwrap().len(), 1);
                    let id = records[0]["id"].as_u64().unwrap();
                    saved.set(id).unwrap();
                    data = json!({"id":id});
                }
                4 => {
                    let id = saved.get().unwrap();
                    assert_eq!(req.uri, format!("/saved/{id}"));
                    let item = api.call("GET", &format!("articles/{id}"), Null, 200);
                    assert_eq!(item["title"], "Updated");
                    assert_eq!(item["content"], "Retained edit");
                }
                _ => unreachable!(),
            }
            fixture::Reply::json(data)
        },
        || {
            let result = run(
                Command::new("node")
                    .current_dir(source())
                    .arg("tests/admin/bulk.mjs")
                    .arg(format!("http://localhost:{}/admin", node.address.port()))
                    .arg(bridge.url())
                    .arg(&screenshot),
                180,
            );
            if !result.success() && screenshot.exists() {
                let dest =
                    env::temp_dir().join(format!("bulk-{driver}-{}.png", std::process::id()));
                std::fs::rename(screenshot, &dest).unwrap();
                eprintln!("失败截图 {}", dest.display());
            }
            result
        },
    );
    assert!(status.success());
    let other = host.launch(bin);
    race(&api, &Session::login(&other, "admin"));
    assert_eq!(
        host.db
            .column("SELECT status FROM articles WHERE id IN (2,3)"),
        ["published", "published"]
    );
    println!("{driver} 浏览器与反序并发发布通过");
}

#[test]
fn bulk() {
    if env::var("DATABASE_SESSION_FIXTURE_CASE").as_deref() == Ok("bulk") {
        let binary = acceptance::target_dir()
            .join("debug")
            .join(format!("main{}", env::consts::EXE_SUFFIX));
        let engine = match (
            env::var("REQUIRE_MYSQL").as_deref(),
            env::var("REQUIRE_POSTGRES").as_deref(),
        ) {
            (Ok("1"), Err(_)) => "mysql",
            (Err(_), Ok("1")) => "pgsql",
            _ => panic!("需要单一隔离数据库"),
        };
        verify(&binary, engine);
        return;
    }
    let host = article::Article::prepare("admin");
    host.generate();
    host.customize();
    let bin = build(&host.root, &["admin"]);
    verify(&bin, "sqlite");
    for engine in ["mysql", "postgres"] {
        db::isolated("bulk", engine, || unreachable!());
    }
}
