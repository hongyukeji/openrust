//! 三库真实宿主、外部字段、停用及重新装配。仅在独占源码内注入宿主实现。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "admin/host.rs"]
mod host;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "admin/modes.rs"]
pub mod modes;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;
use acceptance::{Scratch, build, run, source};
use host::HostFile;
use modes::Host;
use serde_json::{Value, json};
use session::Session;
use std::{env, path::Path, process::Command};

const FEATURES: &[&str] = &["admin", "cms"];
#[test]
fn custom_fields() {
    const CASE: &str = "custom_fields";
    if env::var("DATABASE_SESSION_FIXTURE_CASE").as_deref() == Ok(CASE) {
        let bin = acceptance::target_dir()
            .join("debug")
            .join(format!("main{}", env::consts::EXE_SUFFIX));
        let driver = match (
            env::var("REQUIRE_MYSQL").as_deref(),
            env::var("REQUIRE_POSTGRES").as_deref(),
        ) {
            (Ok("1"), Err(_)) => "mysql",
            (Err(_), Ok("1")) => "pgsql",
            _ => panic!("需要单一隔离数据库"),
        };
        return verify(driver, &bin);
    }
    let src = source();
    let path = src.join("app/providers/app_service_provider.rs");
    let provider = std::fs::read_to_string(&path).unwrap();
    let boot = provider
        .split_once("    fn boot(")
        .unwrap()
        .1
        .rsplit_once("\n}")
        .unwrap()
        .0;
    let docs = std::fs::read_to_string(src.join("docs/en/packages/cms.md")).unwrap();
    let sample = docs
        .split_once("{#custom-fields}")
        .unwrap()
        .1
        .split_once("```rust\n")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0;
    let blocks = docs
        .split_once("{#blocks}")
        .unwrap()
        .1
        .split_once("```rust\n")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0;
    for lang in ["zh-Hans", "zh-Hant"] {
        let translation =
            std::fs::read_to_string(src.join(format!("docs/{lang}/packages/cms.md"))).unwrap();
        assert!(
            translation.contains(sample) && translation.contains(blocks),
            "{lang}"
        );
    }
    let wrapper = format!(
        r#"
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {{
        Box::pin(async move {{
            struct Editorial;
            impl ServiceProvider for Editorial {{ {sample} }}
            struct Blocks;
            impl ServiceProvider for Blocks {{ {blocks} }}
            if std::env::var_os("TEST_EDITORIAL_BLOCKS").is_some() {{
                Blocks.boot(app).await?;
            }}
            if std::env::var_os("TEST_EDITORIAL").is_some() {{
                Editorial.boot(app).await?;
            }}
            Ok(())
        }})
    }}"#
    );
    let listener = r#"
// 外部消费者以内容和修订作为业务幂等键。实际部署用自己的业务表。
#[openrust::event::listener(queued, connection = "database", queue = "cms-index", tries = 3)]
async fn index_revision(
    event: openrust::event::Event<module_cms::extensions::RevisionSaved>,
) -> openrust::Result<()> {
    use openrust::{database::query::Values, support::facades::Db};
    let inserted = Db::table("cms_test_receipts")?.insert_or_ignore(
        Values::new().set("entry_id", event.entry_id).set("revision", event.revision)
    ).await?;
    if inserted == 1 && std::env::var_os("TEST_PAUSE_ACK").is_some() {
        std::future::pending::<()>().await;
    }
    Ok(())
}

"#;
    let bin = {
        let _listener = HostFile::edit(
            src.join("app/mod.rs"),
            &[(
                "pub(crate) mod http;",
                &format!("pub(crate) mod http;\n{listener}"),
            )],
        );
        let _custom = HostFile::edit(path, &[(&format!("    fn boot({boot}"), &wrapper)]);
        build(&src, FEATURES)
    };
    verify("sqlite", &bin);
    for engine in ["mysql", "postgres"] {
        db::isolated(CASE, engine, || unreachable!());
    }
}
fn verify(driver: &'static str, bin: &Path) {
    let src = source();
    let tmp = Scratch::new("cms-extension");
    let mut host = Host::new(tmp.path().join("site"), driver);
    host.database_queue = true;
    host.check(bin, FEATURES, &json!({}));
    host.db.fixture_schema("CREATE TABLE cms_test_receipts(entry_id BIGINT NOT NULL, revision BIGINT NOT NULL, PRIMARY KEY(entry_id,revision))");
    host.db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Review','review@example.test',password FROM users WHERE id=1");
    host.artisan(bin, &["admin:user", "2"]);
    let launch = |enabled| {
        let mut cmd = host.command(bin);
        cmd.env("CMS_PUBLIC_API", "true")
            .env_remove("TEST_EDITORIAL");
        if enabled {
            cmd.env("TEST_EDITORIAL", "1");
        }
        http::Server::launch(&mut cmd)
    };
    let a = launch(true);
    let b = launch(true);
    let mut browser = Command::new("node");
    browser
        .current_dir(src)
        .arg("tests/admin/cms_fields.mjs")
        .arg(format!("http://{}", a.address))
        .arg(format!("http://{}", b.address));
    assert!(run(&mut browser, 90).success());
    let mut author = Session::login(&a, "admin");
    let mut reviewer = Session::login(&b, "review");
    let model = author.call("GET", "cms-models", Value::Null, 200)[0]["id"]
        .as_i64()
        .unwrap();
    let draft = |code: &str| json!({"title":"Story","content":"Body","model_id":model,"attributes":[{"handle":"serial","field_value":code}]});
    author.call("POST", "cms-entries", draft("invalid"), 422);
    assert!(host.db.column("SELECT id FROM cms_entries").is_empty());
    let id = author.call("POST", "cms-entries", draft("123456"), 201)["id"]
        .as_i64()
        .unwrap();
    let read = |server: &http::Server, status| {
        let reply = server.send(
            "GET",
            &format!("/api/v1/cms/entries/{id}"),
            "application/json",
            None,
        );
        assert_eq!(reply.status(), status);
        assert!(!reply.body.contains("123456"));
        serde_json::from_str::<Value>(&reply.body).unwrap()["data"].clone()
    };
    read(&b, 404);
    author.call(
        "POST",
        &format!("cms-entries/{id}/actions/submit"),
        json!({"versions":{id.to_string():1}}),
        200,
    );
    let rid = reviewer.call("GET", "cms-reviews", Value::Null, 200)[0]["id"]
        .as_i64()
        .unwrap();
    let approve = format!("cms-reviews/{rid}/actions/publish");
    let versions = json!({"versions":{rid.to_string():1}});
    author.call("POST", &approve, versions.clone(), 404);
    reviewer.call("POST", &approve, versions, 200);
    let published = read(&a, 200);
    assert_eq!(published["fields"], json!({"serial":"****56"}));
    drop((a, b));
    workers(&host, bin, id);
    let off = launch(false);
    assert!(read(&off, 200).get("fields").is_none());
    let mut owner = Session::login(&off, "admin");
    owner.call("POST", "cms-entries", draft("654321"), 422);
    assert_eq!(
        owner.call("GET", &format!("cms-entries/{id}"), Value::Null, 200)["attributes"][0]["field_value"],
        "123456"
    );
    host.artisan(bin, &["module:migrate", "Cms", "--force"]);
    assert_eq!(read(&launch(true), 200), published);
    block_projection(&host, bin);
    println!("{driver} approved field and localized block projections, disable and reinstall PASS");
}

fn workers(host: &Host, bin: &Path, id: i64) {
    use std::time::{Duration, Instant};
    let jobs = || {
        host.db
            .column("SELECT payload FROM jobs WHERE queue='cms-index'")
    };
    let receipts = || {
        host.db.column(&format!(
            "SELECT revision FROM cms_test_receipts WHERE entry_id={id} ORDER BY revision"
        ))
    };
    let pending = jobs();
    assert_eq!(pending.len(), 2, "草稿与送审各触发一条任务");
    assert!(
        pending
            .iter()
            .all(|payload| !payload.contains("123456") && !payload.contains("****56"))
    );
    assert!(receipts().is_empty());
    let worker = || {
        let mut cmd = host.command(bin);
        cmd.args([
            "artisan",
            "queue:work",
            "database",
            "--queue=cms-index",
            "--once",
            "--sleep=0",
            "--tries=3",
            "--memory=256",
        ]);
        cmd
    };
    let mut lost = worker().env("TEST_PAUSE_ACK", "1").spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(25);
    while receipts().is_empty() && Instant::now() < deadline {
        if lost.try_wait().unwrap().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    let _ = lost.kill();
    let _ = lost.wait();
    assert_eq!(receipts(), ["1"]);
    assert_eq!(jobs().len(), 2);
    // 仅让临时数据库里这条已领取任务的租约过期，保留请求身份。
    host.db.fixture_write(
        "UPDATE jobs SET reserved_at=1 WHERE queue='cms-index' AND reserved_at IS NOT NULL",
    );
    std::thread::scope(|scope| {
        let a = scope.spawn(|| run(&mut worker(), 60));
        let b = scope.spawn(|| run(&mut worker(), 60));
        assert!(a.join().unwrap().success() && b.join().unwrap().success());
    });
    assert_eq!(receipts(), ["1", "2"]);
    assert!(jobs().is_empty());
    assert!(
        host.db
            .column("SELECT id FROM failed_jobs WHERE queue='cms-index'")
            .is_empty()
    );
    println!("Worker recovery and revision identity PASS");
}

fn block_projection(host: &Host, bin: &Path) {
    let launch = |enabled| {
        let mut cmd = host.command(bin);
        cmd.env("CMS_WEB", "true")
            .env("CMS_PUBLIC_API", "true")
            .env("QUEUE_CONNECTION", "sync")
            .env_remove("TEST_EDITORIAL")
            .env_remove("TEST_EDITORIAL_BLOCKS");
        if enabled {
            cmd.env("TEST_EDITORIAL_BLOCKS", "1");
        }
        http::Server::launch(&mut cmd)
    };
    let a = launch(true);
    let b = launch(true);
    let mut author = Session::login(&a, "admin");
    let mut reviewer = Session::login(&b, "review");
    let model = author.call(
        "POST",
        "cms-models",
        json!({"title":"Membership","handle":"fixture_membership"}),
        201,
    )["id"]
        .as_i64()
        .unwrap();
    let page = |locale: &str, slug: &str, title: &str, input: &str| {
        json!({
            "model_id":model, "page_slug":slug, "content_locale":locale,
            "title":title, "content":title,
            "page_blocks":[{"block_kind":"badge","block_input":input}]
        })
    };
    let draft = page("en", "fixture-tier", "Fixture tier", "private-42");
    let mut invalid = draft.clone();
    invalid["content_locale"] = json!("es");
    author.call("POST", "cms-entries", invalid, 422);
    author.call(
        "POST",
        "cms-entries",
        page("en", "fixture-invalid", "Invalid", "unknown"),
        422,
    );
    assert!(
        host.db
            .column("SELECT id FROM cms_entries WHERE page_slug LIKE 'fixture-%'")
            .is_empty()
    );
    let mut seed = None;
    let mut pages = Vec::new();
    for (locale, slug, title) in [
        ("en", "fixture-tier", "Fixture tier"),
        ("zh-Hans", "fixture-tier-hans", "中文会员"),
        ("zh-Hant", "fixture-tier-hant", "中文會員"),
    ] {
        let mut data = page(locale, slug, title, "private-42");
        if let Some(source) = seed {
            data["translation_of"] = json!(source);
        }
        let id = author.call("POST", "cms-entries", data, 201)["id"]
            .as_i64()
            .unwrap();
        seed.get_or_insert(id);
        author.call(
            "POST",
            &format!("cms-entries/{id}/actions/submit"),
            json!({"versions":{id.to_string():1}}),
            200,
        );
        let pending = reviewer.call(
            "GET",
            "cms-reviews?filter[review_state]=pending",
            Value::Null,
            200,
        );
        let [review] = pending.as_array().unwrap().as_slice() else {
            panic!("只应存在刚送审的修订: {pending}");
        };
        assert_eq!(review["entry_id"], id);
        let rid = review["id"].as_i64().unwrap();
        let endpoint = format!("cms-reviews/{rid}/actions/publish");
        let versions = json!({"versions":{rid.to_string():1}});
        author.call("POST", &endpoint, versions.clone(), 404);
        reviewer.call("POST", &endpoint, versions, 200);
        pages.push((id, slug, title));
    }
    let check = |node: &http::Server, active: bool| {
        for (id, slug, title) in &pages {
            let html = node.send("GET", &format!("/cms/pages/{slug}"), "text/html", None);
            assert_eq!(html.status(), 200, "{slug}");
            assert!(html.body.contains(title));
            assert_eq!(html.body.contains("Gold tier"), active);
            assert!(!html.body.contains("private-42"));
            let api = node.send(
                "GET",
                &format!("/api/v1/cms/entries/{id}"),
                "application/json",
                None,
            );
            assert_eq!(api.status(), 200);
            assert!(!api.body.contains("private-42"));
            let response = serde_json::from_str::<Value>(&api.body).unwrap();
            let data = &response["data"];
            assert_eq!(data["translations"].as_array().unwrap().len(), 3);
            if active {
                assert_eq!(data["blocks"], json!([{"kind":"badge","text":"Gold tier"}]));
            } else {
                assert!(data.get("blocks").is_none());
            }
        }
    };
    check(&a, true);
    check(&b, true);
    drop((a, b));
    let off = launch(false);
    check(&off, false);
    let mut owner = Session::login(&off, "admin");
    let id = seed.unwrap();
    let path = format!("cms-entries/{id}");
    let saved = owner.call("GET", &path, Value::Null, 200);
    assert_eq!(saved["page_blocks"][0]["block_input"], "private-42");
    owner.call(
        "POST",
        "cms-entries",
        page("en", "fixture-disabled", "Disabled", "private-42"),
        422,
    );
    owner.call(
        "PATCH", &path,
        json!({"versions":{id.to_string():2},"page_blocks":[{"block_kind":"badge","block_input":"private-42"}]}),
        422,
    );
    assert_eq!(owner.call("GET", &path, Value::Null, 200), saved);
    drop(off);
    check(&launch(true), true);
}
