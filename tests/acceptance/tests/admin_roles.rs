//! 真实双实例、角色与生成客户端的授权边界。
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
use session::Session;
#[path = "admin/typescript.rs"]
mod typescript;
use serde_json::{Value, json};
use std::{env, path::PathBuf, sync::Mutex};

fn verify(driver: &'static str) {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|err| err.into_inner());
    let client =
        PathBuf::from(env::var_os("ADMIN_CLIENT_DIR").expect("请安装隔离 TypeScript 客户端工具"));
    let features = ["blog", "forum"];
    let bin = build(&source(), &features);
    let tmp = Scratch::new("role-contract");
    let mut host = Host::new(tmp.path().join("site"), driver);
    host.check(&bin, &features, &json!({}));
    let db = &host.db;
    db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Peer','peer@example.test',password FROM users WHERE id=1");
    let a = host.launch(&bin);
    let b = host.launch(&bin);
    let mut admin = Session::login(&a, "admin");
    let role = admin.call(
        "POST",
        "roles",
        json!({"name":"Review desk","abilities":["admin.access"]}),
        201,
    )["id"]
        .as_i64()
        .unwrap();
    db.fixture_write(&format!(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES ({role},'old.review')"
    ));
    let spec = host.artisan(&bin, &["admin:openapi"]);
    let check =
        |source: &str| typescript::verify(&client, b.address.port(), spec.as_bytes(), source, &[]);
    for account in [1, 2] {
        db.fixture_write(&format!(r#"INSERT INTO notifications(id,type,notifiable_type,notifiable_id,data,created_at) VALUES ('00000000-0000-4000-8000-{account:012}','client.fixture','openrust.admin',{account},'{{"title":"Inbox"}}','2026-12-20 00:00:00')"#));
    }
    check(include_str!("../../admin/inbox_client.mts"));
    assert_eq!(
        admin.call(
            "GET",
            "notifications?unread=1&type=client.fixture",
            Value::Null,
            200
        ),
        json!([])
    );
    assert_eq!(db.column("SELECT notifiable_id FROM notifications WHERE type='client.fixture' AND read_at IS NULL"),["2"]);
    admin.call("GET", "me/activity?actor=2", Value::Null, 422);
    check(include_str!("../../admin/dictionary_client.mts"));
    let dictionaries = admin.call("GET", "dashboard/dictionaries", Value::Null, 200);
    let [dictionary] = dictionaries["items"].as_array().unwrap().as_slice() else {
        panic!("应仅有一份字典")
    };
    let [discussion, question] = dictionary["entries"].as_array().unwrap().as_slice() else {
        panic!("应有两个词条")
    };
    assert_eq!(dictionary["revision"], 2);
    assert_eq!(discussion["value"], "discussion");
    assert_eq!(question["enabled"], false);
    assert_eq!(question["hant"], "問答");
    assert_eq!(question["color"], "#006688");
    let schema = admin.call("GET", "schemas/forum-topics?locale=en", Value::Null, 200);
    let kind = &schema["form"]["properties"]["kind"];
    assert_eq!(kind["enum"], json!(["discussion"]));
    assert_eq!(kind["x-enum-labels"], json!(["Community"]));
    admin.call(
        "POST",
        "forum-topics",
        json!({"title":"Rejected","content":"Example","kind":"question"}),
        422,
    );
    check(include_str!("../../admin/organization_client.mts"));
    let directory = admin.call("GET", "organization", Value::Null, 200);
    let [company] = directory["companies"].as_array().unwrap().as_slice() else {
        panic!("应仅有一家公司")
    };
    assert_eq!(company["is_default"], true);
    for key in ["departments", "positions"] {
        assert_eq!(directory[key], json!([]));
    }
    for sql in [
        "SELECT user_id FROM admin_assignments",
        "SELECT role_id FROM admin_role_users WHERE user_id=2",
    ] {
        assert!(db.column(sql).is_empty());
    }
    let builtin = db.column("SELECT id FROM admin_roles WHERE name='administrator'");
    let [builtin] = builtin.as_slice() else {
        panic!("应仅有一个内置角色")
    };
    let users = |role: &str| {
        db.column(&format!(
            "SELECT user_id FROM admin_role_users WHERE role_id={role}"
        ))
    };
    assert_eq!(users(builtin), ["1"]);
    check(include_str!("../../admin/role_client.mts"));
    assert_eq!(
        db.column(&format!(
            "SELECT ability FROM admin_role_permissions WHERE role_id={role}"
        )),
        ["admin.access"]
    );
    let mut added = Session::login(&b, "added");
    added.call("GET", "roles/members", Value::Null, 403);
    let lookup = |admin: &mut Session<'_>| {
        admin.envelope(
            "POST",
            "roles/members/lookup",
            json!({"login":"added@example.test"}),
            200,
        )
    };
    let member = lookup(&mut admin);
    let [record] = member["data"]["items"].as_array().unwrap().as_slice() else {
        panic!("应仅找到一名成员")
    };
    assert_eq!(record["name"], "Added");
    assert_eq!(record["status"], "granted");
    let member = record["id"].as_i64().unwrap();
    for actor in [&mut admin, &mut added] {
        actor.call(
            "DELETE",
            &format!("roles/{builtin}/users/1"),
            Value::Null,
            403,
        );
        actor.call("DELETE", &format!("roles/{builtin}"), Value::Null, 403);
    }
    admin.call("PUT", "roles/members/1/suspension", Value::Null, 403);
    assert_eq!(users(builtin), ["1"]);
    admin.call("GET", "me", Value::Null, 200);
    db.fixture_write(&format!(
        "INSERT INTO blog_articles(author_id,title,content) VALUES({member},'Author draft','Note')"
    ));
    db.fixture_write(&format!("INSERT INTO forum_topics(author_id,title,content,kind) VALUES({member},'My topic','Reply','discussion')"));
    admin.call(
        "DELETE",
        &format!("roles/{role}/users/{member}"),
        Value::Null,
        204,
    );
    added.call("GET", "me", Value::Null, 403);
    assert_eq!(lookup(&mut admin)["meta"]["total"], 0);
    assert!(users(&role.to_string()).is_empty());
    assert_eq!(
        db.column(&format!("SELECT email FROM users WHERE id={member}")),
        ["added@example.test"]
    );
    for (table, title, content) in [
        ("blog_articles", "Author draft", "Note"),
        ("forum_topics", "My topic", "Reply"),
    ] {
        assert_eq!(
            db.column(&format!(
                "SELECT title FROM {table} WHERE author_id={member} AND content='{content}'"
            )),
            [title]
        );
    }
    assert_eq!(
        admin.call("GET", "permissions", Value::Null, 200)["stale"],
        json!([])
    );
    admin.call("DELETE", &format!("roles/{role}"), Value::Null, 204);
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
