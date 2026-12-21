//! 三库真实 Blog 审核、访客快照、通知、预约与并发调度。
#[path = "../../support/database_session.rs"]
pub mod db;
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
use acceptance::{Scratch, build, source};
use modes::Host;
use session::Session;
#[path = "../../support/http_fixture.rs"]
pub mod fixture;
#[path = "admin/publications.rs"]
mod publications;
#[path = "admin/typescript.rs"]
mod typescript;
use acceptance::run;
use serde_json::{Value, Value::Null, json};
use std::{
    env, fs,
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};
const DRAFTS: &str = "blog-articles";
const REVIEWS: &str = "blog-reviews";
const BULK: &str = "blog-reviews/bulk/reject";
fn version(id: u64, n: u64) -> Value {
    json!({"versions":{(id.to_string()):n}})
}
fn change(id: u64, n: u64, key: &str, value: impl Into<Value>) -> Value {
    let mut data = version(id, n);
    data[key] = value.into();
    data
}
fn id(data: &Value) -> u64 {
    data["id"].as_u64().unwrap()
}
fn one(data: &Value) -> &Value {
    assert_eq!(data.as_array().unwrap().len(), 1);
    &data[0]
}
fn get(client: &mut Session, path: &str) -> Value {
    client.call("GET", path, Null, 200)
}
fn assign(admin: &mut Session, role: u64, uid: u64, grant: bool) {
    let path = format!("roles/{role}/users/{uid}");
    if grant {
        admin.call("PUT", &path, json!({}), 204);
    } else {
        admin.call("DELETE", &path, Null, 204);
    }
}
fn role(admin: &mut Session, name: &str, abilities: Value, users: &[u64]) -> u64 {
    let key = id(&admin.call(
        "POST",
        "roles",
        json!({"name":name,"abilities":abilities}),
        201,
    ));
    for &uid in users {
        assign(admin, key, uid, true);
    }
    key
}
fn notices(client: &mut Session) -> Vec<Value> {
    let records = get(client, "notifications?type=blog.review");
    let entries = records.as_array().unwrap();
    for item in entries {
        assert_eq!(item["type"], "blog.review");
        assert_eq!(item["resource"], DRAFTS);
    }
    entries.clone()
}
fn guest(server: &http::Server, path: &str, method: &str, status: u16) -> Value {
    let api = path.starts_with("/api/");
    let response = server.send(
        method,
        path,
        if api { "application/json" } else { "text/html" },
        None,
    );
    assert_eq!(response.status(), status, "{path}");
    if status != 200 {
        return Null;
    }
    assert!(
        response
            .header("cache-control")
            .unwrap()
            .contains("no-store")
    );
    if api {
        serde_json::from_str(&response.body).unwrap()
    } else {
        Value::String(response.body)
    }
}
fn migrate(host: &Host, bin: &Path) {
    host.artisan(bin, &["migrate", "--force"]);
    let migration = "2026_12_20_010009_add_blog_article_review";
    for name in ["2026_12_20_010011_schedule_blog_reviews", migration] {
        let rows=host.db.column(&format!("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{name}')"));
        assert_eq!(rows.len(), 1);
        let count = rows[0].parse::<usize>().unwrap();
        assert!(count > 0);
        host.artisan(
            bin,
            &[
                "migrate:rollback",
                "--force",
                &format!("--step={count}"),
                &format!("--path=modules/blog/database/migrations/{name}.rs"),
            ],
        );
        assert!(
            host.db
                .column(&format!(
                    "SELECT migration FROM migrations WHERE migration='{name}'"
                ))
                .is_empty()
        );
    }
    host.db.fixture_write("INSERT INTO blog_article_revisions(article_id,editor_id,saved_at,revision,title,content) VALUES (700,12,'1000',1,'Archived draft','Unpublished')");
    host.artisan(bin, &["module:migrate", "Blog", "--force"]);
    host.artisan(bin, &["migrate", "--force"]);
    assert_eq!(host.db.column("SELECT title FROM blog_article_revisions WHERE article_id=700 AND review_version=1 AND review_state IS NULL"),["Archived draft"]);
    assert_eq!(
        host.db.column(&format!(
            "SELECT migration FROM migrations WHERE migration='{migration}'"
        )),
        [migration]
    );
    let schema: Value = serde_json::from_str(&host.artisan(bin, &["admin:openapi"])).unwrap();
    let paths = &schema["paths"];
    let detail = &paths["/blog-reviews/{record}"];
    assert_eq!(detail.as_object().unwrap().len(), 2);
    assert!(detail.get("get").is_some());
    let param = one(&detail["parameters"]);
    assert_eq!(param["in"], "path");
    assert_eq!(param["name"], "record");
    assert_eq!(param["required"], true);
    for path in [
        "/blog-reviews/bulk/reject",
        "/blog-articles/{record}/actions/submit",
    ] {
        assert!(paths[path].get("post").is_some());
    }
    host.db
        .fixture_write(&site::ACCOUNT.replace("'Fixture'", "'Admin'"));
    for name in ["alice", "bob", "editor"] {
        host.db.fixture_write(&format!("INSERT INTO users(name,email,password) SELECT '{name}','{name}@example.test',password FROM users WHERE id=1"));
    }
    host.artisan(bin, &["admin:user", "1"]);
}
fn public_api(host: &Host, bin: &Path) {
    {
        let off = http::Server::launch(host.command(bin).env_remove("BLOG_PUBLIC_API"));
        guest(&off, "/api/v1/articles", "GET", 404);
        guest(&off, "/api/v1/articles/1", "GET", 404);
        guest(&off, "/blog", "GET", 200);
        assert!(
            host.artisan(bin, &["admin:openapi"])
                .contains("blog-reviews")
        );
    }
    let log = host.root.join("invalid.log");
    let file = fs::File::create_new(&log).unwrap();
    let status = run(
        host.command(bin)
            .env("BLOG_PUBLIC_API", "wrong")
            .args(["artisan", "route:list"])
            .stdout(file.try_clone().unwrap())
            .stderr(file),
        30,
    );
    assert!(
        status.code().is_some()
            && !status.success()
            && fs::read_to_string(log).unwrap().contains("BLOG_PUBLIC_API")
    );
    {
        let addr = TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap();
        let cmd = || {
            let mut cmd = host.command(bin);
            cmd.env("BLOG_PUBLIC_API", "true")
                .env("APP_PORT", addr.port().to_string())
                .env("APP_URL", format!("http://{addr}"));
            cmd
        };
        assert!(run(cmd().args(["artisan", "config:cache"]), 60).success());
        let cached = http::Server::launch(cmd().env_remove("BLOG_PUBLIC_API"));
        guest(&cached, "/api/v1/articles", "GET", 200);
    }
    host.artisan(bin, &["config:clear"]);
}
fn initial(
    host: &Host,
    admin: &mut Session,
    alice: &mut Session,
    bob: &mut Session,
    editor: &mut Session,
    editors: u64,
) {
    let abilities = get(admin, "me");
    assert!(
        !abilities["abilities"]
            .as_array()
            .unwrap()
            .contains(&json!("blog.review.delete"))
    );
    let schema = get(admin, "schemas/blog-reviews");
    assert!(
        !schema["actions"]
            .as_array()
            .unwrap()
            .contains(&json!("delete"))
    );
    let draft = |actor: &mut Session, title: &str| {
        id(&actor.call(
            "POST",
            DRAFTS,
            json!({"title":title,"content":"Private body"}),
            201,
        ))
    };
    let aid = draft(alice, "First draft");
    let bid = draft(bob, "Second draft");
    let path = format!("{DRAFTS}/{aid}");
    let submit = format!("{path}/actions/submit");
    let restore = format!("{path}/actions/restore");
    bob.call("GET", &path, Null, 404);
    editor.call("GET", &path, Null, 403);
    alice.call("GET", REVIEWS, Null, 403);
    assert_eq!(get(editor, REVIEWS), json!([]));
    alice.call("POST", &submit, version(aid, 1), 403);
    alice.call("POST", &restore, change(aid, 1, "source_revision", 1), 403);
    assert_eq!(get(alice, &path)["revision"], 1);
    assert_eq!(get(editor, REVIEWS), json!([]));
    role(
        admin,
        "Article fields",
        json!([
            "admin.access",
            "blog.tag.view_any",
            "blog.category.view_any",
            "admin.media.view",
            "admin.media.upload"
        ]),
        &[2, 3],
    );
    let saved = get(alice, &path);
    let denied = change(aid, 1, "title", "Other author's change");
    bob.call("PATCH", &path, denied, 404);
    let changes = json!({
        "versions":{aid.to_string():1},
        "title":"",
        "content":"This must not replace the draft"
    });
    let invalid = alice.envelope("PATCH", &path, changes, 422);
    assert!(invalid["errors"]["title"].is_array());
    assert_eq!(get(alice, &path), saved);
    alice.call("POST", &submit, version(aid, 1), 200);
    for n in [1, 2] {
        alice.call("POST", &submit, version(aid, n), 409);
    }
    alice.call("PATCH", &path, change(aid, 2, "title", "Bypass"), 409);
    alice.call("POST", &restore, change(aid, 2, "source_revision", 1), 409);
    alice.call("DELETE", &path, version(aid, 2), 409);
    assert_eq!(get(alice, &path)["revision"], 2);
    let list = get(editor, REVIEWS);
    let row = one(&list);
    let key = id(row);
    let detail = format!("{REVIEWS}/{key}");
    let reject = format!("{detail}/actions/reject");
    assert_eq!(row["article_id"], aid);
    assert_eq!(row["revision"], 2);
    assert_eq!(row["review_version"], 1);
    assert!(row.get("content").is_none());
    assert_eq!(get(editor, &detail)["content"], "Private body");
    admin.call("DELETE", &detail, version(key, 1), 405);
    let reason = |text: &str| change(key, 1, "reason", text);
    for invalid in [version(key, 1), reason("   "), reason(&"x".repeat(501))] {
        editor.call("POST", &reject, invalid, 422);
    }
    assign(admin, editors, 2, true);
    alice.call("GET", &detail, Null, 404);
    alice.call("POST", &reject, reason("Self review"), 404);
    bob.call(
        "POST",
        &format!("{DRAFTS}/{bid}/actions/submit"),
        version(bid, 1),
        200,
    );
    let rows = get(alice, REVIEWS);
    let other = one(&rows);
    assert_eq!(other["article_id"], bid);
    let batch = |x: u64, y: u64| json!({"ids":[x,y],"versions":{(x.to_string()):1,(y.to_string()):1},"reason":"Batch"});
    let bulk = batch(key, id(other));
    alice.call("POST", BULK, bulk.clone(), 404);
    assert_eq!(
        get(editor, REVIEWS)
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["review_state"].clone())
            .collect::<Vec<_>>(),
        ["pending", "pending"]
    );
    assign(admin, editors, 4, false);
    editor.call("POST", &reject, reason("Stale"), 403);
    assign(admin, editors, 4, true);
    assert!(notices(alice).is_empty() && notices(bob).is_empty());
    if host.db.driver == "sqlite" {
        host.db.fixture_schema("CREATE TRIGGER reject_notice BEFORE INSERT ON notifications BEGIN SELECT RAISE(ABORT,'notification fault'); END");
        editor.call("POST", &reject, reason("Rollback"), 500);
        host.db.fixture_schema("DROP TRIGGER reject_notice");
        assert_eq!(get(editor, &detail)["review_version"], 1);
        assert!(notices(alice).is_empty());
    }
    editor.call("POST", &reject, reason("  Rewrite intro  "), 200);
    editor.call("POST", BULK, bulk, 409);
    assert_eq!(
        get(editor, &format!("{REVIEWS}/{}", id(other)))["review_state"],
        "pending"
    );
    let result = get(editor, &detail);
    assert_eq!(notices(alice).len(), 1);
    assert!(notices(bob).is_empty());
    assert!(!json!(notices(alice)).to_string().contains("Rewrite intro"));
    assert_eq!(result["reviewer_id"], 4);
    assert_eq!(result["review_version"], 2);
    assert_eq!(result["review_reason"], "Rewrite intro");
    assert!(
        alice.envelope("GET", &format!("{path}?blocks=1"), Null, 200)["blocks"]
            .to_string()
            .contains("Rewrite intro")
    );
    alice.call("POST", &submit, version(aid, 2), 409);
    alice.call("PATCH", &path, change(aid, 2, "content", "Rewritten"), 200);
    assert_eq!(get(editor, &detail)["content"], "Private body");
    assert_eq!(
        editor.envelope("GET", REVIEWS, Null, 200)["meta"]["total"],
        2
    );
    alice.call("POST", &submit, version(aid, 3), 200);
    let rows = get(editor, REVIEWS);
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 3);
    let pending = rows
        .iter()
        .filter(|r| r["review_state"] == "pending")
        .map(id)
        .collect::<Vec<_>>();
    assert_eq!(pending.len(), 2);
    editor.call("POST", BULK, batch(pending[0], pending[1]), 200);
    let rows = get(editor, REVIEWS);
    assert!(
        rows.as_array()
            .unwrap()
            .iter()
            .all(|r| r["review_state"] == "rejected")
    );
    assert_eq!(
        host.db.column(&format!(
            "SELECT revision FROM blog_article_revisions WHERE article_id={aid} ORDER BY revision"
        )),
        ["1", "2", "3", "4"]
    );
    assert_eq!(
        host.db.column(&format!(
            "SELECT review_reason FROM blog_article_revisions WHERE article_id={aid} AND revision=4"
        )),
        ["Batch"]
    );
    assert_eq!(notices(alice).len(), 2);
    assert_eq!(notices(bob).len(), 1);
    editor.call("GET", "dashboard/pages", Null, 403);
    let list = get(admin, "dashboard/pages");
    let page = list
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == "B02")
        .unwrap();
    assert_eq!(page["connected"], true);
    assert_eq!(page["target"], REVIEWS);
}
fn clients<'a>(
    host: &Host,
    binary: &Path,
    admin: &mut Session,
    alice: &mut Session<'a>,
    bob: &mut Session<'a>,
    editor: &mut Session,
) {
    let before = [notices(alice).len(), notices(bob).len()];
    for (author, title) in [(&mut *alice, "Contract A"), (&mut *bob, "Contract B")] {
        let key = id(&author.call(
            "POST",
            DRAFTS,
            json!({"title":title,"content":"Draft"}),
            201,
        ));
        author.call(
            "POST",
            &format!("{DRAFTS}/{key}/actions/submit"),
            version(key, 1),
            200,
        );
    }
    let client = PathBuf::from(env::var_os("ADMIN_CLIENT_DIR").unwrap());
    typescript::verify(
        &client,
        editor.server.address.port(),
        host.artisan(binary, &["admin:openapi"]).as_bytes(),
        include_str!("../../../modules/blog/tests/review_client.mts"),
        &[],
    );
    let records = get(admin, "blog-reviews?search=Contract");
    let records = records.as_array().unwrap();
    assert_eq!(records.len(), 2);
    for row in records {
        let detail = get(admin, &format!("{REVIEWS}/{}", id(row)));
        assert_eq!(detail["review_version"], 2);
        assert_eq!(detail["review_reason"], "Revise");
        assert_eq!(detail["review_state"], "rejected");
        assert_eq!(detail["reviewer_id"], 1);
    }
    assert_eq!(
        [notices(alice).len(), notices(bob).len()],
        before.map(|n| n + 1)
    );
    let bridge = fixture::Fixture::new();
    let first = alice.server;
    let second = editor.server;
    let (result, _) = bridge.respond(
        2,
        |step, req| {
            assert_eq!(req.method, "POST");
            assert_eq!(req.uri, ["/draft", "/review"][step]);
            let key = if step == 0 {
                let mut author = Session::login(first, "alice");
                id(&author.call(
                    "POST",
                    DRAFTS,
                    json!({"title":"Mobile review","content":"Text for peer"}),
                    201,
                ))
            } else {
                let mut editor = Session::login(second, "editor");
                id(one(&get(&mut editor, "blog-reviews?search=Mobile")))
            };
            fixture::Reply::json(json!({"id":key}))
        },
        || {
            run(
                Command::new("node")
                    .current_dir(source())
                    .arg("modules/blog/tests/reviews.mjs")
                    .arg(format!("http://localhost:{}/admin", first.address.port()))
                    .arg(format!("http://localhost:{}/admin", second.address.port()))
                    .arg(bridge.url()),
                180,
            )
        },
    );
    assert!(result.success());
}
fn verify(driver: &'static str) {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let tmp = Scratch::new("blog-reviews");
    let host = Host::new(tmp.path().join("site"), driver);
    let app = build(&source(), &["admin", "blog", "cms", "forum"]);
    let bin = host.root.join(app.file_name().unwrap());
    fs::copy(&app, &bin).unwrap();
    migrate(&host, &bin);
    public_api(&host, &bin);
    let launch = || http::Server::launch(host.command(&bin).env("BLOG_PUBLIC_API", "true"));
    let first = launch();
    let second = launch();
    let mut admin = Session::login(&first, "admin");
    role(
        &mut admin,
        "Authors",
        json!([
            "admin.access",
            "blog.article.create",
            "blog.article.update",
            "blog.article.delete",
            "blog.article.view",
            "blog.article.view_any",
            "blog.article.restore",
            "blog.article.submit"
        ]),
        &[2, 3],
    );
    let editors = role(
        &mut admin,
        "Editors",
        json!([
            "admin.access",
            "blog.review.view",
            "blog.review.view_any",
            "blog.review.reject"
        ]),
        &[4],
    );
    let mut alice = Session::login(&first, "alice");
    let mut bob = Session::login(&second, "bob");
    let mut editor = Session::login(&second, "editor");
    initial(
        &host,
        &mut admin,
        &mut alice,
        &mut bob,
        &mut editor,
        editors,
    );
    publications::verify(&host, &bin, &mut admin, &mut alice, &mut editor);
    clients(&host, &bin, &mut admin, &mut alice, &mut bob, &mut editor);
    println!("{driver} 公开接口、回滚、复审与并发发布、客户端与浏览器通过");
}
#[test]
fn sqlite() {
    verify("sqlite")
}
#[test]
fn mysql() {
    db::isolated("mysql", "mysql", || verify("mysql"))
}
#[test]
fn postgres() {
    db::isolated("postgres", "postgres", || verify("pgsql"))
}
