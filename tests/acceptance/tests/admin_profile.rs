//! 只在隔离制品中记录 SQL，使用普通页面制品测量浏览器时间。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "admin/host.rs"]
mod host;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;
use acceptance::{Scratch, build, run, source};
use serde_json::{Value, json};
use session::Session;
use std::{
    process::Command,
    time::{Duration, Instant},
};

fn sample(user: &Session<'_>, path: &str, check: impl Fn(&Value)) -> usize {
    let cookies = user
        .cookies
        .values()
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    let mut counts = Vec::new();
    let mut elapsed = Vec::new();
    for _ in 0..6 {
        let start = Instant::now();
        let reply = http::request(
            user.server.address,
            "GET",
            &format!("/api/admin/v1/{path}"),
            "application/json",
            [("Cookie", cookies.as_str())],
            "",
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(reply.status(), 200);
        let data = serde_json::from_str::<Value>(&reply.body).unwrap();
        counts.push(
            reply
                .header("X-Test-Sql")
                .unwrap()
                .parse::<usize>()
                .unwrap(),
        );
        elapsed.push(start.elapsed());
        check(&data);
    }
    println!("{path} SQL {counts:?} {elapsed:.2?}");
    assert!(counts.iter().all(|n| *n > 0));
    assert!(
        counts[1..].iter().all(|n| *n == counts[1]),
        "{path} {counts:?}"
    );
    counts[5]
}

fn queries(server: &http::Server) {
    let user = Session::login(server, "admin");
    for path in [
        "blog-articles",
        "forum-topics",
        "roles/members",
        "blog-articles/options/category_id",
        "blog-articles/options/tag_ids",
    ] {
        let counts = [1, 20, 100].map(|n| {
            sample(&user, &format!("{path}?per_page={n}"), |body| {
                let data = &body["data"];
                let items = data.get("items").unwrap_or(data).as_array().unwrap();
                assert_eq!(items.len(), n);
                if path == "blog-articles" {
                    for row in items {
                        assert_eq!(row.get("cover_id").unwrap(), row.get("id").unwrap());
                        assert!(row.get("attachment_ids").is_none());
                    }
                }
            })
        });
        assert_eq!(counts, [counts[0]; 3], "{path}");
    }
    let counts = [(1, 1, 1), (2, 12, 20)].map(|(key, tags, references)| {
        sample(&user, &format!("blog-articles/{key}"), |body| {
            assert_eq!(body["related"]["tag_ids"].as_array().unwrap().len(), tags);
            assert_eq!(
                body["related"]["category_id"],
                json!([{"id":key,"label":format!("分类 {key}")}])
            );
            assert_eq!(
                body["data"]["references"].as_array().unwrap().len(),
                references
            );
        })
    });
    assert_eq!(counts[0], counts[1]);
}

#[test]
fn queries_and_navigation() {
    let src = source();
    let args = ["admin", "blog", "forum"];
    let binary = build(&src, &args);
    let scratch = Scratch::new("admin-profile");
    let root = scratch.path();
    let db = db::Database::new("sqlite", root);
    let app = || {
        let mut cmd = site::command(&binary, root);
        db.configure(&mut cmd);
        cmd
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    assert!(run(app().args(["artisan", "admin:user", "1"]), 60).success());
    for i in 0..100 {
        let key = i + 1;
        for sql in [
            format!(
                "INSERT INTO users(name,email,password) VALUES ('Reader {i}','u{i}@example.test','disabled')"
            ),
            format!(
                "INSERT INTO blog_articles(author_id,title,content) VALUES (1,'文章 {i}','正文')"
            ),
            format!(
                "INSERT INTO forum_topics(author_id,title,content,kind) VALUES (1,'帖子 {i}','回复','discussion')"
            ),
            format!("INSERT INTO blog_categories(author_id,name) VALUES (1,'分类 {key}')"),
            format!("INSERT INTO blog_tags(author_id,name) VALUES (1,'标签 {key}')"),
            format!("UPDATE blog_articles SET category_id={key} WHERE id={key}"),
            format!("INSERT INTO blog_article_tag(article_id,tag_id) VALUES ({key},{key})"),
            format!(
                "INSERT INTO blog_references(article_id,position,title,kind) VALUES ({key},1,'书名','book')"
            ),
        ] {
            db.fixture_write(&sql);
        }
    }
    for i in 3..14 {
        db.fixture_write(&format!(
            "INSERT INTO blog_article_tag(article_id,tag_id) VALUES (2,{i})"
        ));
    }
    for i in 2..21 {
        db.fixture_write(&format!("INSERT INTO blog_references(article_id,position,title,kind) VALUES (2,{i},'附录 {i}','book')"));
    }
    {
        let server = http::Server::launch(&mut app());
        assert!(
            run(
                Command::new("node")
                    .current_dir(&src)
                    .arg("tests/admin/account_profile.mjs")
                    .arg(format!("http://{}", server.address)),
                120
            )
            .success()
        );
    }
    db.fixture_write("INSERT INTO admin_media(id,user_id,name,path,mime,bytes) SELECT id,1,title,'cover-'||id,'image/png',42 FROM blog_articles");
    db.fixture_write("INSERT INTO admin_media_references(settings_group,field_name,media_id) SELECT '@r:blog-articles:cover_id:'||id,CAST(id AS TEXT),id FROM blog_articles");
    let config = src.join("bootstrap/app.rs");
    {
        let _edit = host::HostFile::edit(
            config,
            &[(
                "web.append(default_middleware);",
                include_str!("admin/profile.stub"),
            )],
        );
        assert_eq!(build(&src, &args), binary);
    }
    queries(&http::Server::launch(&mut app()));
}
