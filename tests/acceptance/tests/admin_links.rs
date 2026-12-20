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

#[test]
fn blog_tag_merge_is_scoped_and_atomic() {
    two_replicas(
        "blog-tag-merge",
        "tests/admin/blog_tags.mjs",
        |_| {},
        |db| {
            assert_eq!(
                db.column("SELECT status FROM blog_tags WHERE author_id=1 ORDER BY id"),
                ["disabled", "active", "active", "active"]
            );
            assert_eq!(
                db.column("SELECT revision FROM blog_articles WHERE author_id=1 ORDER BY id"),
                ["3", "2", "1", "2"]
            );
            assert_eq!(db.column("SELECT COUNT(*) FROM blog_article_revisions WHERE article_id IN (SELECT id FROM blog_articles WHERE author_id=1)"),["8"]);
            assert_eq!(db.column("SELECT COUNT(*) FROM blog_article_tag WHERE tag_id IN (SELECT id FROM blog_tags WHERE slug='dest' AND author_id=1)"),["2"]);
        },
    );
}

#[test]
fn blog_tag_merge_rolls_back_a_failed_pivot_write() {
    two_replicas(
        "tag-write-failure",
        "tests/admin/blog_tag_failure.mjs",
        |db| {
            db.fixture_write(
                "INSERT INTO blog_tags(id,author_id,name) VALUES (1,1,'Source'),(2,1,'Target')",
            );
            db.fixture_write("INSERT INTO blog_articles(id,author_id,title,content) VALUES (1,1,'First','Body'),(2,1,'Second','Body')");
            db.fixture_write("INSERT INTO blog_article_tag(article_id,tag_id) VALUES (1,1),(2,2)");
            // 此临时库额外限制一个标签只能关联一篇文章，迫使改写关联的 SQL 失败。
            db.fixture_schema("CREATE UNIQUE INDEX tag_write_failure ON blog_article_tag (tag_id)");
        },
        |db| {
            assert_eq!(
                db.column("SELECT tag_id FROM blog_article_tag ORDER BY article_id"),
                ["1", "2"]
            );
            assert_eq!(
                db.column("SELECT revision FROM blog_tags ORDER BY id"),
                ["1", "1"]
            );
            assert_eq!(
                db.column("SELECT status FROM blog_tags ORDER BY id"),
                ["active", "active"]
            );
            assert_eq!(
                db.column("SELECT revision FROM blog_articles ORDER BY id"),
                ["1", "1"]
            );
            assert_eq!(
                db.column("SELECT COUNT(*) FROM blog_article_revisions"),
                ["0"]
            );
        },
    );
}

#[test]
fn blog_subscriptions_deliver_once_and_share_read_state() {
    two_replicas(
        "blog-alerts",
        "tests/admin/blog_alerts.mjs",
        |db| {
            db.fixture_write(
                "INSERT INTO blog_articles(id,author_id,title,content) VALUES (1,1,'Draft','Body')",
            );
            db.fixture_write("INSERT INTO blog_article_revisions(article_id,editor_id,revision,saved_at,title,content,review_state,reviewed_at) VALUES (1,1,1,'1','First','Body','published','1')");
            let rows=[(1,2,None,"visible"),(2,3,Some(1),"pending"),(3,2,Some(4),"pending"),(4,1,None,"visible"),(5,3,Some(1),"pending"),(6,3,Some(1),"pending")].into_iter().map(|(id,author,parent,state)|{
                let stem=parent.map(|p|format!("{p:016x}")).unwrap_or_default();
                let ancestor=parent.map(|p|p.to_string()).unwrap_or_else(||"NULL".into());
                format!("({id},1,{author},{ancestor},'{stem}{id:016x}','{id:032x}','Secret {id}','{state}','2026-12-20T00:00:00Z')")
            }).collect::<Vec<_>>().join(",");
            db.fixture_write(&format!("INSERT INTO blog_comments(id,article_id,author_id,parent_id,thread_path,request_id,content,state,created_at) VALUES {rows}"));
            db.fixture_write("INSERT INTO notifications(id,type,notifiable_type,notifiable_id,data,created_at) VALUES ('00000000-0000-4000-8000-000000000001','other.fixture','openrust.admin',1,'{}','2026-12-20 00:00:00')");
            if database_driver() == "sqlite" {
                db.fixture_schema(r#"CREATE TRIGGER reject_delivery BEFORE INSERT ON notifications WHEN NEW.notifiable_id=2 AND NEW.data LIKE '%"comment":6%' BEGIN SELECT RAISE(ABORT,'fixture failure'); END"#);
            }
        },
        |db| {
            assert_eq!(db.column("SELECT notifiable_id FROM notifications WHERE type='blog.interaction' ORDER BY notifiable_id"),["1","1","1","2"]);
            assert_eq!(db.column("SELECT COUNT(*) FROM notifications WHERE type='blog.interaction' AND read_at IS NOT NULL"),["1"]);
            assert_eq!(
                db.column("SELECT state FROM blog_comments WHERE id=6"),
                ["pending"]
            );
        },
    );
}

#[test]
fn blog_reports_migrate_and_rollback() {
    rollback_blog_migration("2026_12_21_010015_create_blog_comment_reports");
}

#[test]
fn blog_reports_limit_access_and_moderate_once() {
    two_replicas(
        "blog-reports",
        "tests/admin/blog_reports.mjs",
        |db| {
            db.fixture_write(
                "INSERT INTO blog_articles(id,author_id,title,content) VALUES (1,1,'Draft','Body')",
            );
            db.fixture_write("INSERT INTO blog_article_revisions(article_id,editor_id,revision,saved_at,title,content,review_state,reviewed_at) VALUES (1,1,1,'1','First','Body','published','1')");
            db.fixture_write("INSERT INTO blog_comments(id,article_id,author_id,thread_path,request_id,content,state,created_at) VALUES (1,1,3,'0000000000000001','a','Root','visible','2026-12-20T00:00:00Z'),(2,1,3,'00000000000000010000000000000002','b','Child','visible','2026-12-20T00:00:00Z')");
            db.fixture_write("UPDATE blog_comments SET parent_id=1 WHERE id=2");
            if database_driver() == "sqlite" {
                db.fixture_schema("CREATE TRIGGER reject_resolution BEFORE UPDATE OF decision ON blog_comment_reports WHEN NEW.decision='Rollback' BEGIN SELECT RAISE(ABORT,'fixture failure'); END");
            }
        },
        |db| {
            assert_eq!(
                db.column("SELECT state FROM blog_comment_reports ORDER BY id"),
                ["upheld", "dismissed", "upheld"]
            );
            assert_eq!(db.column("SELECT COUNT(*) FROM blog_comment_reports WHERE reviewer_id=1 AND resolved_at IS NOT NULL"),["3"]);
            assert_eq!(
                db.column("SELECT revision FROM blog_comments WHERE id=1"),
                ["2"]
            );
            assert_eq!(
                db.column("SELECT hidden_parents FROM blog_comments WHERE id=2"),
                ["1"]
            );
        },
    );
}

#[test]
fn blog_comments_page_public_threads_without_drafts() {
    two_replicas(
        "blog-pages",
        "tests/admin/blog_thread_pages.mjs",
        |db| {
            db.fixture_write(
                "INSERT INTO blog_articles(id,author_id,title,content) VALUES (1,1,'Draft','Body')",
            );
            db.fixture_write("INSERT INTO blog_article_revisions(article_id,editor_id,revision,saved_at,title,content,review_state,reviewed_at) VALUES (1,1,1,'1','First','Body','published','1')");
            let rows=(1..=33).map(|id|{
                let state=match id{10=>"pending",20=>"hidden",_=>"visible"};
                format!("({id},1,1,'{id:016x}','{id:032x}','Message {id}','{state}','2026-12-20T00:00:00Z')")
            }).collect::<Vec<_>>().join(",");
            db.fixture_write(&format!("INSERT INTO blog_comments(id,article_id,author_id,thread_path,request_id,content,state,created_at) VALUES {rows}"));
        },
        |db| assert_eq!(db.column("SELECT COUNT(*) FROM blog_comments"), ["33"]),
    );
}

#[test]
fn blog_comments_migrate_and_rollback() {
    rollback_blog_migration("2026_12_21_010014_create_blog_comments");
}

#[test]
fn blog_comments_preserve_tree_and_check_moderation() {
    two_replicas(
        "blog-comments",
        "tests/admin/blog_comments.mjs",
        |db| {
            db.fixture_write("INSERT INTO blog_articles(id,author_id,title,content) VALUES (1,1,'Draft','Body'),(2,1,'Other','Body'),(3,1,'Hidden','Body')");
            db.fixture_write("INSERT INTO blog_article_revisions(article_id,editor_id,revision,saved_at,title,content,review_state,reviewed_at) VALUES (1,1,1,'1','First','Body','published','1'),(2,1,1,'1','Second','Body','published','1')");
        },
        |db| {
            assert_eq!(
                db.column("SELECT state FROM blog_comments ORDER BY id"),
                ["visible", "visible", "visible", "rejected"]
            );
            assert_eq!(
                db.column("SELECT COUNT(*) FROM blog_comments WHERE hidden_parents<>0"),
                ["0"]
            );
            assert_eq!(
                db.column("SELECT reason FROM blog_comments WHERE state='rejected'"),
                ["Off topic"]
            );
        },
    );
}

#[test]
fn blog_reactions_only_on_published_articles() {
    two_replicas(
        "blog-reactions",
        "tests/admin/blog_reactions.mjs",
        |db| {
            db.fixture_write("INSERT INTO blog_articles(id,author_id,title,content) VALUES (50,1,'Removable','Body')");
            db.fixture_write("INSERT INTO blog_reactions(article_id,user_id,kind) VALUES (50,1,'bookmark'),(50,2,'like')");
        },
        |db| {
            assert_eq!(db.column("SELECT COUNT(*) FROM blog_reactions"), ["2"]);
            assert_eq!(
                db.column("SELECT user_id FROM blog_reactions WHERE kind='like'"),
                ["2"]
            );
            assert_eq!(
                db.column("SELECT user_id FROM blog_reactions WHERE kind='bookmark'"),
                ["1"]
            );
        },
    );
}

#[test]
fn blog_autosave_protects_unsent_text_after_conflict() {
    two_replicas(
        "blog-autosave",
        "tests/admin/blog_autosave.mjs",
        |_| {},
        |db| {
            assert_eq!(
                db.column("SELECT title FROM blog_articles ORDER BY id"),
                ["Unsaved"]
            );
            assert_eq!(db.column("SELECT revision FROM blog_articles"), ["3"]);
            assert_eq!(
                db.column("SELECT title FROM blog_article_revisions ORDER BY revision"),
                ["Initial", "Peer", "Unsaved"]
            );
            assert_eq!(
                db.column("SELECT content FROM blog_articles"),
                ["Peer body"]
            );
        },
    );
}

fn database_driver() -> &'static str {
    match (
        std::env::var_os("REQUIRE_MYSQL"),
        std::env::var_os("REQUIRE_POSTGRES"),
    ) {
        (Some(_), None) => "mysql",
        (None, Some(_)) => "pgsql",
        (None, None) => "sqlite",
        _ => panic!("一次只能选择一个隔离数据库"),
    }
}

#[test]
fn blog_tag_details_migrate_and_rollback() {
    rollback_blog_migration("2026_12_21_010012_add_blog_tag_details");
}

#[test]
fn blog_reactions_migrate_and_rollback() {
    rollback_blog_migration("2026_12_21_010013_create_blog_reactions");
}

fn rollback_blog_migration(migration: &str) {
    let source = source();
    let binary = build(&source, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("blog-migration");
    let root = scratch.path();
    let db = db::Database::new(database_driver(), root);
    let artisan = |args: &[&str]| {
        let mut cmd = site::command(&binary, root);
        db.configure(&mut cmd);
        assert!(run(cmd.arg("artisan").args(args), 60).success());
    };
    artisan(&["migrate", "--force"]);
    db.fixture_write("INSERT INTO blog_tags(author_id,name) VALUES (1,'Example')");
    let steps=db.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{migration}')"));
    artisan(&[
        "migrate:rollback",
        "--force",
        &format!("--step={}", steps[0]),
        &format!("--path=modules/blog/database/migrations/{migration}.rs"),
    ]);
    assert_eq!(
        db.column(&format!(
            "SELECT COUNT(*) FROM migrations WHERE migration='{migration}'"
        )),
        ["0"]
    );
    assert_eq!(db.column("SELECT name FROM blog_tags"), ["Example"]);
    db.fixture_write("INSERT INTO blog_tags(author_id,name) VALUES (2,'Second')");
    for _ in 0..2 {
        artisan(&["module:migrate", "Blog", "--force"]);
    }
    assert_eq!(db.column("SELECT name FROM blog_tags WHERE status='active' AND slug IS NULL AND description IS NULL ORDER BY id"),["Example","Second"]);
    assert_eq!(
        db.column(&format!(
            "SELECT COUNT(*) FROM migrations WHERE migration='{migration}'"
        )),
        ["1"]
    );
}

#[test]
fn blog_rejects_ambiguous_links_and_limits_sitemap_pages() {
    let project = source();
    let binary = build(&project, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("blog-maps");
    let root = scratch.path();
    let db = db::Database::new("sqlite", root);
    let app = || {
        let mut cmd = site::command(&binary, root);
        db.configure(&mut cmd);
        cmd
    };
    for (key, value) in [
        ("BLOG_ALIASES", r#"{"1":7}"#),
        ("BLOG_ALIASES", r#"{"old":"https://example.test"}"#),
        ("BLOG_TRANSLATIONS", r#"[{"en":1,"fr":2},{"en":3,"de":2}]"#),
        ("BLOG_TRANSLATIONS", r#"[{"en":1,"zh_CN":2}]"#),
    ] {
        let output = app()
            .env(key, value)
            .args(["artisan", "route:list"])
            .output()
            .unwrap();
        assert!(!output.status.success());
        let msg = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            msg.to_lowercase()
                .contains(&key.to_lowercase().replace('_', ".")),
            "{msg}"
        );
    }
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    db.fixture_write("INSERT INTO blog_articles(id,author_id,title,content) WITH RECURSIVE ids(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM ids WHERE i<1001) SELECT i,1,'Private','Draft' FROM ids");
    db.fixture_write("INSERT INTO blog_article_revisions(article_id,editor_id,revision,saved_at,title,content,review_state,reviewed_at) SELECT id,1,1,'1','Article '||id,'Body','published','2026-12-20T00:00:00Z' FROM blog_articles");
    let server = http::Server::launch(&mut app());
    let mut check = Command::new("node");
    check
        .current_dir(project)
        .arg("tests/admin/blog_sitemap.mjs")
        .arg(format!("http://{}", server.address));
    assert!(run(&mut check, 60).success());
}

#[test]
fn blog_permalinks_only_reference_public_translations() {
    replicas_with_env(
        "blog-head",
        "tests/admin/blog_head.mjs",
        &[
            ("BLOG_ALIASES", r#"{"old-notes":1}"#),
            ("BLOG_TRANSLATIONS", r#"[{"en":1,"zh-Hans":2,"fr":3}]"#),
        ],
        |_| {},
        |db| {
            assert_eq!(
                db.column(
                    "SELECT COUNT(*) FROM blog_article_revisions WHERE review_state='published'"
                ),
                ["1"]
            )
        },
    );
}

fn two_replicas(
    name: &str,
    script: &str,
    setup: impl FnOnce(&db::Database),
    verify: impl FnOnce(&db::Database),
) {
    replicas_with_env(name, script, &[], setup, verify)
}

fn replicas_with_env(
    name: &str,
    script: &str,
    env: &[(&str, &str)],
    setup: impl FnOnce(&db::Database),
    verify: impl FnOnce(&db::Database),
) {
    let source = source();
    let binary = build(&source, &["admin", "blog", "forum"]);
    let scratch = Scratch::new(name);
    let root = scratch.path();
    let driver = database_driver();
    let db = db::Database::new(driver, root);
    let app = || {
        let mut cmd = site::command(&binary, root);
        cmd.envs(env.iter().copied());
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
