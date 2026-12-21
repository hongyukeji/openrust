//! 菜单链接只接受宿主目标，在独占数据库上验证排序、移除、重装和撤权。
#[path = "admin/configured.rs"]
mod configured;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
mod site;
use acceptance::{Scratch, build, run, source};
use serde_json::{Value, json};
use std::process::Command;

#[test]
fn menu_links_follow_the_host_and_current_permissions() {
    let source = source();
    let binary = build(&source, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("admin-menus");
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
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    let mut command = configured::application(root, app, |admin| {
        admin["menu_depth"] = json!(6);
        admin["menu_links"] = json!({
            "docs":{"label":"Reference","url":"https://docs.example.test/manual","ability":"admin.media.view"},
            "site":{"label":"Visit site","route":"home"},
            "old":{"label":"Disabled","route":"retired.module"},
            "ambiguous":{"label":"Conflict","route":"home","url":"https://docs.example.test/"},
            "unsafe":{"label":"Unsafe","url":"javascript:void(0)"},
            "schemeless":{"label":"Invalid","url":"//example.test/path"},
            "user":{"label":"Invalid","url":"https://docs.example.test@untrusted.example.test"},
            "plain":{"label":"Invalid","url":"http://docs.example.test/"},
            "invalid":{"label":"Invalid","url":"https://docs.example.test\\@untrusted.example.test"}
        });
    });
    let server = http::Server::launch(&mut command);
    let mut browser = Command::new("node");
    browser
        .current_dir(source)
        .arg("tests/admin/menus.mjs")
        .arg(format!("http://{}", server.address));
    assert!(run(&mut browser, 120).success());
    let stored = || {
        db.column("SELECT resource FROM admin_menus WHERE resource LIKE 'link:%' ORDER BY position")
    };
    assert_eq!(stored(), ["link:site"]);
    let mut user = session::Session::login(&server, "admin");
    let links = |user: &mut session::Session<'_>| {
        user.call("GET", "menus", Value::Null, 200)
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["href"].is_string())
            .cloned()
            .collect::<Vec<_>>()
    };
    let hidden = links(&mut user)
        .into_iter()
        .find(|i| i["resource"] == "link:docs")
        .unwrap();
    assert_eq!(hidden["unplaced"], true);
    let mut docs = hidden.clone();
    docs["unplaced"] = false.into();
    let update = json!({"items":[docs],"original":[hidden]});
    let role = db.column("SELECT id FROM admin_roles WHERE name='administrator'")[0]
        .parse::<i64>()
        .unwrap();
    let revoke = |key: &str| {
        db.fixture_write(&format!(
            "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{key}'"
        ))
    };
    revoke("admin.media.view");
    assert_eq!(links(&mut user).len(), 1);
    user.call("PUT", "menus", update.clone(), 403);
    db.fixture_write(&format!(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES ({role},'admin.media.view')"
    ));
    user.call("PUT", "menus", update.clone(), 204);
    user.call("PUT", "menus", update.clone(), 409);
    assert_eq!(stored().len(), 2);
    // 同一会话撤权后，角色页保留，用户和分组派生页不再可见或可写。
    revoke("admin.users.manage");
    let menus = user.call("GET", "menus?pages=1", Value::Null, 200);
    let keys = menus.as_array().unwrap();
    assert!(keys.iter().any(|m| m["resource"] == "roles"));
    for key in ["@members", "@groups"] {
        assert!(!keys.iter().any(|m| m["resource"] == key));
        user.call(
            "PUT",
            "menus",
            json!({"items":[{"resource":key,"label":"Members"}]}),
            403,
        );
    }
    user.call("GET", "roles/members", Value::Null, 403);
    revoke("admin.menus.manage");
    user.call("PUT", "menus", update, 403);
    revoke("admin.media.view");
    assert_eq!(links(&mut user).len(), 1);
    assert_eq!(stored().len(), 2);
    println!("{driver} 菜单保留、重装和会话撤权通过");
}

#[test]
fn catalog_bookmarks_require_visible_authorized_pages() {
    let source = source();
    let binary = build(&source, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("admin-catalog");
    let root = scratch.path();
    let db = db::Database::new("sqlite", root);
    let app = || {
        let mut cmd = site::command(&binary, root);
        db.configure(&mut cmd);
        cmd
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    let server = http::Server::launch(&mut app());
    let check = |membership| {
        let mut browser = Command::new("node");
        browser
            .current_dir(&source)
            .arg("tests/admin/catalog.mjs")
            .arg(format!("http://{}", server.address))
            .arg(membership);
        assert!(run(&mut browser, 90).success());
    };
    check("allowed");
    db.fixture_write("DELETE FROM admin_role_permissions WHERE ability='admin.users.manage'");
    check("revoked");
}
