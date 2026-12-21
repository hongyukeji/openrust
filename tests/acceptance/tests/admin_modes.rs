//! 后台资源表、菜单和权限按模式装配；独立 API 和内置界面共用同一站点。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "admin/modes.rs"]
mod modes;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;
use acceptance::{Scratch, build, source};
use modes::Host;
use serde_json::{Value, json};
use session::Session;
use std::{fs, path::Path, sync::Mutex};
static LOCK: Mutex<()> = Mutex::new(());

#[test]
fn modes() {
    let _guard = LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let tmp = Scratch::new("admin-matrix");

    let mut shared = Host::new(tmp.path().join("shared"), "sqlite");
    let modules = ["blog", "cms", "forum"];
    let mut matrix = vec![vec![], vec!["admin-api"]];
    for ui in [false, true] {
        for n in 0..=3 {
            for bits in 0..8_u32 {
                if bits.count_ones() != n || (!ui && bits == 0) {
                    continue;
                }
                let mut features = Vec::new();
                if ui {
                    features.push("admin");
                }
                for (bit, name) in modules.iter().enumerate() {
                    if bits & (1 << bit) != 0 {
                        features.push(*name);
                    }
                }
                matrix.push(features);
            }
        }
    }
    assert_eq!(matrix.len(), 17);
    matrix.extend([vec!["admin"], vec!["admin", "blog", "cms", "forum"]]);
    for (index, features) in matrix.iter().enumerate() {
        let mode = features.join(",");
        let mut command = vec!["build", "-p", "openrust"];
        if !mode.is_empty() {
            command.extend(["--features", &mode]);
        }
        let started = std::time::Instant::now();
        let bin = artifacts::binary(&artifacts::build(&command), "main");
        println!(
            "构建 {features:?} {:.2?} {} bytes",
            started.elapsed(),
            bin.metadata().unwrap().len()
        );
        let mut fresh;
        let host = if index >= 16 {
            &mut shared
        } else {
            fresh = Host::new(tmp.path().join(format!("fresh-{index}")), "sqlite");
            &mut fresh
        };
        // 读取刚编译的应用清单。下面验证开关的独立站点不携带源码。
        let catalog = tmp.path().join(format!("catalog-{index}"));
        let app = source();
        let result = acceptance::run(
            std::process::Command::new(&bin)
                .current_dir(&app)
                .env("APP_BASE_PATH", &app)
                .args(["artisan", "module:list"])
                .stdout(fs::File::create_new(&catalog).unwrap()),
            60,
        );
        assert!(result.success());
        let catalog = fs::read_to_string(catalog).unwrap();
        for module in modules {
            let enabled = features.contains(&module);
            assert!(
                catalog.contains(&format!("{module}: 默认启用=false 已编译={enabled}")),
                "{catalog}"
            );
        }
        host.check(&bin, features, &Value::Null);
        public_routes(host, &bin, features);
        println!("{index} {features:?} 通过");
    }
}
// 前台路由随业务模块装配。访客只能看公开内容，后台资源仍需独立鉴权。
fn public_routes(host: &Host, binary: &Path, features: &[&str]) {
    // CMS 后台可独立使用。启用前台仍需同时编译模块和打开网站开关。
    {
        let private = http::Server::launch(host.command(binary).env_remove("CMS_WEB"));
        assert_eq!(private.send("GET", "/cms", "text/html", None).status(), 404);
    }
    let server = http::Server::launch(host.command(binary).env("CMS_WEB", "true"));
    for (module, resource) in modes::RESOURCES {
        let enabled = features.contains(&module);
        let response = server.send("GET", &format!("/{module}"), "text/html", None);
        assert_eq!(
            response.status(),
            if enabled { 200 } else { 404 },
            "{module} {features:?}"
        );
        if enabled {
            assert!(
                response
                    .header("content-type")
                    .unwrap()
                    .starts_with("text/html")
            );
            assert!(!response.body.contains("保留正文"), "不应公开未发布正文");
        }
        let api = server.send(
            "GET",
            &format!("/api/admin/v1/{resource}"),
            "application/json",
            None,
        );
        assert_eq!(
            api.status(),
            if enabled { 401 } else { 404 },
            "{resource} {features:?}"
        );
    }
}

fn compare(host: &Host, full: &Path, pure: &Path) {
    let spec: Value = serde_json::from_str(&host.artisan(pure, &["admin:openapi"])).unwrap();
    let paths = &spec["paths"];
    let data = &paths["/dashboard"]["get"]["responses"]["200"]["content"]["application/json"]["schema"]
        ["properties"]["data"];
    assert_eq!(data["required"], json!(["counts", "links"]));
    assert_eq!(
        data["properties"]["versions"]["required"],
        json!(["framework", "admin"])
    );
    for (path, assignment) in [("/audit", true), ("/me/activity", false)] {
        let params = paths[path]["get"]["parameters"].as_array().unwrap();
        assert_eq!(params.iter().any(|p| p["name"] == "assignment"), assignment);
        assert!(params.iter().any(|p| p["name"] == "module"));
    }
    let ui = host.launch(full);
    let api = host.launch(pure);
    let db = &host.db;
    let id = |sql: &str| {
        let rows = db.column(sql);
        assert_eq!(rows.len(), 1);
        rows[0].parse::<i64>().unwrap()
    };
    let role = id("SELECT id FROM admin_roles WHERE name='administrator'");
    db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Other','other@example.test',password FROM users WHERE id=1");
    let other = id("SELECT id FROM users WHERE email='other@example.test'");
    db.fixture_write(&format!(
        "INSERT INTO admin_role_users(role_id,user_id) VALUES({role},{other})"
    ));
    let mut clients = [&ui, &api].map(|s| Session::login(s, "admin"));
    let mut outsiders = [&ui, &api].map(|s| Session::login(s, "other"));
    let resource = "blog-articles";
    let draft = |c: &mut Session<'_>, title: &str| {
        c.call(
            "POST",
            resource,
            json!({"title":title,"content":"Body"}),
            201,
        )["id"]
            .as_i64()
            .unwrap()
    };
    let [left, right] = clients.each_mut().map(|c| {
        c.envelope("POST", resource, json!({"title":"","content":"Body"}), 422)["errors"].take()
    });
    assert_eq!(left, right);
    assert!(left.get("title").is_some());
    let key = draft(&mut clients[0], "Parity A");
    let second = draft(&mut clients[1], "Parity B");
    let hidden = draft(&mut outsiders[0], "Parity C");
    let listing = "blog-articles?search=Parity&sort=title&per_page=1&page=";
    for (page, expected) in [(1, key), (2, second)] {
        let [left, right] = clients
            .each_mut()
            .map(|c| c.envelope("GET", &format!("{listing}{page}"), Value::Null, 200));
        assert_eq!(left["meta"], right["meta"]);
        assert_eq!(
            left["meta"],
            json!({"page":page,"per_page":1,"total":2,"total_pages":2})
        );
        assert_eq!(left["data"], right["data"]);
        assert_eq!(left["data"].as_array().unwrap().len(), 1);
        assert_eq!(left["data"][0]["id"], expected);
    }
    let path = format!("{resource}/{key}");
    let restore = format!("{path}/actions/restore");
    let edit = |title: &str| json!({"title":title,"versions":{(key.to_string()):1}});
    let revision = |n: i64| json!({"source_revision":1,"versions":{(key.to_string()):n}});
    for c in &mut clients {
        c.call("GET", &format!("{resource}/{hidden}"), Value::Null, 404);
    }
    for c in &mut outsiders {
        let own = c.envelope("GET", &format!("{listing}1"), Value::Null, 200);
        assert_eq!(own["meta"]["total"], 1);
        assert_eq!(own["data"][0]["id"], hidden);
        c.call("GET", &path, Value::Null, 404);
        c.call("PATCH", &path, edit("Forbidden"), 404);
        c.call("POST", &restore, revision(1), 404);
    }
    clients[1].call("PATCH", &path, edit("Modified"), 200);
    for c in &mut clients {
        assert_eq!(c.call("GET", &path, Value::Null, 200)["title"], "Modified");
        c.call("PATCH", &path, edit("Stale"), 409);
    }
    db.fixture_write(&format!(
        "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='blog.article.restore'"
    ));
    for c in &mut clients {
        c.call("POST", &restore, revision(2), 403);
        assert_eq!(c.call("GET", &path, Value::Null, 200)["revision"], 2);
    }
    db.fixture_write(&format!(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'blog.article.restore')"
    ));
    clients[0].call("POST", &restore, revision(2), 200);
    clients[1].call("POST", &restore, revision(2), 409);
    let [a, b] = clients
        .each_mut()
        .map(|c| c.envelope("GET", &format!("{path}?blocks=1"), Value::Null, 200));
    assert_eq!(a["data"], b["data"]);
    assert_eq!(a["data"]["title"], "Parity A");
    assert_eq!(a["data"]["revision"], 3);
    assert_eq!(a["history"], b["history"]);
    assert_eq!(a["history"].as_array().unwrap().len(), 3);
    assert_eq!(a["history"][0]["action"], "restore");
    // 同一组织与文章的计数必须复用当前授权。任职是查询时的归属，不能截取全站第一页再筛选。
    for client in &mut clients {
        let summary = client.call("GET", "dashboard", Value::Null, 200);
        assert_eq!(summary["counts"][resource], 3);
        assert!(summary["versions"]["framework"].is_string());
    }
    for client in &mut outsiders {
        assert_eq!(
            client.call("GET", "dashboard", Value::Null, 200)["counts"][resource],
            1
        );
    }
    for (kind, name) in [("departments", "Editorial"), ("positions", "Editor")] {
        clients[0].call(
            "POST",
            &format!("organization/{kind}"),
            json!({"name":name}),
            201,
        );
    }
    let assignment = format!("organization/members/{other}/1/1");
    clients[0].call("PUT", &assignment, json!({}), 204);
    let query = "audit?assignment=departments%3A1&module=login";
    let actor_id = other.to_string();
    for client in &mut clients {
        let activity = client.call("GET", query, Value::Null, 200);
        let rows = activity["items"].as_array().unwrap();
        assert!(
            !rows.is_empty()
                && rows
                    .iter()
                    .all(|r| r["actor"].as_str() == Some(actor_id.as_str())
                        && r["module"] == "login")
        );
        let mine = client.call("GET", &format!("{query}&actor=1"), Value::Null, 200);
        assert_eq!(mine["items"], json!([]));
    }
    clients[1].call("DELETE", &assignment, json!({}), 204);
    assert_eq!(
        clients[0].call("GET", query, Value::Null, 200)["items"],
        json!([])
    );
    for name in ["blog-articles", "forum-topics"] {
        let [a, b] = clients
            .each_mut()
            .map(|c| c.call("GET", &format!("schemas/{name}"), Value::Null, 200));
        assert_eq!(a, b);
        assert_eq!(a["version"], 1);
        assert_eq!(a["version_column"], "revision");
    }
}
fn consumers(driver: &'static str) {
    let src = source();
    let tmp = Scratch::new("consumers");
    let mut host = Host::new(tmp.path().join("site"), driver);
    let features = ["admin", "blog", "forum"];
    let full = tmp
        .path()
        .join(format!("admin{}", std::env::consts::EXE_SUFFIX));
    fs::copy(build(&src, &features), &full).unwrap();
    let pure = build(&src, &["blog", "forum"]);
    host.check(&full, &features, &Value::Null);
    public_routes(&host, &full, &features);
    public_routes(&host, &pure, &["blog", "forum"]);
    compare(&host, &full, &pure);
}
#[test]
fn sqlite() {
    let _guard = LOCK.lock().unwrap_or_else(|err| err.into_inner());
    consumers("sqlite");
}
#[test]
fn mysql() {
    let _guard = LOCK.lock().unwrap_or_else(|err| err.into_inner());
    db::isolated("mysql", "mysql", || consumers("mysql"));
}
#[test]
fn postgres() {
    let _guard = LOCK.lock().unwrap_or_else(|err| err.into_inner());
    db::isolated("postgres", "postgres", || consumers("pgsql"));
}
