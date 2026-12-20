//! 根据真实模型生成两种模式的资源，验证权限、预览和定制后的客户端。
#[path = "admin/article.rs"]
mod article;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;
#[path = "admin/typescript.rs"]
mod typescript;
use acceptance::{build, run, source};
use article::{Article, FILE, GENERATE};
use serde_json::{Value, Value::Null, json};
use session::Session;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(root).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            files.extend(snapshot(&path));
        } else if path.extension().is_some_and(|v| v == "rs") {
            files.insert(path.clone(), fs::read(path).unwrap());
        }
    }
    files
}
fn generate(host: &Article) {
    let invoke = |args: &[&str], success| host.artisan(&[GENERATE, args].concat(), success);
    invoke(&["--json"], false);
    let report: Value = serde_json::from_str(&invoke(&["--dry-run", "--json"], true)).unwrap();
    assert_eq!(report["status"], "new");
    assert_eq!(report.get("line"), Some(&Null));
    assert_eq!(report["path"], FILE);
    assert!(!report["declarations"].as_array().unwrap().is_empty());
    let app = host.root.join("app");
    let before = snapshot(&app);
    let preview = invoke(
        &[
            "--dry-run",
            "--exclude=content,status",
            "--exclude=author_id",
        ],
        true,
    );
    for wanted in [
        "article_resource.rs",
        "mod article_resource;",
        "Field::new(\"title\"",
        " = &[\"title\"];",
    ] {
        assert!(preview.contains(wanted), "{preview}");
    }
    for field in ["content", "status", "author_id", "api_key", "internal"] {
        assert!(!preview.contains(&format!("Field::new(\"{field}\"")));
    }
    for field in [
        "author_id",
        "api_key",
        "internal",
        "undeclared",
        "title,title",
        "unknown",
        "title,",
    ] {
        invoke(&[&format!("--search={field}")], false);
    }
    invoke(&["--search=content", "--exclude=content"], false);
    host.artisan(&["make:admin-resource", "Article", "--search=title"], false);
    for field in ["id", "unknown", "title,missing"] {
        invoke(&[&format!("--exclude={field}")], false);
    }
    assert!(!app.join("admin").exists());
    assert_eq!(snapshot(&app), before);
    assert!(
        invoke(&["--search=title", "--search=content", "--dry-run"], true)
            .contains(" = &[\"title\", \"content\"];")
    );
    host.generate();
    conflict(host, false);
}
fn conflict(host: &Article, custom: bool) {
    let app = host.root.join("app");
    let before = snapshot(&app);
    let args = [GENERATE, &["--search=title", "--search=content"]].concat();
    if custom {
        let result = host.artisan(&[&args[..], &["--dry-run"]].concat(), true);
        assert!(
            result.contains("冲突")
                && result.contains("ArticleResource")
                && !result.contains("BELONGS_TO")
        );
    }
    host.artisan(&args, false);
    assert_eq!(snapshot(&app), before);
}
fn preview(host: &Article, server: &http::Server, local: bool, ui: bool) {
    let app = host.root.join("app");
    let before = snapshot(&app);
    let mut api = Session::login(server, "admin");
    let path = "dashboard/generator";
    let entry = api.call("GET", "dashboard/pages/T01", Null, 200);
    assert_eq!(entry["connected"], local);
    if !local {
        api.call("POST", path, json!({"model":"Article"}), 404);
        assert_eq!(snapshot(&app), before);
        return;
    }
    assert_eq!(entry["target"], "@generator");
    for invalid in json!([{"model":"../Article"},{"model":"--help"},{"model":"Article","module":"../Shop"},{"model":"Article","command":"list"},{"model":"Article","search":["--global"]},{"model":"Article","exclude":["id"]},{"model":"Article","exclude":["api_key"]},{"model":"Article","search":["api_key"]},{"model":"Article","exclude":["title"],"search":["title"]},{"model":"Absent"}]).as_array().unwrap(){
 api.call("POST",path,invalid.clone(),422);
 }
    let normal = api.call(
        "POST",
        path,
        json!({"model":"Article","exclude":["content"],"search":[]}),
        200,
    );
    assert_eq!(normal["status"], "conflict");
    assert!(normal["line"].as_u64().unwrap() > 0);
    assert_eq!(normal["table"], "articles");
    assert_eq!(
        normal["command"],
        "./artisan make:admin-resource Article --generate --exclude=content --no-search"
    );
    let code = normal["source"].as_str().unwrap();
    assert!(code.contains("abort(403)") && !code.contains("Field::new(\"content\""));
    for secret in [
        "api_key",
        "internal",
        "undeclared",
        host.root.to_str().unwrap(),
    ] {
        assert!(!normal.to_string().contains(secret));
    }
    let item = api.call("POST", path, json!({"model":"Product"}), 200);
    assert_eq!(item["status"], "identical");
    assert_eq!(item.get("line"), Some(&Null));
    assert_eq!(item["path"], "app/admin/resources/product_resource.rs");
    assert_eq!(
        item["source"],
        fs::read_to_string(host.root.join(item["path"].as_str().unwrap())).unwrap()
    );
    let ids = host
        .db
        .column("SELECT id FROM admin_roles WHERE name='administrator'");
    assert_eq!(ids.len(), 1);
    let id = ids[0].parse::<u64>().unwrap();
    host.db.fixture_write(&format!(
        "DELETE FROM admin_role_permissions WHERE role_id={id} AND ability='admin.generator.view'"
    ));
    api.call("POST", path, json!({"model":"Product"}), 403);
    assert_eq!(
        api.call("GET", "dashboard/pages/T01", Null, 200)["connected"],
        false
    );
    host.db.fixture_write(&format!(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES({id},'admin.generator.view')"
    ));
    if ui {
        assert!(
            run(
                Command::new("node")
                    .current_dir(source())
                    .arg("tests/admin/generate.mjs")
                    .arg(format!("http://localhost:{}", server.address.port())),
                90
            )
            .success()
        );
    }
    assert_eq!(snapshot(&app), before);
}
fn standard(host: &Article, server: &http::Server) {
    let mut api = Session::login(server, "admin");
    let draft = json!({"title":"生成器","content":"独立客户端"});
    api.call("GET", "products", Null, 403);
    let mut bad = draft.clone();
    bad["unknown"] = json!("invalid");
    api.call("POST", "products", bad, 422);
    api.call("POST", "products", draft.clone(), 403);
    assert_eq!(host.db.column("SELECT COUNT(*) FROM products"), ["0"]);
    let mut bad = draft.clone();
    bad["title"] = json!("字".repeat(101));
    let invalid = api.envelope("POST", "articles", bad, 422);
    assert!(!invalid["errors"]["title"].as_array().unwrap().is_empty());
    let mut bad = draft.clone();
    bad["status"] = json!("published");
    api.call("POST", "articles", bad, 422);
    let id = api.call("POST", "articles", draft.clone(), 201)["id"]
        .as_u64()
        .unwrap();
    let path = format!("articles/{id}");
    let mut total = |path: &str| api.envelope("GET", path, Null, 200)["meta"]["total"].clone();
    assert_eq!(total("articles"), 1);
    let query = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs([
            ("search", "生成"),
            ("match[content]", "独立"),
            ("match[title]", "成器"),
        ])
        .finish();
    assert_eq!(total(&format!("articles?{query}")), 1);
    assert_eq!(total(&format!("articles?{query}x")), 0);
    api.call("GET", "articles?match[api_key]=value", Null, 422);
    assert_eq!(
        api.call("GET", &path, Null, 200),
        json!({"id":id,"title":"生成器","content":"独立客户端","status":"draft","author_id":1})
    );
    api.call("PATCH", &path, json!({"title":"修改后"}), 200);
    assert_eq!(api.call("GET", &path, Null, 200)["title"], "修改后");
    api.call("DELETE", &path, Null, 200);
    api.call("GET", &path, Null, 404);
}
fn review(server: &http::Server) {
    let mut admin = Session::login(server, "admin");
    let roles = admin.call("GET", "roles", Null, 200);
    for (name, users, actions) in [
        ("作者", &[7, 9][..], &["create", "update", "delete"][..]),
        ("编辑", &[10][..], &["publish"][..]),
    ] {
        let role = roles
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["name"] == name)
            .cloned()
            .unwrap_or_else(|| {
                let mut abilities = json!(["admin.access", "article.view_any", "article.view"]);
                for action in actions {
                    abilities
                        .as_array_mut()
                        .unwrap()
                        .push(json!(format!("article.{action}")));
                }
                admin.call(
                    "POST",
                    "roles",
                    json!({"name":name,"abilities":abilities}),
                    201,
                )
            });
        let id = role["id"].as_u64().unwrap();
        for user in users {
            admin.call("PUT", &format!("roles/{id}/users/{user}"), json!({}), 204);
        }
    }
    let mut author = Session::login(server, "author");
    let mut other = Session::login(server, "other");
    let mut editor = Session::login(server, "editor");
    let draft = |title: &str| json!({"title":title,"content":"正文仅详情可读"});
    assert!(
        author.envelope("POST", "articles", draft(""), 422)["errors"]
            .get("title")
            .is_some()
    );
    let id = author.call("POST", "articles", draft("联调草稿"), 201)["id"]
        .as_u64()
        .unwrap();
    let path = format!("articles/{id}");
    let action = format!("{path}/actions/publish");
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("search", "联调草稿")
        .finish();
    let listing = author.envelope(
        "GET",
        &format!("articles?{query}&filter[status]=draft&sort=-title&per_page=1"),
        Null,
        200,
    );
    assert_eq!(listing["meta"]["total"], 1);
    assert_eq!(
        listing["data"],
        json!([{"title":"联调草稿","id":id,"status":"draft","author":"author"}])
    );
    assert_eq!(
        other.envelope("GET", "articles", Null, 200)["meta"]["total"],
        0
    );
    other.call("GET", &path, Null, 404);
    other.call("PATCH", &path, json!({"title":"越权"}), 404);
    other.call("DELETE", &path, Null, 404);
    author.call("PATCH", &path, json!({"status":"published"}), 422);
    author.call("PATCH", &path, json!({"title":"联调修改"}), 200);
    assert_eq!(editor.call("GET", &path, Null, 200)["title"], "联调修改");
    assert_eq!(
        editor.call("GET", &path, Null, 200)["content"],
        "正文仅详情可读"
    );
    author.call("POST", &action, json!({}), 403);
    editor.call("POST", &action, json!({}), 200);
    assert_eq!(author.call("GET", &path, Null, 200)["status"], "published");
    let bulk = "articles/bulk/publish";
    let pending = ["批量草稿甲", "批量草稿乙"].map(|title| {
        author.call("POST", "articles", draft(title), 201)["id"]
            .as_u64()
            .unwrap()
    });
    author.call("POST", bulk, json!({"ids":pending}), 403);
    editor.call("POST", bulk, json!({"ids":[pending[0],999999]}), 404);
    assert_eq!(
        author.call("GET", &format!("articles/{}", pending[0]), Null, 200)["status"],
        "draft"
    );
    assert_eq!(
        editor.call("POST", bulk, json!({"ids":pending}), 200)["ids"],
        json!(pending)
    );
    for key in pending {
        let item = format!("articles/{key}");
        assert_eq!(author.call("GET", &item, Null, 200)["status"], "published");
        author.call("DELETE", &item, Null, 200);
    }
    let roles = admin.call("GET", "roles", Null, 200);
    let role = roles
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == "编辑")
        .unwrap();
    let target = format!("roles/{}", role["id"]);
    let mut reduced = role["abilities"].as_array().unwrap().clone();
    let count = reduced.len();
    reduced.retain(|v| v != "article.publish");
    assert!(reduced.len() < count);
    admin.call(
        "PUT",
        &target,
        json!({"name":"编辑","abilities":reduced}),
        200,
    );
    editor.call("POST", "articles/1/actions/publish", json!({}), 403);
    editor.call("POST", bulk, json!({"ids":[1]}), 403);
    assert_eq!(
        author.call("GET", "articles/1", Null, 200)["status"],
        "draft"
    );
    admin.call(
        "PUT",
        &target,
        json!({"name":"编辑","abilities":role["abilities"]}),
        200,
    );
    author.call("DELETE", &path, Null, 200);
    author.call("GET", &path, Null, 404);
    for mut session in [admin, author, other, editor] {
        session.call("POST", "logout", json!({}), 204);
        session.call("GET", "me", Null, 401);
    }
}
#[test]
fn article_resources() {
    let mut host = Article::prepare("admin-api");
    generate(&host);
    for (feature, custom) in [
        ("admin-api", false),
        ("admin", false),
        ("admin", true),
        ("admin-api", true),
    ] {
        if custom && feature == "admin" {
            host.customize();
            conflict(&host, true);
        }
        host.bin = build(&host.root, &[feature]);
        let spec = host.spec();
        let schema = &spec["paths"]["/articles"]["post"]["requestBody"]["content"]["application/json"]
            ["schema"];
        let names = schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        assert_eq!(names, BTreeSet::from(["title", "content"]));
        assert_eq!(schema["properties"]["title"]["maxLength"], 100);
        host.artisan(&["admin:user", "1"], true);
        let server = http::Server::launch(
            host.command()
                .env("APP_ENV", if custom { "production" } else { "local" })
                .env("APP_DEBUG", "false"),
        );
        assert_eq!(server.send("GET", "/up", "*/*", None).status(), 200);
        preview(&host, &server, !custom, feature == "admin");
        if custom {
            review(&server);
            let client = PathBuf::from(std::env::var_os("ADMIN_CLIENT_DIR").unwrap());
            let port = server.address.port();
            let consumer = include_str!("../../admin/client.mts").replace(
                "http://localhost:18753/service",
                &format!("http://127.0.0.1:{port}/api"),
            );
            typescript::verify(&client, port, spec.to_string().as_bytes(), &consumer, &[]);
        } else {
            standard(&host, &server);
        }
        println!("{feature} 文章定制={custom} 通过");
    }
    host.bin = build(&host.root, &[]);
    assert!(
        !host
            .artisan(&["list"], true)
            .contains("make:admin-resource")
    );
    assert!(
        !host
            .artisan(&["route:list"], true)
            .contains("admin/v1/articles")
    );
}
