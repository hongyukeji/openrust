//! 让 CMS 通过各模块声明的公开投影读取内容。停用与重新启用期间使用同一隔离库。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
mod site;

use acceptance::{Scratch, build, run, source};
use serde_json::{Value, json};
use std::process::Command;

#[test]
fn portal_uses_only_active_public_sources() {
    let src = source();
    let scratch = Scratch::new("cms-portal");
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
    let grants = |cmd: &mut Command| {
        db.configure(cmd);
        cmd.envs([
            ("CMS_WEB", "true"),
            ("CMS_PUBLIC_API", "true"),
            ("BLOG_PUBLIC_API", "false"),
            ("TELESCOPE_ENABLED", "false"),
            ("APP_DISABLED_RUNNERS", "queue,schedule"),
        ]);
    };
    let all = ["admin", "cms", "blog", "forum"];
    let exe = build(&src, &all);
    let mut migrate = site::command(&exe, root);
    grants(&mut migrate);
    assert!(run(migrate.args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    db.fixture_write("INSERT INTO blog_articles(id,author_id,title,content) VALUES(1001,1,'Current draft','Internal article body'),(1002,1,'Unpublished draft','Private')");
    db.fixture_write("INSERT INTO blog_article_revisions(article_id,editor_id,saved_at,revision,title,summary,content,review_state,reviewed_at) VALUES(1001,1,'2026-12-21T00:00:00Z',1,'Published & news','Published excerpt','Public detail','published','2026-12-21T01:00:00Z'),(1002,1,'2026-12-21T00:00:00Z',1,'Unpublished draft',NULL,'Private','draft',NULL)");
    db.fixture_write("INSERT INTO forum_boards(id,name,visibility) VALUES(1000,'Public','public'),(1001,'Members','members')");
    db.fixture_write("INSERT INTO forum_topics(id,board_id,author_id,title,kind,content,state,reply_count) VALUES(1001,1000,1,'Quiet topic','discussion','Details','open',2),(1002,1000,1,'Popular topic','discussion','Details','open',7),(1003,1001,1,'Members only','discussion','Private','open',11),(1004,1000,1,'Unlisted draft','discussion','Private','draft',13)");

    let live = || {
        let mut command = site::command(&exe, root);
        grants(&mut command);
        http::Server::launch(&mut command)
    };
    let a = live();
    let b = live();
    let mut admin = site::command(&exe, root);
    grants(&mut admin);
    assert!(run(admin.args(["artisan", "admin:user", "1"]), 30).success());
    let mut actor = session::Session::login(&a, "admin");
    actor.call(
        "POST",
        "forum-topics/1004/actions/post",
        json!({"versions":{"1004":1},"board_id":1000}),
        200,
    );
    let rows = list(&b, "forum");
    let row = rows.iter().find(|item| item["id"] == 1004).unwrap();
    assert!(
        row["published_at"]
            .as_str()
            .is_some_and(|s| s.ends_with('Z'))
    );
    db.fixture_write("UPDATE forum_topics SET state='draft' WHERE id=1004");

    assert_eq!(list(&a, "blog")[0]["title"], "Published & news");
    assert_eq!(list(&a, "blog").len(), 1);
    assert_eq!(list(&b, "forum")[0]["title"], "Popular topic");
    assert_eq!(list(&b, "forum").len(), 2);
    let blog_url = "/blog/1001";
    let topic_url = "/forum/topics/1002";
    assert_eq!(list(&a, "blog")[0]["url"], blog_url);
    assert_eq!(list(&b, "forum")[0]["url"], topic_url);
    assert_eq!(a.send("GET", blog_url, "text/html", None).status(), 200);
    assert_eq!(b.send("GET", topic_url, "text/html", None).status(), 200);
    let mut web_only = site::command(&exe, root);
    grants(&mut web_only);
    let web_only = http::Server::launch(
        web_only
            .env("CMS_PUBLIC_API", "false")
            .env("APP_DEBUG", "true"),
    );
    let html = web_only.send("GET", "/cms/sources/blog", "text/html", None);
    assert_eq!(html.status(), 200, "{}", html.body);
    assert_eq!(
        web_only
            .send("GET", "/api/v1/cms/sources/blog", "application/json", None)
            .status(),
        404
    );
    drop(web_only);
    let mut browser = Command::new("node");
    browser
        .current_dir(&src)
        .arg("tests/admin/cms_portal.mjs")
        .arg(format!("http://{}", a.address));
    assert!(run(&mut browser, 30).success());

    db.fixture_write(
        "UPDATE blog_article_revisions SET review_state='withdrawn' WHERE article_id=1001",
    );
    db.fixture_write("UPDATE forum_boards SET visibility='members' WHERE id=1000");
    for server in [&a, &b] {
        assert!(list(server, "blog").is_empty());
        assert!(list(server, "forum").is_empty());
        assert_eq!(
            server.send("GET", blog_url, "text/html", None).status(),
            404
        );
        assert_eq!(
            server.send("GET", topic_url, "text/html", None).status(),
            404
        );
    }

    drop(a);
    drop(b);
    db.fixture_write(
        "UPDATE blog_article_revisions SET review_state='published' WHERE article_id=1001",
    );
    db.fixture_write("UPDATE forum_boards SET visibility='public' WHERE id=1000");
    for (features, blog, forum) in [
        (&["cms"][..], false, false),
        (&["cms", "blog"][..], true, false),
        (&["cms", "forum"][..], false, true),
        (&all[..], true, true),
    ] {
        let bin = build(&src, features);
        let mut control = site::command(&bin, root);
        grants(&mut control);
        let server = http::Server::launch(&mut control);
        for (name, installed) in [("blog", blog), ("forum", forum)] {
            let path = format!("/cms/sources/{name}");
            let status = if installed { 200 } else { 404 };
            assert_eq!(
                server.send("GET", &path, "text/html", None).status(),
                status
            );
            assert_eq!(
                server
                    .send("GET", &format!("/api/v1{path}"), "application/json", None)
                    .status(),
                status
            );
        }
        assert_eq!(
            server
                .send(
                    "GET",
                    "/api/v1/cms/sources/nonexistent",
                    "application/json",
                    None
                )
                .status(),
            404
        );
        if blog {
            assert_eq!(list(&server, "blog")[0]["title"], "Published & news");
        }
        if forum {
            assert_eq!(list(&server, "forum")[0]["title"], "Popular topic");
        }
    }
}

fn list(server: &http::Server, source: &str) -> Vec<Value> {
    let path = format!("/api/v1/cms/sources/{source}");
    let reply = server.send("GET", &path, "application/json", None);
    assert_eq!(reply.status(), 200, "{path}");
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    let value: Value = serde_json::from_str(&reply.body).unwrap();
    value["data"].as_array().unwrap().clone()
}
