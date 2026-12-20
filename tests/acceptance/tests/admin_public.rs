//! 同一可执行文件分别开启公开接口，限额应跨进程共享并按模块隔离。
mod admin;
#[path = "../../support/live_http.rs"]
pub mod http;

use acceptance::{Scratch, build, source};
use http::Server;
use std::process::Command;

const ARTICLES: &str = "/api/v1/articles";
const ENTRY: &str = "/api/v1/cms/entries/1";
const SESSION: &str = "/api/admin/v1/session";
const JSON: &str = "application/json";

fn denied_after_burst(first: &Server, second: &Server, paths: &[&str]) {
    let mut used = [0, 0];
    for index in 0..100 {
        let side = index % 2;
        let path = paths[(index / 2) % paths.len()];
        let reply = [first, second][side].send("GET", path, JSON, None);
        if reply.status() == 429 {
            assert!(reply.header("retry-after").unwrap().parse::<u64>().unwrap() > 0);
            assert!(used.iter().all(|&n| n < 60));
            assert!(index >= 60);
            println!(
                "{} 两实例在第 {} 次请求限流，分别通过 {used:?}",
                paths[0],
                index + 1
            );
            return;
        }
        assert_eq!(reply.status(), if path == ARTICLES { 200 } else { 404 });
        assert_eq!(reply.header("x-ratelimit-limit"), Some("60"));
        if index == 0 {
            assert_eq!(reply.header("x-ratelimit-remaining"), Some("59"));
        }
        used[side] += 1;
    }
    panic!("公开接口未在两实例间共享限额");
}

fn site(app: &impl Fn() -> Command, blog: bool, cms: bool) -> Server {
    Server::launch(
        app()
            .env("BLOG_PUBLIC_API", blog.to_string())
            .env("CMS_PUBLIC_API", cms.to_string()),
    )
}

#[test]
fn public_routes_are_explicit_versioned_and_throttled_independently() {
    let source = source();
    let binary = build(&source, &["blog", "forum", "cms"]);
    let scratch = Scratch::new("admin-public");
    let app = admin::application(&binary, scratch.path());
    let default = Server::launch(
        app()
            .env_remove("BLOG_PUBLIC_API")
            .env_remove("CMS_PUBLIC_API"),
    );
    for path in [ARTICLES, ENTRY] {
        assert_eq!(default.send("POST", path, JSON, None).status(), 404);
    }
    drop(default);
    for (blog, cms) in [(false, false), (false, true), (true, false), (true, true)] {
        let server = site(&app, blog, cms);
        for (path, enabled) in [(ARTICLES, blog), ("/api/v1/articles/1", blog), (ENTRY, cms)] {
            if !enabled {
                assert_eq!(server.send("GET", path, JSON, None).status(), 404);
            }
            // 已注册的只读详情也可能返回 404，另用错误方法区分路由是否存在。
            assert_eq!(
                server.send("POST", path, JSON, None).status(),
                if enabled { 405 } else { 404 },
                "{path}"
            );
        }
        for path in [
            "/api/articles",
            "/api/blog/articles",
            "/api/v2/articles",
            "/api/v2/cms/entries/1",
            "/api/v1/forum/topics",
        ] {
            assert_eq!(server.send("GET", path, JSON, None).status(), 404, "{path}");
        }
        assert_eq!(server.send("GET", SESSION, JSON, None).status(), 200);
    }
    let first = site(&app, true, true);
    let second = site(&app, true, true);
    denied_after_burst(&first, &second, &[ARTICLES, "/api/v1/articles/1"]);
    assert_eq!(first.send("GET", SESSION, JSON, None).status(), 200);
    assert_eq!(second.send("GET", "/blog", "text/html", None).status(), 200);
    denied_after_burst(&first, &second, &[ENTRY]);
    assert_eq!(second.send("GET", SESSION, JSON, None).status(), 200);
}
