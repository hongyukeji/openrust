//! 真正的发布构建与一次性大表夹具，复算 CMS 速率基线。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "admin/media.rs"]
mod media;
#[path = "admin/modes.rs"]
pub mod modes;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;

use acceptance::{HostFile, Scratch, run, source};
use serde_json::{Value, json};
use session::Session;
use std::{env, path::Path, process::Stdio, sync::Mutex, time::Instant};

const FEATURES: &[&str] = &["admin-api", "cms"];
static WORKFLOW: Mutex<()> = Mutex::new(());
const SEED: u64 = 20261220;
const SAMPLES: usize = 100;
const WARMUP: usize = 10;
const DIGITS: &str = "SELECT 0 AS k UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4 UNION ALL SELECT 5 UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 8 UNION ALL SELECT 9";

#[test]
fn cms_large_list() {
    with_release_and_databases("cms_large_list", verify_list);
}

#[test]
fn cms_cache_coherence() {
    with_release_and_databases("cms_cache_coherence", verify_cache);
}

fn with_release_and_databases(case: &str, verify: fn(&'static str, &Path)) {
    let _guard = WORKFLOW.lock().unwrap_or_else(|err| err.into_inner());
    let binary = acceptance::target_dir()
        .join("release")
        .join(format!("main{}", env::consts::EXE_SUFFIX));
    if env::var("DATABASE_SESSION_FIXTURE_CASE").as_deref() == Ok(case) {
        let driver = match (
            env::var("REQUIRE_MYSQL").as_deref(),
            env::var("REQUIRE_POSTGRES").as_deref(),
        ) {
            (Ok("1"), Err(_)) => "mysql",
            (Err(_), Ok("1")) => "pgsql",
            _ => panic!("需要单一隔离数据库"),
        };
        return verify(driver, &binary);
    }
    let src = source();
    let guard = source_fixtures(&src);
    assert!(
        run(
            acceptance::cargo().current_dir(&src).args([
                "build",
                "--locked",
                "--release",
                "--bin",
                "main",
                "--no-default-features",
                "--features",
                "admin-api,cms",
            ]),
            2400
        )
        .success()
    );
    drop(guard);
    println!(
        "CMS FIXTURE seed={SEED}, mode=release, binary_bytes={}",
        binary.metadata().unwrap().len()
    );
    verify("sqlite", &binary);
    for driver in ["mysql", "postgres"] {
        db::isolated_with_timeout(case, driver, 1200, || unreachable!());
    }
}

fn source_fixtures(src: &Path) -> [HostFile; 3] {
    let extension = include_str!("cms/query_middleware.fixture");
    let middleware = HostFile::edit(
        src.join("app/http/middleware/mod.rs"),
        &[(
            "use openrust::http::{Next, Request, Response, middleware};",
            &format!("use openrust::http::{{Next, Request, Response, middleware}};\n{extension}"),
        )],
    );
    let bootstrap = HostFile::edit(
        src.join("bootstrap/app.rs"),
        &[(
            ".with_middleware(|middleware, _| {",
            ".with_middleware(|middleware, _| {\n            middleware.prepend(crate::app::http::middleware::cms_query_fixture);",
        )],
    );
    let boot = "fn boot(&mut self, _app: &Application) -> HttpFuture<'_, ProviderResult> {\n        Box::pin(async {";
    let provider = HostFile::edit(
        src.join("app/providers/app_service_provider.rs"),
        &[(
            boot,
            &format!("{boot}{}", include_str!("cms/publish_worker.fixture")),
        )],
    );
    [middleware, bootstrap, provider]
}

fn verify_list(driver: &'static str, binary: &Path) {
    let scratch = Scratch::new("cms-list-scaling");
    let mut host = modes::Host::new(scratch.path().join("site"), driver);
    host.check(binary, FEATURES, &Value::Null);
    let (sections, entries) = (10_001, 1_000_001);
    let first = host.launch(binary);
    let mut admin = Session::login(&first, "admin");
    let model = admin.call(
        "POST",
        "cms-models",
        json!({"title":"Scale fixture","handle":"scale_fixture"}),
        201,
    )["id"]
        .as_i64()
        .unwrap();
    drop(first);
    host.db.fixture_write(&format!(
        "INSERT INTO cms_sections(id,owner_id,title) SELECT {sections}+100*a.k+10*b.k+c.k,1,'Scale section' FROM ({DIGITS}) a CROSS JOIN ({DIGITS}) b CROSS JOIN ({DIGITS}) c"
    ));
    let numbers = format!(
        "(SELECT 10000*a.k+1000*b.k+100*c.k+10*d.k+e.k AS n FROM ({DIGITS}) a CROSS JOIN ({DIGITS}) b CROSS JOIN ({DIGITS}) c CROSS JOIN ({DIGITS}) d CROSS JOIN ({DIGITS}) e) numbers"
    );
    let section = format!("{sections}+((n+{SEED}) % 1000)");
    let locale = "CASE n % 3 WHEN 0 THEN 'en' WHEN 1 THEN 'zh-Hans' ELSE 'zh-Hant' END";
    host.db.fixture_write(&format!(
        "INSERT INTO cms_entries(id,owner_id,model_id,section_id,content_locale,title,content) SELECT {entries}+n,1,{model},{section},{locale},'Scale title','Scale content' FROM {numbers}"
    ));
    host.db.fixture_write(&format!(
        "INSERT INTO cms_entry_revisions(entry_id,revision,editor_id,saved_at,model_revision,snapshot,review_state,reviewed_at,review_title,section_id) SELECT {entries}+n,1,1,'2030-01-01T00:00:00Z',1,'{{}}','published','1893456000','Scale title',{section} FROM {numbers}"
    ));
    assert_eq!(
        host.db.column("SELECT COUNT(*) FROM cms_entries"),
        ["100000"]
    );
    assert_eq!(
        host.db
            .column("SELECT COUNT(DISTINCT content_locale) FROM cms_entries"),
        ["3"]
    );
    assert_eq!(
        host.db
            .column("SELECT COUNT(DISTINCT section_id) FROM cms_entries"),
        ["1000"]
    );
    let mut cmd = host.command(binary);
    cmd.env("APP_DISABLED_RUNNERS", "queue,schedule");
    let node = http::Server::launch_with_output(&mut cmd, Stdio::inherit());
    let owner = Session::login(&node, "admin");

    let mut query_count = None;
    for per_page in [10usize, 50] {
        let path = format!(
            "/api/admin/v1/cms-entries?per_page={per_page}&page=1&related[section_id]={sections}"
        );
        let measure = |mode| {
            let cookies = owner
                .cookies
                .values()
                .cloned()
                .collect::<Vec<_>>()
                .join("; ");
            let started = Instant::now();
            let reply = node.send_body(
                "GET",
                &path,
                "application/json",
                [("Cookie", cookies.as_str()), ("X-Fixture-Query-Mode", mode)],
                "",
            );
            let measured = started.elapsed();
            assert_eq!(reply.status(), 200, "{path} {}", reply.body);
            let count = reply
                .header("x-fixture-cms-selects")
                .map(|count| count.parse::<usize>().unwrap());
            let data: Value = serde_json::from_str(&reply.body).unwrap();
            assert_eq!(data["data"].as_array().unwrap().len(), per_page);
            assert_eq!(data["meta"]["total"], 100);
            (measured, count, reply.body.len())
        };
        let (_, count, _) = measure("explain");
        let expected = count.unwrap();
        assert!(
            (2..=6).contains(&expected),
            "{driver}, {per_page}, {expected}"
        );
        assert_eq!(*query_count.get_or_insert(expected), expected);
        let (p95, bytes) = p95(measure, expected);
        println!(
            "CMS FIXTURE {driver} per_page={per_page} queries={expected} bytes={bytes} median_p95_us={p95}"
        );
    }
}

fn verify_cache(driver: &'static str, binary: &Path) {
    let scratch = Scratch::new("cms-cache-coherence");
    let mut host = modes::Host::new(scratch.path().join("site"), driver);
    host.check(binary, FEATURES, &Value::Null);
    let endpoint = host.launch(binary);
    let mut owner = Session::login(&endpoint, "admin");
    let model = owner.call(
        "POST",
        "cms-models",
        json!({"title":"Cache fixture","handle":"cache_fixture"}),
        201,
    )["id"]
        .as_i64()
        .unwrap();
    drop(endpoint);
    cache_coherence(&host, binary, model);
}

fn cache_coherence(host: &modes::Host, binary: &Path, model: i64) {
    host.db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Reviewer','reviewer@example.test',password FROM users WHERE id=1");
    host.artisan(binary, &["admin:user", "2"]);
    let launch = || {
        http::Server::launch(
            host.command(binary)
                .env("CMS_WEB", "true")
                .env("APP_DISABLED_RUNNERS", "queue,schedule"),
        )
    };
    let a = launch();
    let b = launch();
    let mut writer = Session::login(&a, "admin");
    let mut reviewer = Session::login(&b, "reviewer");
    let mut entries = Vec::new();
    let mut base = None;
    for (locale, slug) in [
        ("en", "fixture-freshness-en"),
        ("zh-Hans", "fixture-freshness-cn"),
    ] {
        let mut form = json!({
            "title":"Preflight", "content":"Preflight", "content_locale":locale,
            "model_id":model, "url_slug":slug
        });
        if let Some(id) = base {
            form["translation_of"] = json!(id);
        }
        let id = writer.call("POST", "cms-entries", form, 201)["id"]
            .as_i64()
            .unwrap();
        base.get_or_insert(id);
        check_publish(&mut writer, &mut reviewer, id, 1);
        entries.push((id, slug, 2));
        assert_eq!(
            b.send("GET", &format!("/cms/{slug}"), "text/html", None)
                .status(),
            200
        );
    }
    for n in 0..100 {
        let (id, slug, revision) = &mut entries[n % 2];
        let id = *id;
        let path = format!("/cms/{slug}");
        let resource = format!("cms-entries/{id}");
        let title = format!("Fixture update {n:03}");
        writer.call(
            "PATCH",
            &resource,
            json!({"title":title,"versions":{id.to_string(): *revision}}),
            200,
        );
        *revision += 1;
        let review = check_publish(&mut writer, &mut reviewer, id, *revision);
        *revision += 1;
        let response = b.send("GET", &path, "text/html", None);
        assert_eq!(response.status(), 200);
        assert!(response.body.contains(&title));
        if n == 49 {
            host.artisan(binary, &["cache:clear"]);
            let page = b.send("GET", &path, "text/html", None);
            assert_eq!(page.status(), 200);
            assert!(page.body.contains(&title));
        }
        if n % 5 == 0 {
            reviewer.call(
                "POST",
                &format!("cms-reviews/{review}/actions/withdraw"),
                json!({"versions":{review.to_string():2}}),
                200,
            );
            assert_eq!(b.send("GET", &path, "text/html", None).status(), 404);
        }
    }
    println!(
        "{} 两副本、两种语言、100 次更新、20 次撤稿及清空应用缓存后回读通过",
        host.db.driver
    );
}

fn check_publish(
    writer: &mut Session<'_>,
    reviewer: &mut Session<'_>,
    id: i64,
    revision: i64,
) -> i64 {
    writer.call(
        "POST",
        &format!("cms-entries/{id}/actions/submit"),
        json!({"versions":{id.to_string():revision}}),
        200,
    );
    let pending = reviewer.call(
        "GET",
        &format!("cms-reviews?filter[entry_id]={id}&filter[review_state]=pending"),
        Value::Null,
        200,
    );
    let [review] = pending.as_array().unwrap().as_slice() else {
        panic!("只应存在刚送审的修订: {pending}");
    };
    let rid = review["id"].as_i64().unwrap();
    reviewer.call(
        "POST",
        &format!("cms-reviews/{rid}/actions/publish"),
        json!({"versions":{rid.to_string():1}}),
        200,
    );
    rid
}

fn p95(
    request: impl Fn(&'static str) -> (std::time::Duration, Option<usize>, usize),
    expected: usize,
) -> (u128, usize) {
    assert_eq!(request("count").1, Some(expected));
    for _ in 0..WARMUP {
        assert_eq!(request("measure").1, None);
    }
    let mut rounds = [std::time::Duration::ZERO; 3];
    let mut bytes = 0;
    for round in &mut rounds {
        let mut latencies = Vec::with_capacity(SAMPLES);
        for _ in 0..SAMPLES {
            let (elapsed, count, body_size) = request("measure");
            assert_eq!(count, None);
            bytes = body_size;
            latencies.push(elapsed);
        }
        latencies.sort_unstable();
        *round = latencies[94];
    }
    rounds.sort_unstable();
    assert_eq!(request("count").1, Some(expected));
    (rounds[1].as_micros(), bytes)
}

#[test]
fn cms_block_scaling() {
    with_release_and_databases("cms_block_scaling", verify_blocks);
}

fn verify_blocks(driver: &'static str, binary: &Path) {
    let scratch = Scratch::new("cms-block-scaling");
    let mut host = modes::Host::new(scratch.path().join("site"), driver);
    // 该场景在安装模式之外直接测试已经装配的 CMS，管理 API 负责操作。
    host.check(binary, FEATURES, &Value::Null);
    host.db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Reviewer','reviewer@example.test',password FROM users WHERE id=1");
    host.artisan(binary, &["admin:user", "2"]);
    let mut cmd = host.command(binary);
    cmd.env("CMS_WEB", "true")
        .env("APP_DISABLED_RUNNERS", "queue,schedule");
    let node = http::Server::launch_with_output(&mut cmd, Stdio::inherit());
    let mut owner = Session::login(&node, "admin");
    let mut reviewer = Session::login(&node, "reviewer");
    let model = owner.call(
        "POST",
        "cms-models",
        json!({"title":"Scale blocks","handle":"block_scale",
            "attributes":[{"handle":"public_spec_size","label":"Size","kind":"text"}]}),
        201,
    )["id"]
        .as_i64()
        .unwrap();
    let mut stories = Vec::new();
    let media_bytes = media::png();
    let mut files = std::collections::BTreeSet::new();
    for n in 0..5 {
        let a = media::upload(&owner, &media_bytes, "file.png");
        let b = media::upload(&owner, &media_bytes, "file.png");
        assert!(files.insert(a) && files.insert(b));
        if n == 0 {
            assert_eq!(
                media::image(&owner, &format!("media/{a}"), false),
                media_bytes
            );
        }

        let draft = json!({
            "title":format!("Scale feature {n}"), "model_id":model, "page_layout":"product",
            "content":"See <preview> details", "gallery_ids":[a,b], "attributes":[{"handle":"public_spec_size","field_value":"Small"}]
        });
        let id = owner.call("POST", "cms-entries", draft, 201)["id"]
            .as_i64()
            .unwrap();
        check_publish(&mut owner, &mut reviewer, id, 1);
        stories.push((id, [a, b]));
    }

    let mut query_count = None;
    let mut page_queries = None;
    for size in [1, 100] {
        let slug = format!("scale-{size}");
        let blocks: Vec<_> = (0..size).map(|n|
            json!({"block_kind":"feature","block_input":stories[n % stories.len()].0.to_string()})
        ).collect();
        let input = json!({
            "title":"Scale collection","model_id":model,
            "page_slug":slug,"content":"Feature blocks","page_blocks":blocks,
        });
        let id = owner.call("POST", "cms-entries", input, 201)["id"]
            .as_i64()
            .unwrap();
        check_publish(&mut owner, &mut reviewer, id, 1);
        let path = format!("/cms/pages/{slug}");
        let count_page = |mode| {
            node.send_body(
                "GET",
                &path,
                "text/html",
                [("X-Fixture-Query-Mode", mode)],
                "",
            )
        };
        let response = count_page("count");
        assert_eq!(response.status(), 200);
        let total = response
            .header("x-fixture-cms-selects")
            .unwrap()
            .parse::<usize>()
            .unwrap();
        assert_eq!(*page_queries.get_or_insert(total), total);
        let measured = |mode| {
            let start = Instant::now();
            let reply = node.send_body(
                "GET",
                &path,
                "text/html",
                [("X-Fixture-Query-Mode", mode)],
                "",
            );
            let elapsed = start.elapsed();
            assert_eq!(reply.status(), 200);
            assert_eq!(
                reply.body.matches("See &lt;preview&gt; details").count(),
                size
            );
            assert_eq!(reply.body.matches("/gallery/").count(), size * 2);
            let mut rest = reply.body.as_str();
            for n in 0..size {
                let (story, images) = stories[n % stories.len()];
                for image in images {
                    let token = format!("/cms/entries/{story}/revisions/2/gallery/{image}");
                    rest = rest.split_once(&token).unwrap().1;
                }
            }
            let count = reply
                .header("x-fixture-content-selects")
                .map(|s| s.parse::<usize>().unwrap());
            (elapsed, count, reply.body.len())
        };
        let (_, count, _) = measured("explain");
        let count = count.unwrap();
        assert!((2..=3).contains(&count), "{driver}, {size}, {count}");
        assert_eq!(*query_count.get_or_insert(count), count);
        let (p95, bytes) = p95(measured, count);
        println!(
            "CMS FIXTURE {driver} blocks={size} content_queries={count} cms_queries={total} bytes={bytes} median_p95_us={p95}"
        );
    }
}

#[test]
fn cms_deep_tree() {
    with_release_and_databases("cms_deep_tree", verify_tree);
}

fn verify_tree(driver: &'static str, binary: &Path) {
    let scratch = Scratch::new("cms-tree-scaling");
    let mut host = modes::Host::new(scratch.path().join("site"), driver);
    host.check(binary, FEATURES, &Value::Null);
    let base = 30_001;
    let alt = base + 9_999;
    let series = format!(
        "(SELECT 1000*a.k+100*b.k+10*c.k+d.k AS n FROM ({DIGITS}) a CROSS JOIN ({DIGITS}) b CROSS JOIN ({DIGITS}) c CROSS JOIN ({DIGITS}) d) seq"
    );
    host.db.fixture_write(&format!(
        "INSERT INTO cms_sections(id,owner_id,parent_id,title) SELECT {base}+n,1,0,'Fixture node' FROM {series}"
    ));
    host.db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Second author','second@example.test',password FROM users WHERE id=1");
    host.artisan(binary, &["admin:user", "2"]);
    let mut cmd = host.command(binary);
    cmd.env("APP_DISABLED_RUNNERS", "queue,schedule");
    let node = http::Server::launch_with_output(&mut cmd, Stdio::inherit());
    let owner = Session::login(&node, "admin");
    let mut other = Session::login(&node, "second");
    let second_root =
        other.call("POST", "cms-sections", json!({"title":"Private root"}), 201)["id"]
            .as_i64()
            .unwrap();
    let second_leaf =
        other.call("POST", "cms-sections", json!({"title":"Private leaf"}), 201)["id"]
            .as_i64()
            .unwrap();
    let call = |user: &Session<'_>, method: &str, url: &str, mode: &str, body: &str| {
        let cookies = user
            .cookies
            .values()
            .cloned()
            .collect::<Vec<_>>()
            .join("; ");
        let started = Instant::now();
        let result = node.send_body(
            method,
            url,
            "application/json",
            [
                ("Cookie", cookies.as_str()),
                ("X-CSRF-TOKEN", user.token.as_str()),
                ("Content-Type", "application/json"),
                ("X-Fixture-Query-Mode", mode),
            ],
            body,
        );
        (started.elapsed(), result)
    };
    let parent_of = |id| {
        host.db
            .column(&format!("SELECT parent_id FROM cms_sections WHERE id={id}"))[0]
            .parse::<i64>()
            .unwrap()
    };
    let mut reads = None;
    let mut writes = None;
    for depth in [8, 128] {
        let last = base + depth - 1;
        host.db.fixture_write(&format!(
            "UPDATE cms_sections SET parent_id=id-1 WHERE id>{base} AND id<={last}"
        ));
        let read = |mode| {
            let (elapsed, reply) =
                call(&owner, "GET", "/api/admin/v1/cms-sections?tree=1", mode, "");
            assert_eq!(reply.status(), 200);
            let data: Value = serde_json::from_str(&reply.body).unwrap();
            let rows = data["data"].as_array().unwrap();
            assert_eq!(rows.len(), 10_001);
            let mut parents = std::collections::BTreeMap::new();
            for row in rows {
                parents.insert(
                    row["id"].as_i64().unwrap(),
                    row["parent_id"].as_i64().unwrap(),
                );
            }
            assert!(!parents.contains_key(&second_root) && !parents.contains_key(&second_leaf));
            let mut current = last;
            for offset in (0..depth).rev() {
                assert_eq!(current, base + offset);
                current = parents[&current];
            }
            assert_eq!(current, 0);
            let count = reply
                .header("x-fixture-cms-selects")
                .map(|n| n.parse::<usize>().unwrap());
            (elapsed, count, reply.body.len())
        };
        let read_count = read("count").1.unwrap();
        assert!((1..=3).contains(&read_count));
        assert_eq!(*reads.get_or_insert(read_count), read_count);
        let (time, bytes) = p95(read, read_count);
        assert_eq!(parent_of(base), 0);
        let url = format!("/api/admin/v1/cms-sections/{base}");
        let values = json!({"versions":{base.to_string():1},"parent_id":last}).to_string();
        let reject = |mode| {
            let (elapsed, reply) = call(&owner, "PATCH", &url, mode, &values);
            assert_eq!(reply.status(), 422);
            let count = reply
                .header("x-fixture-cms-selects")
                .map(|n| n.parse::<usize>().unwrap());
            (elapsed, count, reply.body.len())
        };
        let write_count = reject("count").1.unwrap();
        assert!((1..=10).contains(&write_count));
        assert_eq!(*writes.get_or_insert(write_count), write_count);
        let (reject_time, _) = p95(reject, write_count);
        assert_eq!(parent_of(base), 0);
        assert_eq!(
            host.db.column(&format!(
                "SELECT revision FROM cms_sections WHERE id={base}"
            )),
            ["1"]
        );
        println!(
            "CMS FIXTURE {driver} tree_depth={depth} rows=10001 bytes={bytes} queries={read_count} median_p95_us={time} reject_queries={write_count} reject_p95_us={reject_time}"
        );
    }

    let gate = std::sync::Barrier::new(2);
    let move_leaf = |actor: &Session<'_>, id: i64, parent: i64| {
        let url = format!("/api/admin/v1/cms-sections/{id}");
        let input = json!({"versions":{id.to_string():1},"parent_id":parent}).to_string();
        gate.wait();
        let (elapsed, result) = call(actor, "PATCH", &url, "measure", &input);
        assert_eq!(result.status(), 200, "{url} {}", result.body);
        elapsed.as_micros()
    };
    let both = std::thread::scope(|threads| {
        let a = threads.spawn(|| move_leaf(&owner, base + 127, alt));
        let b = threads.spawn(|| move_leaf(&other, second_leaf, second_root));
        [a.join().unwrap(), b.join().unwrap()]
    });
    assert_eq!(parent_of(base + 127), alt);
    assert_eq!(parent_of(second_leaf), second_root);
    assert_eq!(host.db.column("SELECT COUNT(*) FROM cms_sections s LEFT JOIN cms_sections p ON p.id=s.parent_id WHERE s.parent_id<>0 AND p.id IS NULL"), ["0"]);
    println!("CMS FIXTURE {driver} owner_move_us={both:?}");
}

#[test]
fn cms_concurrent_publication() {
    with_release_and_databases("cms_concurrent_publication", verify_contention);
}

fn verify_contention(driver: &'static str, binary: &Path) {
    let scratch = Scratch::new("cms-contention");
    let mut host = modes::Host::new(scratch.path().join("site"), driver);
    host.check(binary, FEATURES, &Value::Null);
    let first = host.launch(binary);
    let second = host.launch(binary);
    let mut author = Session::login(&first, "admin");
    let peer = Session::login(&second, "admin");
    let model = author.call(
        "POST",
        "cms-models",
        json!({"title":"Edit scope","handle":"edit_scope"}),
        201,
    )["id"]
        .as_i64()
        .unwrap();
    let id = author.call(
        "POST",
        "cms-entries",
        json!({"model_id":model,"title":"Start","content":"Original"}),
        201,
    )["id"]
        .as_i64()
        .unwrap();
    let path = format!("cms-entries/{id}");
    let mut timings = Vec::with_capacity(3200);
    for revision in 1..=100 {
        let gate = std::sync::Barrier::new(32);
        let (count, winner) = std::thread::scope(|threads| {
            let mut requests = Vec::with_capacity(32);
            for index in 0..32 {
                let account = if index < 16 { &author } else { &peer };
                let path = path.as_str();
                let gate = &gate;
                requests.push(threads.spawn(move || {
                    let title = format!("Revision {revision} contender {index}");
                    let form = json!({"title":title,"versions":{id.to_string():revision}});
                    gate.wait();
                    let start = Instant::now();
                    let result = account.request("PATCH", path, form);
                    (result.status(), title, start.elapsed())
                }));
            }
            let mut winner = None;
            let mut conflicts = 0;
            for request in requests {
                let (status, title, elapsed) = request.join().unwrap();
                timings.push(elapsed);
                match status {
                    200 => assert!(winner.replace(title).is_none()),
                    409 => conflicts += 1,
                    other => panic!("第 {revision} 轮返回意外响应 {other}"),
                }
            }
            (conflicts, winner.unwrap())
        });
        assert_eq!(count, 31);
        let saved = author.call("GET", &path, Value::Null, 200);
        assert_eq!(saved["title"], winner);
        assert_eq!(saved["revision"], revision + 1);
    }
    assert_eq!(
        host.db.column(&format!(
            "SELECT COUNT(*) FROM cms_entry_revisions WHERE entry_id={id}"
        )),
        ["101"]
    );
    timings.sort_unstable();
    println!(
        "CMS FIXTURE {driver} version_contests=100 accepted=100 conflicts=3100 p95_us={}",
        timings[3039].as_micros()
    );
}

#[test]
fn cms_scheduled_worker_recovery() {
    with_release_and_databases("cms_scheduled_worker_recovery", verify_workers);
}

fn verify_workers(driver: &'static str, binary: &Path) {
    let scratch = Scratch::new("cms-publish-scheduler");
    let mut host = modes::Host::new(scratch.path().join("site"), driver);
    host.database_queue = true;
    host.check(binary, FEATURES, &Value::Null);
    host.db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Reviewer','reviewer@example.test',password FROM users WHERE id=1");
    host.artisan(binary, &["admin:user", "2"]);
    let http = || {
        http::Server::launch(
            host.command(binary)
                .env("CMS_WEB", "true")
                .env("APP_DISABLED_RUNNERS", "queue,schedule"),
        )
    };
    let first = http();
    let second = http();
    let mut writer = Session::login(&first, "admin");
    let mut reviewer = Session::login(&second, "reviewer");
    let model = writer.call(
        "POST",
        "cms-models",
        json!({"title":"Due publication","handle":"due_publication"}),
        201,
    )["id"]
        .as_i64()
        .unwrap();
    let initial_notifications = scalar(&host.db, "SELECT COUNT(*) FROM notifications");
    let mut authored = Vec::new();
    for index in 0..100 {
        let title = format!("Publication candidate {index}");
        let id = writer.call(
            "POST",
            "cms-entries",
            json!({"model_id":model,"title":title,"content":"Scheduled"}),
            201,
        )["id"]
            .as_i64()
            .unwrap();
        writer.call(
            "POST",
            &format!("cms-entries/{id}/actions/submit"),
            json!({"versions":{id.to_string():1}}),
            200,
        );
        let pending = reviewer.call(
            "GET",
            &format!("cms-reviews?filter[entry_id]={id}&filter[review_state]=pending"),
            Value::Null,
            200,
        );
        let [review] = pending.as_array().unwrap().as_slice() else {
            panic!("预约前应有一条送审记录")
        };
        let rid = review["id"].as_i64().unwrap();
        reviewer.call(
            "POST",
            &format!("cms-reviews/{rid}/actions/schedule"),
            json!({"versions":{rid.to_string():1},"publish_at":"2099-01-01T00:00:00Z"}),
            200,
        );
        authored.push((id, title));
    }
    assert_eq!(
        scalar(
            &host.db,
            "SELECT COUNT(*) FROM cms_entry_revisions WHERE review_state='scheduled'"
        ),
        100
    );
    host.db.fixture_write("UPDATE cms_entry_revisions SET publish_at='2000-01-01T00:00:00Z' WHERE review_state='scheduled'");
    let schedulers = std::thread::scope(|threads| {
        let a = threads.spawn(|| host.artisan(binary, &["schedule:run"]));
        let b = threads.spawn(|| host.artisan(binary, &["schedule:run"]));
        [a.join().unwrap(), b.join().unwrap()]
    });
    assert!(
        schedulers
            .iter()
            .all(|s| s.contains("已检查 100 条到期内容预约"))
    );
    assert_eq!(scalar(&host.db, "SELECT COUNT(*) FROM jobs"), 100);

    let marker = scratch.path().join("worker-reserved");
    let worker = || {
        let mut command = host.command(binary);
        command
            .env("DB_QUEUE_RETRY_AFTER", "30")
            .env_remove("CMS_PUBLISH_TEST_MARKER")
            .args([
                "artisan",
                "queue:work",
                "database",
                "--sleep=1",
                "--memory=512",
                "--tries=3",
                "--timeout=15",
            ]);
        command
    };
    let mut interrupted = worker()
        .arg("--once")
        .env("CMS_PUBLISH_TEST_MARKER", &marker)
        .spawn()
        .unwrap();
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    while !marker.exists() && Instant::now() < deadline {
        if interrupted.try_wait().unwrap().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let stopped = interrupted.kill().is_ok();
    let status = interrupted.wait().unwrap();
    assert!(stopped && !status.success() && marker.is_file());
    assert_eq!(
        scalar(
            &host.db,
            "SELECT COUNT(*) FROM jobs WHERE reserved_at IS NOT NULL AND attempts=1"
        ),
        1
    );
    assert_eq!(
        scalar(
            &host.db,
            "SELECT COUNT(*) FROM cms_entry_revisions WHERE review_state='published'"
        ),
        0
    );
    assert_eq!(
        scalar(&host.db, "SELECT COUNT(*) FROM notifications"),
        initial_notifications
    );
    // 仅推进本次隔离夹具的已领取任务租约，保留 payload 与 attempts。
    host.db.fixture_write(
        "UPDATE jobs SET reserved_at=1 WHERE reserved_at IS NOT NULL AND attempts=1",
    );
    std::thread::scope(|threads| {
        let a = threads.spawn(|| run(worker().arg("--max-time=16"), 180));
        let b = threads.spawn(|| run(worker().arg("--max-time=16"), 180));
        assert!(a.join().unwrap().success() && b.join().unwrap().success());
    });
    for (id, title) in authored {
        let response = second.send("GET", &format!("/cms/entries/{id}"), "text/html", None);
        assert_eq!(response.status(), 200, "{driver} 定时发布内容 {id}");
        assert!(response.body.contains(&title));
    }
    assert_eq!(
        scalar(
            &host.db,
            "SELECT COUNT(DISTINCT entry_id) FROM cms_entry_revisions WHERE review_state='published' AND review_version=3 AND revision=2"
        ),
        100
    );
    assert_eq!(
        scalar(
            &host.db,
            "SELECT COUNT(*) FROM cms_entry_revisions WHERE review_state='published'"
        ),
        100
    );
    assert_eq!(
        scalar(&host.db, "SELECT COUNT(*) FROM notifications") - initial_notifications,
        100
    );
    assert_eq!(scalar(&host.db, "SELECT COUNT(*) FROM jobs"), 0);
    assert_eq!(scalar(&host.db, "SELECT COUNT(*) FROM failed_jobs"), 0);
    println!(
        "CMS FIXTURE {driver} scheduling=100 worker_hard_exit=1 publish=100 notices=100 remaining=0 failures=0"
    );
}

fn scalar(db: &db::Database, sql: &str) -> usize {
    let [value]: [String; 1] = db.column(sql).try_into().unwrap();
    value.parse().unwrap()
}
