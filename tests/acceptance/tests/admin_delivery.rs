//! 验证资源事务、已提交的业务行和独立 Worker 使用同一份任务记录。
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
mod site;

use acceptance::{Scratch, build, run, source};
use host::HostFile;
use serde_json::json;
use std::fs;

#[test]
fn resource_transaction_rolls_back_jobs_and_allows_idempotent_recovery() {
    let source = source();
    let guide =
        |lang| fs::read_to_string(source.join(format!("docs/{lang}/packages/admin.md"))).unwrap();
    let doc = guide("zh-Hans");
    let example = |s: &str| {
        s.split_once("{#durable-resource-jobs}")
            .unwrap()
            .1
            .split_once("```rust\n")
            .unwrap()
            .1
            .split_once("```")
            .unwrap()
            .0
            .to_owned()
    };
    let hook = example(&doc);
    for lang in ["en", "zh-Hant"] {
        assert_eq!(hook, example(&guide(lang)));
    }
    let article = source.join("modules/blog/src/admin/resources/articles.rs");
    let code = fs::read_to_string(&article).unwrap();
    let begin = code.find("async fn after_write(").unwrap();
    let end = code.find("fn before_validate(").unwrap();
    let replacement = hook.replace("    Ok(())", "    revisions::save(change).await");
    let _resource = HostFile::edit(
        article,
        &[
            ("Block, Change, Field", "Block, Field"),
            (&code[begin..end], &replacement),
        ],
    );
    let _provider = HostFile::edit(
        source.join("modules/blog/src/providers/mod.rs"),
        &[
            (
                "struct BlogServiceProvider;",
                r#"struct BlogServiceProvider;
struct IndexArticle;
impl openrust::contracts::queue::JobHandler for IndexArticle {
    fn handle<'a>(
        &'a self,
        _: &'a mut openrust::queue::JobContext<'_>,
        payload: &'a openrust::queue::Payload,
    ) -> openrust::queue::QueueFuture<'a, openrust::queue::QueueResult<()>> {
        Box::pin(async move {
            use openrust::{queue::QueueError, support::facades::Db, database::query::Values};
            let id = payload.data().as_i64().ok_or(QueueError::InvalidPayload)?;
            // 主键去重。模拟消费方已提交，但第一次确认没有成功。
            let inserted = Db::table("article_index").map_err(QueueError::backend)?
                .insert_or_ignore(Values::new().set("article_id", id))
                .await.map_err(QueueError::backend)?;
            if inserted == 1 {
                return Err(QueueError::execution(std::io::Error::other("模拟确认失败")));
            }
            Ok(())
        })
    }
}
"#,
            ),
            (
                "self.publishes(",
                r#"openrust::support::facades::Queue::register("articles.index", std::sync::Arc::new(IndexArticle))?;
            self.publishes("#,
            ),
        ],
    );
    let binary = build(&source, &["blog", "forum", "cms"]);
    let scratch = Scratch::new("admin-jobs");
    let driver = match (
        std::env::var_os("REQUIRE_MYSQL"),
        std::env::var_os("REQUIRE_POSTGRES"),
    ) {
        (Some(_), None) => "mysql",
        (None, Some(_)) => "pgsql",
        (None, None) => "sqlite",
        _ => panic!("一次只能选择一个隔离数据库"),
    };
    let db = db::Database::new(driver, scratch.path());
    let command = || {
        let mut cmd = site::command(&binary, scratch.path());
        db.configure(&mut cmd);
        cmd.env("APP_DISABLED_RUNNERS", "queue,schedule")
            .env("QUEUE_CONNECTION", "database");
        cmd
    };
    assert!(run(command().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    assert!(run(command().args(["artisan", "admin:user", "1"]), 30).success());
    let count = |sql: &str| db.column(sql)[0].parse::<i64>().unwrap();
    db.fixture_schema("CREATE TABLE article_index(article_id BIGINT PRIMARY KEY)");
    let server = http::Server::launch(&mut command());
    let mut user = session::Session::login(&server, "admin");
    let input = json!({"title":"Queue integration","content":"Private text"});
    // 分别在入队之后和入队时失败，两次均须回滚主表、任务与修订。
    for (table, missing) in [
        ("blog_article_revisions", "missing_revisions"),
        ("jobs", "missing_jobs"),
    ] {
        db.fixture_schema(&format!("ALTER TABLE {table} RENAME TO {missing}"));
        user.call("POST", "blog-articles", input.clone(), 500);
        db.fixture_schema(&format!("ALTER TABLE {missing} RENAME TO {table}"));
        assert_eq!(count("SELECT count(*) FROM blog_articles"), 0);
        assert_eq!(count("SELECT count(*) FROM blog_article_revisions"), 0);
        assert_eq!(count("SELECT count(*) FROM jobs WHERE queue='indexing'"), 0);
    }
    let item = user.call("POST", "blog-articles", input.clone(), 201);
    db.fixture_write("DELETE FROM admin_role_permissions WHERE role_id=(SELECT id FROM admin_roles WHERE name='administrator') AND ability='blog.article.create'");
    user.call("POST", "blog-articles", input, 403);
    let id = item["id"].as_i64().unwrap();
    assert_eq!(count("SELECT count(*) FROM blog_articles"), 1);
    assert_eq!(count("SELECT count(*) FROM blog_article_revisions"), 1);
    assert_eq!(count("SELECT count(*) FROM jobs WHERE queue='indexing'"), 1);
    assert_eq!(count("SELECT count(*) FROM article_index"), 0);
    let payload = db
        .column("SELECT payload FROM jobs WHERE queue='indexing'")
        .remove(0);
    assert!(!payload.contains("Private text"));
    drop(server);
    let worker = || {
        assert!(
            run(
                command().args([
                    "artisan",
                    "queue:work",
                    "database",
                    "--queue=indexing",
                    "--once",
                    "--tries=1",
                    "--memory=256"
                ]),
                60
            )
            .success()
        )
    };
    worker();
    assert_eq!(count("SELECT article_id FROM article_index"), id);
    assert_eq!(
        count("SELECT count(*) FROM failed_jobs WHERE queue='indexing'"),
        1
    );
    assert_eq!(count("SELECT count(*) FROM jobs WHERE queue='indexing'"), 0);
    let uuid = db
        .column("SELECT uuid FROM failed_jobs WHERE queue='indexing'")
        .remove(0);
    let failures = command()
        .args(["artisan", "queue:failed"])
        .output()
        .unwrap();
    assert!(failures.status.success());
    assert!(String::from_utf8_lossy(&failures.stdout).contains(&uuid));
    assert!(run(command().args(["artisan", "queue:retry", &uuid]), 30).success());
    assert_eq!(count("SELECT count(*) FROM jobs WHERE queue='indexing'"), 1);
    worker();
    assert_eq!(count("SELECT count(*) FROM failed_jobs"), 0);
    assert_eq!(count("SELECT count(*) FROM jobs WHERE queue='indexing'"), 0);
    assert_eq!(count("SELECT count(*) FROM article_index"), 1);
    assert_eq!(count("SELECT count(*) FROM blog_articles"), 1);
    assert_eq!(count("SELECT count(*) FROM blog_article_revisions"), 1);
}
