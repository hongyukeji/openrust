//! 登录、资源深链接和个人待办均须按当前身份及授权访问。
mod admin;
#[path = "admin/configured.rs"]
mod configured;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "admin/media.rs"]
mod media;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[cfg(feature = "admin-client")]
#[path = "admin/typescript.rs"]
mod typescript;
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
fn message_templates_keep_published_content_across_replicas() {
    two_replicas(
        "admin-message-templates",
        "tests/admin/message_templates.mjs",
        |_| {},
        |db| {
            assert_eq!(
                db.column("SELECT version FROM admin_message_versions ORDER BY version"),
                ["1", "2"]
            );
            assert_eq!(db.column("SELECT published_version FROM admin_message_templates WHERE locale='en' AND enabled=1"),["2"]);
            assert_eq!(
                db.column("SELECT COUNT(*) FROM notifications WHERE type='admin.template'"),
                ["1"]
            );
        },
    );
}

#[test]
fn announcements_migrate_and_describe_scoped_operations() {
    let binary = build(&source(), &["admin", "blog", "forum"]);
    let scratch = Scratch::new("admin-announcement-contract");
    let root = scratch.path();
    let database = db::Database::new(database_driver(), root);
    let app = || {
        let mut cmd = site::command(&binary, root);
        database.configure(&mut cmd);
        cmd.arg("artisan");
        cmd
    };
    let spec = app().arg("admin:openapi").output().unwrap();
    assert!(spec.status.success());
    let document: serde_json::Value = serde_json::from_slice(&spec.stdout).unwrap();
    let paths = &document["paths"];
    for (path, method) in [
        ("/announcements", "get"),
        ("/announcements", "post"),
        ("/announcements/departments", "get"),
        ("/announcements/{announcement}/audience", "get"),
        ("/announcements/{announcement}", "patch"),
    ] {
        assert_eq!(
            paths[path][method]["x-ability"],
            "admin.announcements.manage"
        );
    }
    for (path, method) in [
        ("/message-templates", "get"),
        ("/message-templates", "post"),
        ("/message-templates/{template}", "patch"),
        ("/message-templates/{template}/versions", "get"),
        ("/message-templates/{template}/preview", "post"),
        ("/message-templates/{template}/test", "post"),
    ] {
        assert_eq!(paths[path][method]["x-ability"], "admin.messages.manage");
    }
    let trial = &paths["/message-templates/{template}/test"]["post"];
    assert!(trial["responses"]["429"].is_object());
    for (path, method) in [
        ("/deliveries", "get"),
        ("/deliveries", "post"),
        ("/deliveries/templates", "get"),
        ("/deliveries/options/{kind}", "get"),
        ("/deliveries/test", "post"),
        ("/deliveries/preview", "post"),
        ("/deliveries/{batch}/cancel", "post"),
        ("/deliveries/{batch}/retry/{delivery}", "post"),
    ] {
        assert_eq!(paths[path][method]["x-ability"], "admin.messages.dispatch");
    }
    let feed = &paths["/me/announcements"]["get"];
    assert_eq!(feed["x-ability"], "admin.access");
    let fields = &feed["responses"]["200"]["content"]["application/json"]["schema"]["properties"]["data"]
        ["items"]["properties"];
    assert!(fields["content"].is_object());
    assert!(fields.get("recipient_count").is_none());
    assert!(run(app().args(["migrate", "--force"]), 60).success());
    database.fixture_write(site::ACCOUNT);
    for migration in [
        "2026_12_21_000034_create_admin_message_deliveries",
        "2026_12_21_000033_create_admin_message_batches",
        "2026_12_21_000032_create_admin_message_versions",
        "2026_12_21_000031_create_admin_message_templates",
        "2026_12_21_000030_create_admin_announcement_recipients",
        "2026_12_21_000029_create_admin_announcements",
    ] {
        let steps=database.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{migration}')"));
        assert_ne!(steps, ["0"]);
        assert!(
            run(
                app().args([
                    "migrate:rollback",
                    "--force",
                    &format!("--step={}", steps[0]),
                    &format!("--path=vendor/openrust-admin/database/migrations/{migration}.rs")
                ]),
                60
            )
            .success()
        );
        assert_eq!(
            database.column(&format!(
                "SELECT COUNT(*) FROM migrations WHERE migration='{migration}'"
            )),
            ["0"]
        );
    }
    for _ in 0..2 {
        assert!(run(app().args(["migrate", "--force"]), 60).success());
    }
    assert_eq!(
        database.column("SELECT COUNT(*) FROM admin_message_versions"),
        ["0"]
    );
    assert_eq!(
        database.column("SELECT COUNT(*) FROM admin_message_templates"),
        ["0"]
    );
    assert_eq!(
        database.column("SELECT COUNT(*) FROM admin_announcements"),
        ["0"]
    );
    assert_eq!(
        database.column("SELECT COUNT(*) FROM admin_announcement_recipients"),
        ["0"]
    );
    assert_eq!(
        database.column("SELECT email FROM users WHERE id=1"),
        ["admin@example.test"]
    );
}

#[test]
fn announcements_preserve_audience_and_history_across_replicas() {
    two_replicas(
        "admin-announcements",
        "tests/admin/announcements.mjs",
        |_| {},
        |db| {
            assert_eq!(
                db.column("SELECT user_id FROM admin_announcement_recipients WHERE announcement_id=1 ORDER BY user_id"),
                ["2","3","4"]
            );
            assert_eq!(
                db.column("SELECT revision FROM admin_announcements WHERE id=1 AND status='withdrawn' AND withdrawn_at>=published_at AND recipient_count=3"),
                ["4"]
            );
        },
    );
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
    live_replicas(name, script, env, setup, |db, _, _| verify(db))
}
fn live_replicas(
    name: &str,
    script: &str,
    env: &[(&str, &str)],
    setup: impl FnOnce(&db::Database),
    verify: impl FnOnce(&db::Database, &http::Server, &dyn Fn() -> Command),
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
    verify(&db, &second, &app);
}

#[test]
fn media_folders_preserve_referenced_files_across_replicas() {
    two_replicas(
        "admin-media-folders",
        "tests/admin/media_folders.mjs",
        |_| {},
        |db| {
            for table in [
                "admin_media",
                "admin_media_folders",
                "admin_media_references",
                "admin_media_cleanup",
            ] {
                assert_eq!(db.column(&format!("SELECT COUNT(*) FROM {table}")), ["0"]);
            }
        },
    );
}

#[test]
fn dictionary_order_and_history_follow_current_revision() {
    two_replicas(
        "admin-dictionaries",
        "tests/admin/dictionaries.mjs",
        |_| {},
        |db| {
            assert_eq!(
                db.column("SELECT revision FROM admin_dictionaries WHERE code='forum_kind'"),
                ["3"]
            );
        },
    );
}

#[test]
fn security_settings_preserve_access_and_reject_stale_changes() {
    browser_case("admin-security", "tests/admin/security.mjs", 120);
}

#[test]
fn website_and_brand_share_only_published_media() {
    browser_case("admin-branding", "tests/admin/branding.mjs", 120);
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

#[test]
fn blog_archives_preserve_author_media_links_and_rollback() {
    use serde_json::{Value, json};
    let source = source();
    let binary = build(&source, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("blog-archive");
    let root = scratch.path();
    let db = db::Database::new(database_driver(), root);
    let app = || {
        let mut cmd = site::command(&binary, root);
        db.configure(&mut cmd);
        cmd
    };
    let command = |args: &[&str], ok: bool| {
        let output = app().arg("artisan").args(args).output().unwrap();
        assert_eq!(
            ok,
            output.status.success(),
            "{args:?} {} {}",
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        );
    };
    command(&["migrate", "--force"], true);
    command(&["migrate", "--force"], true);
    db.fixture_write(site::ACCOUNT);
    db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Editor','editor@example.test',password FROM users WHERE id=1");

    db.fixture_write("INSERT INTO blog_categories(id,author_id,name) VALUES(1,1,'Rust')");
    db.fixture_write("INSERT INTO blog_tags(id,author_id,name) VALUES(1,1,'Topic')");
    command(&["admin:user", "1"], true);
    let first = http::Server::launch(&mut app());
    let second = http::Server::launch(&mut app());
    let mut admin = session::Session::login(&first, "admin");
    let png = media::png();
    assert_eq!(media::upload(&admin, &png, "avatar.png"), 1);
    assert_eq!(media::upload(&admin, &png, "avatar.png"), 2);
    db.fixture_write("INSERT INTO admin_media(id,user_id,name,path,mime,bytes) VALUES(3,2,'other.png','other.png','image/png',123)");
    let draft = json!({"title":"迁入稿件","summary":"Abstract","content":"Original","cover_id":1,"attachment_ids":[2],"tag_ids":[1],"category_id":1,
        "references":[{"title":"Source","kind":"web","url":"https://example.com/source"}]});
    let file = root.join("in.json");
    let item = json!({"version":1,"slug":"previous-post","author":72,"draft":draft});
    std::fs::write(&file, item.to_string()).unwrap();
    let import = ["blog:import", "in.json", "--author=1", "--from-author=72"];
    std::fs::write(root.join("invalid.json"), "{").unwrap();
    command(&["blog:import", "invalid.json", "--author=1"], false);
    std::fs::write(root.join("large.json"), vec![b' '; 2 * 1024 * 1024 + 1]).unwrap();
    command(&["blog:import", "large.json", "--author=1"], false);
    assert!(
        !app()
            .env("BLOG_ALIASES", r#"{"previous-post":5}"#)
            .arg("artisan")
            .args(import)
            .output()
            .unwrap()
            .status
            .success()
    );
    command(&["blog:import", "in.json", "--author=1"], false);
    command(
        &["blog:import", "in.json", "--author=2", "--from-author=72"],
        false,
    );
    assert_eq!(db.column("SELECT COUNT(*) FROM blog_articles"), ["0"]);
    command(&import, true);
    let ids = db.column("SELECT id FROM blog_articles WHERE author_id=1");
    assert_eq!(ids.len(), 1);
    let id = &ids[0];
    let post = format!("blog-articles/{id}");
    let record = admin.call("GET", &post, Value::Null, 200);
    for field in [
        "title",
        "content",
        "summary",
        "cover_id",
        "attachment_ids",
        "category_id",
        "tag_ids",
    ] {
        assert_eq!(record[field], draft[field], "{field} {record}");
    }
    assert_eq!(record["references"][0]["title"], "Source");
    let old = "/blog/previous-post";
    assert_eq!(first.send("GET", old, "text/html", None).status(), 404);
    let backup = ["blog:backup", id, "out.json", "--author=1"];
    command(&["blog:backup", id, "denied.json", "--author=2"], false);
    assert!(!root.join("denied.json").exists());
    command(&backup, true);
    command(&backup, false);
    let contents = std::fs::read(root.join("out.json")).unwrap();
    let copy: Value = serde_json::from_slice(&contents).unwrap();
    assert_eq!(copy["draft"], draft);
    assert_eq!(copy["slug"], "previous-post");
    assert_eq!(copy["author"], 1);
    command(&import, false);
    let mut bad = item.clone();
    bad["slug"] = json!("other");
    bad["draft"]["cover_id"] = json!(3);
    std::fs::write(&file, bad.to_string()).unwrap();
    command(&import, false);
    bad["draft"]["cover_id"] = json!(1);
    bad["draft"]["references"][0]["url"] = Value::Null;
    std::fs::write(&file, bad.to_string()).unwrap();
    command(&import, false);
    for table in [
        "blog_articles",
        "blog_references",
        "blog_article_revisions",
        "blog_article_tag",
    ] {
        assert_eq!(
            db.column(&format!("SELECT COUNT(*) FROM {table}")),
            ["1"],
            "{table}"
        );
    }
    assert_eq!(
        db.column("SELECT COUNT(*) FROM admin_media_references"),
        ["2"]
    );
    let version = json!({"versions":{(id):1}});
    admin.call("DELETE", &post, version, 200);
    command(&["blog:import", "out.json", "--author=1"], false);
    admin.call(
        "DELETE",
        &format!("{post}/force"),
        json!({"versions":{(id):2}}),
        200,
    );
    command(&["blog:import", "out.json", "--author=1"], true);
    let restored = db.column("SELECT id FROM blog_articles WHERE author_id=1");
    assert_eq!(restored.len(), 1);
    let restored = &restored[0];
    let owner = session::Session::login(&second, "admin");
    for id in [1, 2] {
        assert_eq!(media::image(&owner, &format!("media/{id}"), false), png);
    }
    assert_ne!(restored, id);
    command(&["blog:backup", restored, "again.json", "--author=1"], true);
    assert_eq!(contents, std::fs::read(root.join("again.json")).unwrap());
    let role=admin.call("POST","roles",json!({"name":"Editor","abilities":["admin.access","blog.review.view_any","blog.review.publish","blog.review.withdraw"]}),201);
    admin.call(
        "PUT",
        &format!("roles/{}/users/2", role["id"]),
        json!({}),
        204,
    );
    let mut editor = session::Session::login(&second, "editor");
    admin.call(
        "POST",
        &format!("blog-articles/{restored}/actions/submit"),
        json!({"versions":{(restored):1}}),
        200,
    );
    let reviews = editor.call("GET", "blog-reviews", Value::Null, 200);
    let review = &reviews[0];
    let rev = review["id"].to_string();
    let version = review["review_version"].as_u64().unwrap();
    editor.call(
        "POST",
        &format!("blog-reviews/{rev}/actions/publish"),
        json!({"versions":{(&rev):version}}),
        200,
    );
    for server in [&first, &second] {
        let response = server.send("GET", old, "text/html", None);
        assert_eq!(response.status(), 301);
        assert_eq!(
            response.header("location"),
            Some(format!("http://{}/blog/{restored}", server.address).as_str())
        );
    }
    editor.call(
        "POST",
        &format!("blog-reviews/{rev}/actions/withdraw"),
        json!({"versions":{(&rev):version+1}}),
        200,
    );
    assert_eq!(first.send("GET", old, "text/html", None).status(), 404);
}

#[test]
fn blog_archive_migration_rolls_back() {
    rollback_blog_migration("2026_12_21_010016_add_blog_article_legacy_slug");
}

#[test]
fn delivery_workers_keep_the_audience_and_version_and_retry_only_failures() {
    use serde_json::json;
    live_replicas(
        "admin-operations",
        "tests/admin/deliveries.mjs",
        &[
            ("QUEUE_CONNECTION", "database"),
            ("APP_DISABLED_RUNNERS", "queue,schedule"),
        ],
        |_| {},
        |db, second, app| {
            let worker = || {
                assert!(
                    run(
                        app().args([
                            "artisan",
                            "queue:work",
                            "database",
                            "--once",
                            "--tries=3",
                            "--memory=256"
                        ]),
                        60
                    )
                    .success()
                )
            };
            let messages = || {
                db.column("SELECT notifiable_id FROM notifications WHERE type='admin.template' ORDER BY notifiable_id")
            };
            let states = || {
                db.column("SELECT status FROM admin_message_deliveries ORDER BY batch_id,user_id")
            };
            assert_eq!(
                db.column("SELECT COUNT(*) FROM admin_message_batches"),
                ["2"]
            );
            assert_eq!(states(), ["cancelled", "cancelled", "queued", "queued"]);
            let payloads = db.column("SELECT payload FROM jobs");
            assert_eq!(payloads.len(), 2);
            for body in payloads {
                assert!(!body.contains("Private") && !body.contains("@example.test"))
            }
            assert_eq!(messages(), ["1"]);
            // 模拟延迟驱动按时取到已取消任务，取消状态必须优先于队列可见性。
            db.fixture_write("UPDATE jobs SET available_at=1");
            worker();
            worker();
            assert_eq!(states(), ["cancelled", "cancelled", "sent", "failed"]);
            assert_eq!(messages(), ["1", "2"]);
            assert_eq!(db.column("SELECT COUNT(*) FROM jobs"), ["0"]);
            assert_eq!(db.column("SELECT COUNT(*) FROM failed_jobs"), ["0"]);
            let mut user = session::Session::login(second, "admin");
            let rows = user.call(
                "GET",
                "deliveries?status=failed",
                serde_json::Value::Null,
                200,
            );
            let record = &rows[0];
            assert_eq!(record["reason"], "recipient");
            let path = format!("deliveries/{}/retry/{}", record["batch_id"], record["id"]);
            let sent = user.call(
                "GET",
                "deliveries?status=sent",
                serde_json::Value::Null,
                200,
            );
            let success = &sent[0];
            user.call(
                "POST",
                &format!("deliveries/{}/retry/{}", success["batch_id"], success["id"]),
                json!({"attempt":1}),
                409,
            );
            user.call("PUT", "roles/2/users/3", json!({}), 204);
            let retry = json!({"attempt":1});
            user.call("POST", &path, retry.clone(), 202);
            user.call("POST", &path, retry.clone(), 409);
            worker();
            user.call("POST", &path, json!({"attempt":2}), 409);
            assert_eq!(messages(), ["1", "2", "3"]);
            assert_eq!(states(), ["cancelled", "cancelled", "sent", "sent"]);
            assert_eq!(
                db.column("SELECT attempt FROM admin_message_deliveries ORDER BY batch_id,user_id"),
                ["1", "1", "1", "2"]
            );
            assert_eq!(db.column("SELECT COUNT(*) FROM jobs"), ["0"]);
            for data in db.column("SELECT data FROM notifications WHERE type='admin.template'") {
                let value: serde_json::Value = serde_json::from_str(&data).unwrap();
                assert_eq!(value["body"], "Hello Private");
            }
        },
    );
}

#[test]
fn queued_exports_recheck_permissions_and_projection_before_download() {
    use serde_json::{Value::Null, json};
    live_replicas(
        "admin-exports",
        "tests/admin/queued_exports.mjs",
        &[
            ("QUEUE_CONNECTION", "database"),
            ("APP_DISABLED_RUNNERS", "queue,schedule"),
        ],
        |_| {},
        |db, server, app| {
            let spec = app().args(["artisan", "admin:openapi"]).output().unwrap();
            assert!(spec.status.success());
            let document: serde_json::Value = serde_json::from_slice(&spec.stdout).unwrap();
            let paths = &document["paths"];
            let history = &paths["/transfers"]["get"];
            assert_eq!(history["x-ability"], "admin.access");
            let names = history["parameters"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v["name"].as_str().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(
                names,
                ["before", "direction", "resource", "status", "from", "until"]
            );
            for path in [
                "/blog-articles/export/queue",
                "/blog-articles/exports/{record}/retry",
                "/blog-articles/exports/{record}/cancel",
                "/blog-articles/exports/{record}/download",
            ] {
                assert_eq!(
                    paths[path]["post"]["x-required-abilities"],
                    json!(["blog.article.view_any", "blog.article.export"])
                );
            }
            assert!(paths["/forum-topics/export/queue"]["post"]["responses"]["202"].is_object());
            assert!(paths.get("/forum-topics/import/queue").is_none());
            assert_eq!(db.column("SELECT COUNT(*) FROM jobs"), ["2"]);
            let mut user = session::Session::login(server, "admin");
            let worker = || {
                assert!(
                    run(
                        app().args([
                            "artisan",
                            "queue:work",
                            "database",
                            "--stop-when-empty",
                            "--tries=1",
                            "--memory=256"
                        ]),
                        60
                    )
                    .success()
                )
            };
            let rows = user.call("GET", "transfers?resource=blog-articles", Null, 200);
            assert_eq!(rows[0]["status"], "queued", "{rows}");
            assert_eq!(
                db.column("SELECT status FROM admin_transfers ORDER BY id"),
                ["queued", "cancelled"]
            );
            let id = &rows[0]["id"];
            assert_eq!(
                user.call("GET", &format!("transfers?before={id}"), Null, 200),
                json!([])
            );
            for filter in [
                "before=0",
                "direction=invalid",
                "status=unknown",
                "from=-1",
                "until=bad",
            ] {
                user.call("GET", &format!("transfers?{filter}"), Null, 422);
            }
            let download = format!("blog-articles/exports/{id}/download");
            user.call("POST", &download, Null, 409);
            worker();
            let rows = user.call("GET", "transfers?status=completed", Null, 200);
            assert_eq!(rows.as_array().unwrap().len(), 1);
            assert_eq!(rows[0]["total"], 1);
            assert_eq!(db.column("SELECT COUNT(*) FROM jobs"), ["0"]);
            assert_eq!(rows[0]["download"], true);
            db.fixture_write("INSERT INTO admin_role_users(role_id,user_id) SELECT role_id,2 FROM admin_role_users WHERE user_id=1");
            let mut other = session::Session::login(server, "m2");
            assert_eq!(other.call("GET", "transfers", Null, 200), json!([]));
            other.call("POST", &download, Null, 404);
            other.call(
                "POST",
                &format!("blog-articles/exports/{id}/cancel"),
                json!({"attempt":1}),
                404,
            );
            other.call(
                "POST",
                &format!("blog-articles/exports/{id}/retry"),
                json!({"attempt":1}),
                404,
            );
            let url = format!("http://{}", server.address);
            assert!(
                run(
                    Command::new("node").current_dir(source()).args([
                        "tests/admin/queued_exports.mjs",
                        &url,
                        &url,
                        "download"
                    ]),
                    90
                )
                .success()
            );
            let revoke = || {
                db.fixture_write(
                    "DELETE FROM admin_role_permissions WHERE ability='blog.article.export'",
                )
            };
            let restore = || {
                db.fixture_write("INSERT INTO admin_role_permissions(role_id,ability) SELECT id,'blog.article.export' FROM admin_roles WHERE name='administrator'")
            };
            revoke();
            user.call("POST", &download, Null, 403);
            assert_eq!(
                user.call("GET", "transfers?resource=blog-articles", Null, 200),
                json!([])
            );
            restore();
            let reply = user.request("POST", &download, Null);
            assert_eq!(reply.status(), 200);
            assert!(reply.body.contains("Alpha") && !reply.body.contains("Beta"));
            db.fixture_write("UPDATE blog_articles SET title='Changed' WHERE title='Alpha'");
            assert_eq!(
                db.column("SELECT title FROM blog_articles ORDER BY id"),
                ["Changed", "Beta"]
            );
            user.call("POST", &download, Null, 409);
            let xlsx = user.call("POST", "blog-articles/export/queue?format=xlsx", Null, 202);
            let record = xlsx["id"].as_i64().unwrap();
            revoke();
            worker();
            restore();
            assert_eq!(
                db.column(&format!(
                    "SELECT status FROM admin_transfers WHERE id={record}"
                )),
                ["failed"]
            );
            let retry = format!("blog-articles/exports/{record}/retry");
            user.call("POST", &retry, json!({"attempt":1}), 202);
            user.call("POST", &retry, json!({"attempt":1}), 409);
            worker();
            let excel = format!("blog-articles/exports/{record}/download");
            assert!(
                run(
                    Command::new("node").current_dir(source()).args([
                        "tests/admin/queued_exports.mjs",
                        &url,
                        &url,
                        "xlsx"
                    ]),
                    90
                )
                .success()
            );
            db.fixture_write("UPDATE admin_transfers SET expires_at=1");
            user.call("POST", &excel, Null, 410);
            assert!(run(app().args(["artisan", "admin:transfers:prune"]), 30).success());
            assert_eq!(
                db.column("SELECT COUNT(*) FROM admin_transfers WHERE file_key IS NOT NULL"),
                ["0"]
            );
            assert_eq!(db.column("SELECT COUNT(*) FROM admin_transfers"), ["3"]);
        },
    );
}

#[test]
fn audit_links_one_session_without_credentials_or_cross_account_disclosure() {
    live_replicas(
        "admin-audit-link",
        "tests/admin/audit_link.mjs",
        &[],
        |_| {},
        |db, server, app| {
            let values =
                db.column("SELECT properties FROM activity_log WHERE event='admin.api.login'");
            assert!(values.len() >= 3);
            for row in values {
                assert!(!row.contains("admin-session-fixture"));
                assert!(!row.contains("invalid-fixture-password"));
                assert!(!row.contains("admin@example.test"));
            }
            let mut admin = session::Session::login(server, "admin");
            db.fixture_write(
                "DELETE FROM admin_role_permissions WHERE ability='admin.audit.export'",
            );
            admin.call("POST", "audit/export", serde_json::Value::Null, 403);
            admin.call("GET", "audit", serde_json::Value::Null, 200);
            let count = || {
                db.column("SELECT COUNT(*) FROM activity_log")[0]
                    .parse::<usize>()
                    .unwrap()
            };
            let before = count();
            db.fixture_write("UPDATE activity_log SET created_at='2000-01-01 00:00:00' WHERE request_id='audit-fixture-001'");
            db.fixture_write("UPDATE activity_log SET log_name='outside',created_at='2000-01-01 00:00:00' WHERE id=1");
            let prune = |days: &str| {
                run(
                    app().args(["artisan", "activitylog:clean", "admin", days, "--force"]),
                    30,
                )
                .success()
            };
            assert!(!prune("--days=0"));
            assert_eq!(count(), before);
            assert!(prune("--days=30"));
            assert_eq!(count(), before - 1);
            assert_eq!(
                db.column("SELECT COUNT(*) FROM activity_log WHERE request_id='audit-fixture-001'"),
                ["0"]
            );
            assert_eq!(
                db.column("SELECT COUNT(*) FROM activity_log WHERE log_name='outside'"),
                ["1"]
            );
        },
    );
}

#[test]
fn security_events_keep_originals_and_require_a_response_grant() {
    live_replicas(
        "admin-security-events",
        "tests/admin/audit_risks.mjs",
        &[("SESSION_DRIVER", "database")],
        |_| {},
        |db, _, _| {
            for event in ["acknowledged", "resolved"] {
                assert_eq!(db.column(&format!("SELECT COUNT(*) FROM activity_log WHERE subject_type='admin-risk' AND event='admin.api.risks.{event}' AND causer_id=1")),["1"]);
            }
        },
    );
}

#[test]
fn exception_groups_hide_secrets_and_only_resolve_current_samples() {
    live_replicas(
        "admin-exceptions",
        "tests/admin/exceptions.mjs",
        &[
            ("TELESCOPE_ENABLED", "true"),
            ("APP_DISABLED_RUNNERS", "queue,schedule"),
        ],
        |db| {
            for (index, kind, family, module, class) in [
                (1, "exception", "a", "blog", "PublishError"),
                (2, "exception", "a", "blog", "PublishError"),
                (3, "exception", "b", "forum", "ModerateError"),
                (4, "log", "c", "blog", "PublishError"),
            ] {
                let content = serde_json::json!({"class":class,"context":{"module":module,"environment":"testing","request_id":format!("request-{index}"),"password":"fixture-secret"},
                "message":"fixture-secret","file":"/fixture-secret/source.rs","line":35,
                "trace":[{"file":"/home/fixture-secret/task.rs","function":"run","args":["fixture-secret"],"line":24}],
                "line_preview":["fixture-secret"]});
                db.fixture_write(&format!("INSERT INTO telescope_entries(uuid,batch_id,family_hash,type,content,created_at) VALUES ('22222222-2222-4222-9222-{index:012}','33333333-3333-4333-9333-000000000001','{family}','{kind}','{content}','2025-01-0{index} 12:00:00')"));
            }
        },
        |db, server, app| {
            let closed = http::Server::launch(app().env("TELESCOPE_ENABLED", "false"));
            let mut client = session::Session::login(&closed, "admin");
            assert_eq!(
                client.call("GET", "audit/exceptions", serde_json::Value::Null, 200),
                serde_json::json!({"enabled":false,"items":[],"next":null})
            );
            client.call(
                "GET",
                "audit/exceptions/22222222-2222-4222-9222-000000000002/trace",
                serde_json::Value::Null,
                404,
            );
            client.call(
                "POST",
                "audit/exceptions/22222222-2222-4222-9222-000000000002/resolve",
                serde_json::json!({}),
                404,
            );
            let raw=db.column("SELECT content FROM telescope_entries WHERE uuid='22222222-2222-4222-9222-000000000002'");
            let data: serde_json::Value = serde_json::from_str(&raw[0]).unwrap();
            assert!(data["resolved_at"].is_string());
            assert_eq!(data["message"], "fixture-secret");
            db.fixture_write(
                "DELETE FROM admin_role_permissions WHERE ability='admin.exceptions.view'",
            );
            let mut admin = session::Session::login(server, "admin");
            admin.call("GET", "audit/exceptions", serde_json::Value::Null, 403);
            admin.call(
                "GET",
                "audit/exceptions/22222222-2222-4222-9222-000000000002/trace",
                serde_json::Value::Null,
                403,
            );
        },
    );
}

#[test]
fn member_sessions_end_on_the_other_replica_after_one_or_bulk_revocation() {
    live_replicas(
        "admin-member-sessions",
        "tests/admin/member_sessions.mjs",
        &[("SESSION_DRIVER", "database")],
        |_| {},
        |_, _, app| {
            let spec = app().args(["artisan", "admin:openapi"]).output().unwrap();
            assert!(spec.status.success());
            let document: serde_json::Value = serde_json::from_slice(&spec.stdout).unwrap();
            let endpoint = &document["paths"]["/roles/members/{user}/devices"];
            assert_eq!(
                endpoint["get"]["x-required-abilities"],
                serde_json::json!(["admin.users.manage", "admin.sessions.view"])
            );
            let delete = &endpoint["delete"];
            assert_eq!(
                delete["x-required-abilities"],
                serde_json::json!([
                    "admin.users.manage",
                    "admin.sessions.view",
                    "admin.sessions.revoke"
                ])
            );
            let input =
                &delete["requestBody"]["content"]["application/json"]["schema"]["properties"];
            assert_eq!(input["devices"]["maxItems"], 100);
            assert_eq!(input["devices"]["uniqueItems"], true);
            assert_eq!(input["current_password"]["writeOnly"], true);
        },
    );
}

#[test]
fn monitor_separates_empty_queues_from_worker_presence_and_audits_each_result() {
    live_replicas(
        "admin-queue-polls",
        "tests/admin/queue_monitor.mjs",
        &[
            ("QUEUE_CONNECTION", "database"),
            ("APP_DISABLED_RUNNERS", "queue,schedule"),
        ],
        |db| {
            let id = "22222222-2222-4222-9222-000000000261";
            let payload = serde_json::json!({"version":1,"uuid":id,"name":"fixture.missing","data":{"sensitive":"hidden-body"},"options":{"backoff":[],"max_tries":1}});
            db.fixture_write(&format!("INSERT INTO failed_jobs(uuid,connection,queue,payload,exception,failed_at) VALUES('{id}','database','reports','{payload}','token=hidden-secret','2026-12-01 12:00:00')"));
        },
        |db, server, app| {
            let mut admin = session::Session::login(server, "admin");
            let probe = |queue: &str| {
                assert!(
                    run(
                        app().args([
                            "artisan",
                            "queue:work",
                            "database",
                            &format!("--queue={queue}"),
                            "--stop-when-empty",
                            "--memory=256"
                        ]),
                        60
                    )
                    .success()
                );
            };
            let endpoint = "dashboard/queue";
            let empty = admin.call("GET", endpoint, serde_json::Value::Null, 200);
            assert_eq!(empty["heartbeat"]["status"], "unknown");
            assert_eq!(empty["sizes"]["pending"], 0);
            probe("reports");
            let reports = admin.call(
                "GET",
                "dashboard/queue?connection=database&queue=reports&minutes=60",
                serde_json::Value::Null,
                200,
            );
            assert_eq!(reports["heartbeat"]["status"], "recent");
            assert_eq!(reports["sizes"]["pending"], 0);
            assert_eq!(reports["trend"].as_array().unwrap().len(), 60);
            assert_eq!(
                reports["workers"][0]["queues"],
                serde_json::json!(["reports"])
            );
            let default = admin.call("GET", endpoint, serde_json::Value::Null, 200);
            assert_eq!(default["heartbeat"]["status"], "unknown");
            let name = default["queue"].as_str().unwrap();
            assert!(
                name.chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            );
            admin.call("POST", "dashboard/queue/pause", serde_json::json!({}), 204);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
                - 90;
            db.fixture_write(&format!("INSERT INTO jobs(queue,payload,attempts,available_at,created_at) VALUES('{name}','private-backlog',0,{now},{now})"));
            probe(&format!("reports,{name}"));
            let state = admin.call("GET", endpoint, serde_json::Value::Null, 200);
            assert_eq!(state["heartbeat"]["status"], "recent");
            assert_eq!(state["sizes"]["pending"], 1);
            assert!(state["sizes"]["oldest_pending_seconds"].as_u64().unwrap() >= 90);
            assert!(!state.to_string().contains("private-backlog"));
            db.fixture_write("DELETE FROM jobs WHERE payload='private-backlog'");
            admin.call("POST", "dashboard/queue/resume", serde_json::json!({}), 204);
            let resumed = admin.call("GET", endpoint, serde_json::Value::Null, 200);
            assert_eq!(resumed["paused"], false);
            assert_eq!(resumed["sizes"]["pending"], 0);
            assert!(resumed["sizes"]["oldest_pending_seconds"].is_null());
            assert_eq!(db.column("SELECT COUNT(*) FROM failed_jobs"), ["0"]);
        },
    );
}

#[test]
fn batch_progress_pages_distinguish_success_skips_and_unknown_counts() {
    live_replicas(
        "admin-batch-progress",
        "tests/admin/batch_progress.mjs",
        &[
            ("QUEUE_CONNECTION", "database"),
            ("APP_DISABLED_RUNNERS", "queue,schedule"),
        ],
        |db| {
            // 取同一创建时刻，验证只按批次游标翻页，不因并列时间遗漏数据。
            let id = |n| format!("22222222-2222-4222-9222-{n:012}");
            let mut members = Vec::new();
            let mut batches = Vec::new();
            for n in 1..=52 {
                let tracking = n != 50;
                let options = serde_json::json!({"member_tracking":tracking});
                let pending = if n == 52 { 1 } else { 2 };
                batches.push(format!(
                    "('{}','Article {n}',3,{pending},0,'[]','{options}',1770000000)",
                    id(n)
                ));
                if tracking {
                    for slot in 1..=3 {
                        let state = match (n, slot) {
                            (51, 1) => "skipped",
                            (_, 1) | (52, 2) => "succeeded",
                            _ => "pending",
                        };
                        members.push(format!(
                            "('{}','{}','{state}')",
                            id(n),
                            id(1000 + 10 * n + slot)
                        ));
                    }
                }
            }
            db.fixture_write(&format!("INSERT INTO job_batches(id,name,total_jobs,pending_jobs,failed_jobs,failed_job_ids,options,created_at) VALUES {}",batches.join(",")));
            db.fixture_write(&format!(
                "INSERT INTO job_batch_jobs(batch_id,job_id,status) VALUES {}",
                members.join(",")
            ));
        },
        |db, server, app| {
            use serde_json::Value::Null;
            assert_eq!(db.column("SELECT COUNT(*) FROM job_batches"), ["53"]);
            assert_eq!(
                db.column("SELECT COUNT(*) FROM job_batch_jobs WHERE status='succeeded'"),
                ["51"]
            );
            let mut admin = session::Session::login(server, "admin");
            let history = "transfers?resource=blog-articles&direction=import";
            let queued = admin.call("GET", history, Null, 200);
            let batch = queued[0]["batch"].as_str().unwrap();
            assert_eq!(db.column("SELECT batch_id FROM admin_transfers"), [batch]);
            assert!(
                run(
                    app().args([
                        "artisan",
                        "queue:work",
                        "database",
                        "--once",
                        "--memory=256"
                    ]),
                    60
                )
                .success()
            );
            let completed = admin.call("GET", history, Null, 200);
            assert_eq!(completed[0]["batch"], batch);
            assert_eq!(completed[0]["status"], "completed");
            assert_eq!(completed[0]["succeeded"], 1);
            let first = admin.call("GET", "dashboard/batches", Null, 200);
            let before = first["items"][49]["id"].as_str().unwrap();
            let next = admin.call(
                "GET",
                &format!("dashboard/batches?before={before}"),
                Null,
                200,
            );
            let row = [&first, &next]
                .into_iter()
                .flat_map(|page| page["items"].as_array().unwrap())
                .find(|r| r["id"] == batch)
                .unwrap();
            assert_eq!(row["progress"], 100);
            assert_eq!(row["succeeded"], 1);
            assert_eq!(
                db.column("SELECT COUNT(*) FROM blog_articles WHERE title='Batch article'"),
                ["1"]
            );
        },
    );
}

#[test]
fn queue_filters_apply_before_pagination_and_links_preserve_destination() {
    live_replicas(
        "admin-queue-filters",
        "tests/admin/queue_filters.mjs",
        &[
            ("QUEUE_CONNECTION", "database"),
            ("APP_DISABLED_RUNNERS", "queue,schedule"),
        ],
        |db| {
            let mut failures = Vec::new();
            let mut batches = Vec::new();
            for n in 1..=54 {
                let uid = format!("33333333-3333-4333-9333-{n:012}");
                let queue = if n <= 2 { "default" } else { "work" };
                let job = if n == 1 {
                    "blog.review"
                } else {
                    "forum.review"
                };
                let payload = serde_json::json!({"version":1,"uuid":uid,"name":job,"data":{"private":"private-body"},"options":{"backoff":[],"max_tries":1}});
                failures.push(format!("('{uid}','database','{queue}','{payload}','token=private-secret','2026-12-01 00:00:00')"));
                let options = if n == 1 {
                    serde_json::json!({})
                } else {
                    serde_json::json!({"connection":"database","queue":queue})
                };
                batches.push(format!(
                    "('{uid}','Batch {n}',1,1,0,'[]','{options}',1770000000)"
                ));
            }
            db.fixture_write(&format!("INSERT INTO failed_jobs(uuid,connection,queue,payload,exception,failed_at) VALUES {}",failures.join(",")));
            db.fixture_write(&format!("INSERT INTO job_batches(id,name,total_jobs,pending_jobs,failed_jobs,failed_job_ids,options,created_at) VALUES {}",batches.join(",")));
        },
        |db, _, app| {
            let spec = app().args(["artisan", "admin:openapi"]).output().unwrap();
            assert!(spec.status.success());
            let document: serde_json::Value = serde_json::from_slice(&spec.stdout).unwrap();
            for (path, filters) in [
                (
                    "/dashboard/failures",
                    &[
                        "page",
                        "connection",
                        "queue",
                        "job",
                        "failed_from",
                        "failed_before",
                    ][..],
                ),
                ("/dashboard/batches", &["before", "connection", "queue"][..]),
            ] {
                let parameters = document["paths"][path]["get"]["parameters"]
                    .as_array()
                    .unwrap();
                assert_eq!(
                    parameters
                        .iter()
                        .map(|p| p["name"].as_str().unwrap())
                        .collect::<Vec<_>>(),
                    filters
                );
            }
            assert_eq!(db.column("SELECT COUNT(*) FROM failed_jobs"), ["54"]);
            assert_eq!(db.column("SELECT COUNT(*) FROM job_batches"), ["54"]);
        },
    );
}

#[test]
fn manual_schedule_enforces_locks_and_records_the_last_result_on_both_replicas() {
    const CASE: &str =
        "manual_schedule_enforces_locks_and_records_the_last_result_on_both_replicas";
    // 数据库夹具子进程复用本次父进程编译的定制应用，避免重编时替换正在访问的制品。
    if std::env::var("DATABASE_SESSION_FIXTURE_CASE").as_deref() == Ok(CASE) {
        assert_ne!(database_driver(), "sqlite");
        let binary = acceptance::target_dir()
            .join("debug")
            .join(format!("main{}", std::env::consts::EXE_SUFFIX));
        return manual_schedule_scenario(&binary);
    }

    let original = source();
    let scratch = Scratch::new("admin-schedule");
    let host = scratch.application(&original);
    let schedule = host.join("app/console/mod.rs");
    let code = std::fs::read_to_string(&schedule).unwrap();
    let marker = "// schedule.command(\"inspire\").hourly();";
    assert_eq!(code.matches(marker).count(), 1);
    std::fs::write(&schedule,code.replace(marker,r#"    schedule.call_with_output(|_, output| Box::pin(async move {
        output.stdout.push_str("private-schedule-marker");
        if std::path::Path::new("hold").exists(){
            std::fs::write("entered", "yes")?;
            for _ in 0..200 {
                if !std::path::Path::new("hold").exists() {return Ok(())}
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            return Err(std::io::Error::other("超时等待释放").into());
        }
        Ok(())
    })).name("Rebuild index").every_minute().allow_manual_run();
    schedule.call_with_output(|_,_|Box::pin(async {Ok(())})).name("Automatic only").every_minute();
    schedule.call_with_output(|_,_|Box::pin(async {Err(std::io::Error::other("private-error-marker").into())})).name("Failure path").environments(["production"]).allow_manual_run();"#)).unwrap();
    let binary = build(&host, &["admin", "blog", "forum"]);
    manual_schedule_scenario(&binary);
    if std::env::var_os("ADMIN_SCHEDULE_MATRIX").is_some() {
        assert_eq!(database_driver(), "sqlite");
        for engine in ["mysql", "postgres"] {
            db::isolated(CASE, engine, || unreachable!());
        }
    }
}

fn manual_schedule_scenario(binary: &std::path::Path) {
    let original = source();
    let scratch = Scratch::new("admin-schedule-run");
    let root = scratch.path();
    let db = db::Database::new(database_driver(), root);
    let app = || {
        let mut cmd = site::command(binary, root);
        db.configure(&mut cmd);
        cmd.env("APP_DISABLED_RUNNERS", "queue,schedule");
        cmd
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Member2','m2@example.test',password FROM users WHERE id=1");
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    let a = http::Server::launch(&mut app());
    let b = http::Server::launch(&mut app());
    let mut browser = Command::new("node");
    browser
        .current_dir(root)
        .arg(original.join("tests/admin/manual_schedule.mjs"))
        .arg(format!("http://{}", a.address))
        .arg(format!("http://{}", b.address));
    assert!(run(&mut browser, 90).success());
    assert!(run(app().args(["artisan", "schedule:run"]), 60).success());
    let mut admin = session::Session::login(&b, "admin");
    let state = admin.call("GET", "dashboard/schedule", serde_json::Value::Null, 200);
    assert_eq!(state["heartbeat"]["status"], "recent");
    let task = state["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "Rebuild index")
        .unwrap();
    assert_eq!(task["last"]["source"], "scheduler");
    assert_eq!(task["last"]["status"], "succeeded");
    assert!(!state.to_string().contains("private-"));
    assert_eq!(
        db.column(
            "SELECT COUNT(*) FROM admin_schedule_runs WHERE source='manual' AND status='succeeded'"
        ),
        ["2"]
    );
    let key = task["id"].as_str().unwrap();
    let spec = app().args(["artisan", "admin:openapi"]).output().unwrap();
    assert!(spec.status.success());
    let document: serde_json::Value = serde_json::from_slice(&spec.stdout).unwrap();
    let paths = &document["paths"];
    assert_eq!(
        paths["/dashboard/schedule"]["get"]["x-ability"],
        "admin.schedule.view"
    );
    let manual = &paths["/dashboard/schedule/{task}/run"]["post"];
    assert_eq!(
        manual["x-required-abilities"],
        serde_json::json!(["admin.schedule.view", "admin.schedule.run"])
    );
    assert!(manual["responses"]["409"].is_object());
    assert_eq!(
        paths["/dashboard/schedule/{task}/history"]["get"]["parameters"][0]["schema"]["minimum"],
        1
    );
    db.fixture_write("UPDATE admin_schedule_runs SET ended_at=1");
    let history = admin.call(
        "GET",
        &format!("dashboard/schedule/{key}/history"),
        serde_json::Value::Null,
        200,
    );
    assert_eq!(history, serde_json::json!([]));
    let expired = admin.call("GET", "dashboard/schedule", serde_json::Value::Null, 200);
    assert!(
        expired["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v["last"].is_null())
    );
}

#[test]
fn cache_invalidation_respects_registered_scopes_and_application_prefixes() {
    use sha2::{Digest, Sha256};
    let original = source();
    let binary = build(&original, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("admin-cache");
    let root = scratch.path();
    let driver = database_driver();
    let db = db::Database::new(driver, root);
    let app = || {
        let mut cmd = site::command(&binary, root);
        db.configure(&mut cmd);
        cmd.env("APP_DISABLED_RUNNERS", "queue,schedule")
            .env("CACHE_STORE", "database")
            .env("CACHE_PREFIX", "site-")
            .env("APP_VERSION", "1.0.0+fixture")
            .env("ADMIN_PRIVATE_TEST", "private-config");
        cmd
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Member2','m2@example.test',password FROM users WHERE id=1");
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    let column = if driver == "mysql" {
        "`key`"
    } else {
        "\"key\""
    };
    let digest = |key: &str| hex::encode(Sha256::digest(key.as_bytes()));
    let keys = [
        "site-blog:private-list",
        "site-blog:private-list:2",
        "other-blog:private-list",
    ];
    for key in keys {
        db.fixture_write(&format!(r#"INSERT INTO cache ({column},value,expiration) VALUES ('{}','{{"Json":"private-value"}}',4102444800000)"#,digest(key)));
    }
    db.fixture_write(&format!("INSERT INTO cache_locks ({column},owner,expiration) VALUES ('{}','private-owner',4102444800000)",digest("site-blog:private-refresh")));
    let count = |key: &str| {
        db.column(&format!(
            "SELECT COUNT(*) FROM cache WHERE {column}='{}'",
            digest(key)
        ))
    };
    let a = http::Server::launch(
        app()
            .env("APP_VERSION", "https://private-id:secret@invalid.test")
            .env("APP_ENV", "custom-private"),
    );
    let mut admin = session::Session::login(&a, "admin");
    let report = admin.call("GET", "dashboard/system", serde_json::Value::Null, 200);
    assert_eq!(report["environment"], "custom");
    assert_eq!(report["application_version"], serde_json::Value::Null);
    assert!(!report.to_string().contains("private"));
    let read = admin.call("GET", "dashboard/cache", serde_json::Value::Null, 200);
    assert_eq!(read["scopes"], serde_json::json!([]));
    assert_eq!(read["configuration_cached"], false);
    drop(a);
    let mut invalid = configured::application(root, app, |admin| {
        admin["cache_scopes"] = serde_json::json!({"front-page":"blog:private-list"});
        admin["cache_locks"] = serde_json::json!({"job":"blog:private-list"});
    });
    let conflicting = http::Server::launch(&mut invalid);
    let mut admin = session::Session::login(&conflicting, "admin");
    admin.call(
        "POST",
        "dashboard/cache/front-page/invalidate",
        serde_json::json!({}),
        503,
    );
    assert_eq!(count(keys[0]), ["1"]);
    drop(conflicting);
    std::fs::remove_file(root.join("storage/framework/config.json")).unwrap();
    let server = || {
        let mut configured = configured::application(root, app, |admin| {
            admin["cache_locks"] = serde_json::json!({"refresh-blog":"blog:private-refresh","refresh-feed":"blog:private-feed"});
            admin["cache_scopes"] = serde_json::json!({"front-page":"blog:private-list"});
        });
        http::Server::launch(&mut configured)
    };
    let a = server();
    std::fs::remove_file(root.join("storage/framework/config.json")).unwrap();
    let b = server();
    let mut browser = Command::new("node");
    browser
        .current_dir(&original)
        .arg("tests/admin/cache_scopes.mjs")
        .arg(format!("http://{}", a.address))
        .arg(format!("http://{}", b.address));
    assert!(run(&mut browser, 90).success());
    assert_eq!(db.column("SELECT COUNT(*) FROM cache_locks WHERE owner='private-owner' AND expiration=4102444800000"),["1"]);
    assert_eq!(count(keys[0]), ["0"]);
    for key in &keys[1..] {
        assert_eq!(count(key), ["1"]);
    }
    let logs=db.column("SELECT properties FROM activity_log WHERE event='admin.api.cache.invalidate' AND causer_id=1");
    assert!(
        logs.iter()
            .any(|row| row.contains("front-page") && row.contains("invalidated"))
    );
    assert!(logs.iter().all(|row| !row.contains("private-")));
    let spec = app().args(["artisan", "admin:openapi"]).output().unwrap();
    assert!(spec.status.success());
    let document: serde_json::Value = serde_json::from_slice(&spec.stdout).unwrap();
    assert_eq!(
        document["paths"]["/dashboard/cache/{scope}/invalidate"]["post"]["x-required-abilities"],
        serde_json::json!(["admin.system.view", "admin.cache.invalidate"])
    );
}

#[test]
fn service_probes_distinguish_failed_and_unconfigured_queues() {
    let original = source();
    let binary = build(&original, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("admin-health");
    let root = scratch.path();
    let db = db::Database::new(database_driver(), root);
    let app = || {
        let mut cmd = site::command(&binary, root);
        db.configure(&mut cmd);
        cmd.env("APP_DISABLED_RUNNERS", "queue,schedule");
        cmd
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Member2','m2@example.test',password FROM users WHERE id=1");
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    let spec = app().args(["artisan", "admin:openapi"]).output().unwrap();
    assert!(spec.status.success());
    let document: serde_json::Value = serde_json::from_slice(&spec.stdout).unwrap();
    for name in ["system", "routes", "packages"] {
        assert_eq!(
            document["paths"][format!("/dashboard/{name}")]["get"]["x-ability"],
            format!("admin.{name}.view")
        );
    }
    let sync = http::Server::launch(&mut app());
    let mut admin = session::Session::login(&sync, "admin");
    let state = admin.call("GET", "dashboard/system", serde_json::Value::Null, 200);
    assert_eq!(state["health"]["queue"]["status"], "unconfigured");
    drop(sync);
    let online = http::Server::launch(app().env("QUEUE_CONNECTION", "database"));
    let unavailable = http::Server::launch(
        app()
            .env("QUEUE_CONNECTION", "database")
            .env("DB_QUEUE_TABLE", "private_missing_queue"),
    );
    let mut browser = Command::new("node");
    browser
        .current_dir(&original)
        .arg("tests/admin/health.mjs")
        .arg(format!("http://{}", online.address))
        .arg(format!("http://{}", unavailable.address));
    assert!(run(&mut browser, 90).success());
}

#[test]
fn registered_schema_is_local_read_only_and_reports_foreign_keys() {
    use serde_json::{Value::Null, json};
    let original = source();
    let binary = build(&original, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("admin-schema");
    let root = scratch.path();
    let db = db::Database::new(database_driver(), root);
    let app = || {
        let mut cmd = site::command(&binary, root);
        db.configure(&mut cmd);
        cmd.env("APP_DISABLED_RUNNERS", "queue,schedule")
            .env("APP_ENV", "local");
        cmd
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Member2','m2@example.test',password FROM users WHERE id=1");
    db.fixture_write("INSERT INTO blog_articles(id,author_id,title,content,revision) VALUES (1,1,'Private draft','private-contents',42)");
    db.article_reference(true);
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    let spec = app().args(["artisan", "admin:openapi"]).output().unwrap();
    assert!(spec.status.success());
    let doc: serde_json::Value = serde_json::from_slice(&spec.stdout).unwrap();
    for path in ["/dashboard/schema", "/dashboard/schema/{entry}"] {
        assert_eq!(doc["paths"][path]["get"]["x-ability"], "admin.schema.view");
    }
    let deployed = http::Server::launch(app().env("APP_ENV", "production"));
    let mut admin = session::Session::login(&deployed, "admin");
    admin.call("GET", "dashboard/schema", Null, 404);
    admin.call("GET", "dashboard/schema/articles", Null, 404);
    admin.call(
        "POST",
        "dashboard/generator",
        json!({"model":"Article"}),
        404,
    );
    drop(deployed);
    let live = http::Server::launch(&mut app());
    let mut admin = session::Session::login(&live, "admin");
    assert_eq!(admin.call("GET", "dashboard/schema", Null, 200), json!([]));
    admin.call("GET", "dashboard/schema/blog", Null, 404);
    drop(live);
    let register = |entries| {
        let mut command =
            configured::application(root, app, |admin| admin["schema_tables"] = entries);
        let live = http::Server::launch(&mut command);
        std::fs::remove_file(root.join("storage/framework/config.json")).unwrap();
        live
    };
    let invalid = register(json!({"bad":{"table":"users; SELECT 1"}}));
    session::Session::login(&invalid, "admin").call("GET", "dashboard/schema", Null, 503);
    drop(invalid);
    let private = register(json!({"links":{"table":"external_links"}}));
    let response =
        session::Session::login(&private, "admin").call("GET", "dashboard/schema/links", Null, 200);
    assert!(response["foreign_keys"][0]["target"].is_null());
    assert!(response["foreign_keys"][0]["name"].is_null());
    drop(private);
    let entries = json!({
        "blog":{"table":"blog_articles","model":"Article","module":"Blog"},
        "links":{"table":"external_links"},
        "pivot":{"table":"blog_article_tag","connection":database_driver()},
        "absent":{"table":"missing_table"}
    });
    let a = register(entries.clone());
    let b = register(entries);
    let mut admin = session::Session::login(&a, "admin");
    let tables = admin.call("GET", "dashboard/schema", Null, 200);
    assert_eq!(tables.as_array().unwrap().len(), 4);
    admin.call("GET", "dashboard/schema/users", Null, 404);
    admin.call("GET", "dashboard/schema/absent", Null, 404);
    admin.call("GET", "dashboard/schema/blog?table=users", Null, 422);
    let links = admin.call("GET", "dashboard/schema/links", Null, 200);
    assert_eq!(
        links["foreign_keys"][0]["target"],
        json!({"table":"blog_articles","columns":["id"]})
    );
    let pivot = admin.call("GET", "dashboard/schema/pivot", Null, 200);
    assert_eq!(pivot["connection"], database_driver());
    assert!(
        pivot["indexes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["unique"] == true && i["columns"] == json!(["article_id", "tag_id"]))
    );
    let detail = admin.call("GET", "dashboard/schema/blog", Null, 200);
    assert!(!detail.to_string().contains("private-contents"));
    assert!(
        detail["columns"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["name"] == "revision"
                && c["default"].as_str().is_some_and(|v| v.contains('1')))
    );
    let mut browser = Command::new("node");
    browser
        .current_dir(&original)
        .arg("tests/admin/schema.mjs")
        .arg(format!("http://{}", a.address))
        .arg(format!("http://{}", b.address));
    assert!(run(&mut browser, 120).success());
    assert_eq!(
        db.column("SELECT revision FROM blog_articles WHERE id=1"),
        ["42"]
    );
}

#[test]
fn route_metadata_and_api_documentation_follow_developer_permissions() {
    use serde_json::{Value, Value::Null};
    let original = source();
    let binary = build(&original, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("admin-developer");
    let root = scratch.path();
    let db = db::Database::new(database_driver(), root);
    let app = || {
        let mut cmd = site::command(&binary, root);
        db.configure(&mut cmd);
        cmd.env("APP_DISABLED_RUNNERS", "queue,schedule");
        cmd
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Member2','m2@example.test',password FROM users WHERE id=1");
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    let deployed = http::Server::launch(app().env("APP_ENV", "production"));
    let mut admin = session::Session::login(&deployed, "admin");
    admin.call("GET", "dashboard/api-docs", Null, 404);
    admin.call("GET", "dashboard/api-console", Null, 404);
    let routes = admin.call("GET", "dashboard/routes", Null, 200);
    assert!(
        routes
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r.get("middleware").is_none()
                && r.get("handler").is_none()
                && r.get("name").is_none())
    );
    drop(deployed);
    let primary = http::Server::launch(app().env("APP_ENV", "local"));
    let secondary = http::Server::launch(app().env("APP_ENV", "local"));
    let mut admin = session::Session::login(&primary, "admin");
    let routes = admin.call("GET", "dashboard/routes", Null, 200);
    let entry = routes
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "admin.api.routes")
        .unwrap();
    assert!(entry["middleware"].is_array());
    assert!(!entry.to_string().contains("::"));
    let cli = app()
        .env("APP_ENV", "local")
        .args(["artisan", "admin:openapi"])
        .output()
        .unwrap();
    assert!(cli.status.success());
    let exported: Value = serde_json::from_slice(&cli.stdout).unwrap();
    let doc = admin.call("GET", "dashboard/api-docs", Null, 200);
    for key in [
        "/dashboard/schema",
        "/dashboard/routes",
        "/dashboard/api-docs",
        "/dashboard/api-console",
        "/dashboard/system",
    ] {
        assert_eq!(doc["paths"][key]["get"], exported["paths"][key]["get"]);
        assert!(doc["paths"][key]["get"]["responses"]["403"].is_object());
    }
    #[cfg(feature = "admin-client")]
    {
        let client = std::path::PathBuf::from(std::env::var_os("ADMIN_CLIENT_DIR").unwrap());
        typescript::verify(
            &client,
            primary.address.port(),
            &serde_json::to_vec(&doc).unwrap(),
            r#"import type { paths } from './schema.js'
const key: keyof paths = '/dashboard/routes'
const forbidden: keyof paths['/dashboard/routes']['get']['responses'] = 403
if (!key || !forbidden) throw Error('Missing route contract')
"#,
            &[],
        );
    }
    let mut browser = Command::new("node");
    browser
        .current_dir(&original)
        .arg("tests/admin/developer.mjs")
        .arg(format!("http://{}", primary.address))
        .arg(format!("http://{}", secondary.address));
    assert!(run(&mut browser, 120).success());
}

#[test]
fn package_catalog_matches_artisan_and_does_not_activate_features() {
    use serde_json::{Value, Value::Null};
    let original = source();
    let binary = build(&original, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("admin-package-catalog");
    let root = scratch.path();
    let db = db::Database::new(database_driver(), root);
    let app = || {
        let mut cmd = site::command(&binary, root);
        db.configure(&mut cmd);
        // 邮件夹具的 ADMIN_MAILER 会在 Provider 中创建 admin 配置组。
        cmd.env_remove("ADMIN_MAILER")
            .env("APP_DISABLED_RUNNERS", "queue,schedule");
        cmd
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Member2','m2@example.test',password FROM users WHERE id=1");
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    let primary = http::Server::launch(&mut app());
    let secondary = http::Server::launch(&mut app());
    let mut admin = session::Session::login(&primary, "admin");
    let endpoint = "dashboard/extensions";
    let compiled = admin.call("GET", endpoint, Null, 200);
    let entries = compiled.as_array().unwrap();
    assert!(
        entries
            .iter()
            .all(|v| v["selected"].is_null() && v["requires"].is_null())
    );
    let manifest = root.join("Cargo.toml");
    std::fs::write(&manifest, "[invalid manifest").unwrap();
    admin.call("GET", endpoint, Null, 503);
    let pristine = std::fs::read_to_string(original.join("Cargo.toml")).unwrap();
    std::fs::write(&manifest, &pristine).unwrap();
    let cli = |command: &str| {
        let output = app()
            .args(["artisan", command, "--dry-run", "--no-interaction"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    cli("install:cms");
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), pristine);
    let planned = pristine.replacen("[features]", "[features]\ndefault = [\"blog\", \"cms\"]", 1);
    std::fs::write(&manifest, &planned).unwrap();
    cli("uninstall:cms");
    let list = app().args(["artisan", "install:list"]).output().unwrap();
    assert!(list.status.success());
    let text = String::from_utf8(list.stdout).unwrap();
    let snapshot = admin.call("GET", endpoint, Null, 200);
    let rows = snapshot.as_array().unwrap();
    assert_eq!(rows.len(), entries.len());
    for row in rows {
        let id = row["name"].as_str().unwrap();
        let status = match (
            row["selected"].as_bool().unwrap(),
            row["compiled"].as_bool().unwrap(),
        ) {
            (true, true) => "已启用，当前二进制已编译",
            (true, false) => "已启用，待重编译",
            (false, true) => "未在默认特性启用，当前二进制仍包含",
            (false, false) => "未启用",
        };
        assert!(text.contains(&format!("{id}: {status}")), "{id}");
    }
    let entry = |name: &str| -> &Value { rows.iter().find(|r| r["name"] == name).unwrap() };
    assert_eq!(entry("blog")["selected"], true);
    assert_eq!(entry("blog")["compiled"], true);
    assert_eq!(entry("cms")["compiled"], false);
    assert_eq!(entry("cms")["selected"], true);
    assert_eq!(entry("forum")["selected"], false);
    assert_eq!(entry("forum")["compiled"], true);
    assert!(
        entry("blog")["requires"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("admin-api"))
    );
    // 包自带可发布的配置，只有宿主加载配置组后才应显示。
    assert!(entry("admin")["configuration"].is_null());
    let mut cached = configured::application(root, app, |admin| {
        admin["title"] = serde_json::json!("do-not-disclose");
    });
    let custom = http::Server::launch(&mut cached);
    let configured = session::Session::login(&custom, "admin").call("GET", endpoint, Null, 200);
    assert!(
        configured
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "admin" && row["configuration"] == "admin")
    );
    assert!(!configured.to_string().contains("do-not-disclose"));
    drop(custom);
    std::fs::remove_file(root.join("storage/framework/config.json")).unwrap();
    let mut browser = Command::new("node");
    browser
        .current_dir(&original)
        .arg("tests/admin/package_catalog.mjs")
        .arg(format!("http://{}", primary.address))
        .arg(format!("http://{}", secondary.address));
    assert!(run(&mut browser, 90).success());
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), planned);
}
