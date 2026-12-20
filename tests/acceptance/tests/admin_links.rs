//! 登录、资源深链接和个人待办均须按当前身份及授权访问。
mod admin;
#[path = "admin/configured.rs"]
mod configured;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
use acceptance::{Scratch, build, run, source};
use admin::site;
use std::process::Command;

#[test]
fn resource_links_respect_identity_and_current_permissions() {
    let source = source();
    let binary = build(&source, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("admin-links");
    let root = scratch.path();
    let app = admin::application(&binary, root);
    let database = root.join("links.sqlite");
    let server = http::Server::launch(&mut app());
    let mut workspace = Command::new("node");
    workspace
        .current_dir(&source)
        .arg("tests/admin/workspace.mjs")
        .arg(format!("http://{}", server.address));
    // 暗色模式在两种视口下逐页等待真实接口和资产加载。
    assert!(run(&mut workspace, 240).success());

    let mut check = Command::new("node");
    check
        .current_dir(&source)
        .arg("tests/admin/links.mjs")
        .arg(format!("http://{}", server.address))
        .arg(&database);
    assert!(run(&mut check, 120).success());
}

#[test]
fn login_restores_only_authorized_pages_without_replaying_writes() {
    browser_case("admin-login", "tests/admin/signin.mjs", 90);
}

#[test]
fn team_tasks_follow_the_current_assignee_only() {
    two_replicas(
        "admin-team",
        "tests/admin/team_tasks.mjs",
        |_| {},
        |db| {
            assert_eq!(
                db.column("SELECT result FROM admin_team_tasks WHERE id=1"),
                ["Reviewed successfully"]
            );
            assert_eq!(
                db.column("SELECT content FROM admin_todos WHERE id=1"),
                ["Do not share"]
            );
        },
    );
}

#[test]
fn blog_categories_move_only_visible_editable_drafts() {
    two_replicas(
        "blog-categories",
        "tests/admin/blog_categories.mjs",
        |db| {
            db.fixture_write("INSERT INTO blog_categories(author_id,name) VALUES(2,'Private')");
            db.fixture_write("INSERT INTO blog_tags(author_id,name) VALUES(2,'Secret')");
        },
        |db| {
            assert_eq!(db.column("SELECT revision FROM blog_articles WHERE author_id=1 AND title LIKE 'Batch%' ORDER BY id"), ["2","2"]);
            assert_eq!(
                db.column("SELECT COUNT(*) FROM blog_article_revisions WHERE title LIKE 'Batch%'"),
                ["4"]
            );
            assert_eq!(db.column("SELECT COUNT(*) FROM blog_articles a JOIN blog_categories c ON a.category_id=c.id WHERE a.title LIKE 'Batch%' AND c.name='Destination'"), ["2"]);
        },
    );
}

#[test]
fn blog_search_pages_use_only_visible_revisions() {
    two_replicas(
        "blog-search",
        "tests/admin/blog_search.mjs",
        |db| {
            let rows = (1..=23)
                .map(|id| format!("({id},1,'Draft {id}','草稿正文')"))
                .collect::<Vec<_>>()
                .join(",");
            db.fixture_write(&format!(
                "INSERT INTO blog_articles(id,author_id,title,content) VALUES {rows}"
            ));
            let rows = (1..=23)
                .map(|id| {
                    let state = if id == 23 { "withdrawn" } else { "published" };
                    let summary = if id == 1 { "仅摘要" } else { "介绍" };
                    let title = if id == 2 { "标题检索" } else { "新文章" };
                    let content = if id == 22 {
                        "其他正文"
                    } else {
                        "中文 & 100%_!"
                    };
                    format!("({id},1,1,'1','{title}{id}','{summary}','{content}','{state}','1')")
                })
                .collect::<Vec<_>>()
                .join(",");
            db.fixture_write(&format!("INSERT INTO blog_article_revisions(article_id,editor_id,revision,saved_at,title,summary,content,review_state,reviewed_at) VALUES {rows}"));
        },
        |db| {
            assert_eq!(
                db.column("SELECT COUNT(*) FROM blog_article_revisions"),
                ["23"]
            )
        },
    );
}

#[test]
fn blog_revisions_follow_authorized_cursor_across_replicas() {
    two_replicas(
        "blog-history",
        "tests/admin/blog_history.mjs",
        |db| {
            db.fixture_write("INSERT INTO blog_articles(id,author_id,title,content,revision) VALUES (1,1,'My draft','Current',42),(2,2,'Other draft','Other',42)");
            let rows = (1..=42)
                .map(|n| format!("(1,1,{n},'2026-12-21','Old {n}','Hidden body'),(2,2,{n},'Other date','Other','Private')"))
                .collect::<Vec<_>>()
                .join(",");
            db.fixture_write(&format!("INSERT INTO blog_article_revisions(article_id,editor_id,revision,saved_at,title,content) VALUES {rows}"));
            db.fixture_write("UPDATE blog_article_revisions SET restored_from=1 WHERE article_id=1 AND revision=2");
        },
        |db| {
            assert_eq!(
                db.column("SELECT revision FROM blog_articles ORDER BY id"),
                ["43", "42"]
            );
            assert_eq!(
                db.column("SELECT COUNT(*) FROM blog_article_revisions WHERE article_id=1"),
                ["43"]
            );
        },
    );
}

fn two_replicas(
    name: &str,
    script: &str,
    setup: impl FnOnce(&db::Database),
    verify: impl FnOnce(&db::Database),
) {
    let source = source();
    let binary = build(&source, &["admin", "blog", "forum"]);
    let scratch = Scratch::new(name);
    let root = scratch.path();
    let driver = match (
        std::env::var_os("REQUIRE_MYSQL"),
        std::env::var_os("REQUIRE_POSTGRES"),
    ) {
        (Some(_), None) => "mysql",
        (None, Some(_)) => "pgsql",
        (None, None) => "sqlite",
        _ => panic!("一次只能选择一个隔离数据库"),
    };
    let db = db::Database::new(driver, root);
    let app = || {
        let mut cmd = site::command(&binary, root);
        db.configure(&mut cmd);
        cmd
    };
    for _ in 0..2 {
        assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    }
    db.fixture_write(site::ACCOUNT);
    for id in 2..=5 {
        db.fixture_write(&format!("INSERT INTO users(name,email,password) SELECT 'Member{id}','m{id}@example.test',password FROM users WHERE id=1"));
    }
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    setup(&db);
    let first = http::Server::launch(&mut app());
    let second = http::Server::launch(app().env("BLOG_PUBLIC_API", "true"));
    let mut browser = Command::new("node");
    browser
        .current_dir(source)
        .arg(script)
        .arg(format!("http://{}", first.address))
        .arg(format!("http://{}", second.address));
    assert!(run(&mut browser, 120).success());
    verify(&db);
}

#[test]
fn personal_tasks_remain_private_across_browser_and_api() {
    browser_case("admin-tasks", "tests/admin/tasks.mjs", 120);
}

#[test]
fn personal_profile_and_password_require_the_current_identity() {
    browser_case("admin-settings", "tests/admin/profile.mjs", 90);
}

#[test]
fn organization_tree_and_assignments_follow_current_parents() {
    browser_case("admin-organization", "tests/admin/organization.mjs", 120);
}

#[test]
fn account_preferences_and_activity_follow_the_signed_in_member() {
    browser_case("admin-preferences", "tests/admin/preferences.mjs", 120);
}

#[test]
fn captcha_refresh_and_login_follow_security_settings() {
    browser_case("admin-captcha", "tests/admin/captcha.mjs", 90);
}

#[test]
fn member_identifiers_are_editable_only_for_authorized_accounts() {
    let source = source();
    let binary = build(&source, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("admin-members");
    let root = scratch.path();
    let app = admin::application(&binary, root);
    let command = configured::application(root, app, |admin| {
        admin["login_fields"] = serde_json::json!(["email", "username", "phone"]);
        admin["member_fields"] = serde_json::json!(["username", "phone"]);
    });
    run_browser(root, command, "tests/admin/members.mjs", 90);
}

fn browser_case(name: &str, script: &str, timeout: u64) {
    let source = source();
    let binary = build(&source, &["admin", "blog", "forum"]);
    let scratch = Scratch::new(name);
    let root = scratch.path();
    let app = admin::application(&binary, root);
    run_browser(root, app(), script, timeout);
}

fn run_browser(root: &std::path::Path, mut app: Command, script: &str, timeout: u64) {
    let server = http::Server::launch(&mut app);
    let mut check = Command::new("node");
    check
        .current_dir(source())
        .arg(script)
        .arg(format!("http://{}", server.address))
        .arg(root.join("links.sqlite"));
    assert!(run(&mut check, timeout).success());
}
