//! 在独立应用进程间验证管理资源写入、授权与事务，不读取开发库。
#[path = "../../support/redis_service.rs"]
pub mod cache;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/dynamodb_local.rs"]
mod dynamodb_local;
#[path = "admin/export.rs"]
mod export;
#[path = "admin/host.rs"]
mod host;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;
use db::Database;
use serde_json::{Value, Value::Null, json};
use session::Session;
use std::{sync::Barrier, thread};

fn one(db: &Database, sql: &str) -> String {
    let [value]: [String; 1] = db.column(sql).try_into().expect("应当仅返回一行");
    value
}
fn updated(input: &Value, changes: Value) -> Value {
    let mut out = input.clone();
    let Value::Object(fields) = changes else {
        panic!("需要对象字段")
    };
    out.as_object_mut().unwrap().extend(fields);
    out
}
fn race(
    clients: [&Session; 2],
    method: &str,
    paths: [&str; 2],
    changes: [Value; 2],
    success: u16,
    conflicts: &[u16],
) -> Value {
    let start = Barrier::new(2);
    let submit = |i: usize| {
        start.wait();
        clients[i]
            .request(method, paths[i], changes[i].clone())
            .status()
    };
    let statuses = thread::scope(|s| {
        let other = s.spawn(|| submit(1));
        [submit(0), other.join().unwrap()]
    });
    assert_eq!(
        statuses.iter().filter(|&&status| status == success).count(),
        1,
        "{paths:?} {statuses:?}"
    );
    let winner = usize::from(statuses[1] == success);
    assert!(
        conflicts.contains(&statuses[1 - winner]),
        "{paths:?} {statuses:?}"
    );
    changes.into_iter().nth(winner).unwrap()
}
#[path = "admin/databases/menus.rs"]
mod menus;
#[path = "admin/databases/trash.rs"]
mod trash;
fn revision(id: u64, n: u64) -> Value {
    json!({"versions":{(id.to_string()):n}})
}
fn insert(client: &mut Session, resource: &str, body: Value) -> u64 {
    client.call("POST", resource, body, 201)["id"]
        .as_u64()
        .unwrap()
}
fn get(client: &mut Session, path: &str) -> Value {
    client.call("GET", path, Null, 200)
}
#[path = "admin/databases/children.rs"]
mod children;
#[path = "admin/databases/files.rs"]
mod files;
#[path = "admin/databases/selects.rs"]
mod selects;
#[path = "admin/databases/tree.rs"]
mod tree;
fn fields(value: &Value, names: &[&str]) {
    let object = value.as_object().unwrap();
    assert_eq!(object.len(), names.len());
    for name in names {
        assert!(object.contains_key(*name), "缺少 {name}");
    }
}
fn ids(value: &Value) -> Vec<u64> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_u64().unwrap())
        .collect()
}
#[path = "admin/databases/access.rs"]
mod access;
#[path = "admin/databases/history.rs"]
mod history;
#[path = "admin/databases/search.rs"]
mod search;
#[path = "admin/databases/summary.rs"]
mod summary;
fn role_fields(row: &Value) -> Value {
    ["name", "code", "description", "abilities"]
        .into_iter()
        .map(|key| (key.to_owned(), row.get(key).unwrap().clone()))
        .collect()
}
use std::{
    path::{Path, PathBuf},
    process::Command,
};
#[path = "admin/modes.rs"]
pub mod modes;
struct Site {
    host: modes::Host,
    bin: PathBuf,
}
impl std::ops::Deref for Site {
    type Target = modes::Host;
    fn deref(&self) -> &Self::Target {
        &self.host
    }
}
impl Site {
    fn command(&self) -> Command {
        self.host.command(&self.bin)
    }
    fn cli(&self, args: &[&str]) -> String {
        self.host.artisan(&self.bin, args)
    }
    fn sessions(&self, encrypted: bool) -> http::Server {
        http::Server::launch(
            self.command()
                .env("SESSION_DRIVER", "database")
                .env("SESSION_ENCRYPT", encrypted.to_string())
                .env("CACHE_STORE", "array"),
        )
    }
}
fn on<'a>(client: &Session, server: &'a http::Server) -> Session<'a> {
    Session {
        server,
        cookies: client.cookies.clone(),
        token: client.token.clone(),
        prefix: client.prefix,
    }
}
const PASSWORD: &str = "admin-session-fixture";
#[path = "admin/configured.rs"]
mod configured;
#[path = "admin/databases/devices.rs"]
mod devices;
#[path = "admin/databases/dynamodb.rs"]
mod dynamodb;
#[path = "admin/databases/language_lines.rs"]
mod language_lines;
#[path = "admin/databases/maintenance.rs"]
mod maintenance;
#[path = "admin/media.rs"]
mod media;
#[path = "admin/databases/members.rs"]
mod members;
#[path = "admin/databases/migrations.rs"]
mod migrations;
#[path = "admin/databases/organization.rs"]
mod organization;
#[path = "admin/databases/pennant.rs"]
mod pennant;
#[path = "admin/databases/roles.rs"]
mod roles;

use acceptance::{Scratch, build, source, target_dir};
use std::{env, fs, sync::Mutex};
static LOCK: Mutex<()> = Mutex::new(());

fn verify(driver: &'static str, mode: &str, binary: &Path) {
    let tmp = Scratch::new("admin-databases");
    let host = modes::Host::new(tmp.path().join("app"), driver);
    let bin = host.root.join(binary.file_name().unwrap());
    if fs::hard_link(binary, &bin).is_err() {
        fs::copy(binary, &bin).unwrap();
    }
    let site = Site { host, bin };
    let db = &site.db;
    let modules = mode != "core";
    site.migrate(modules);
    devices::single(&site);
    devices::deadline(&site);
    maintenance::check(&site, "file", "file", None);
    maintenance::check(&site, "cache", "database", None);
    if mode == "complete" {
        let redis = cache::redis8(15);
        maintenance::check(
            &site,
            "cache",
            "redis",
            Some(&format!("redis://{}", redis.address(6379))),
        );
    }
    let siblings = {
        let first = site.launch(&site.bin);
        let second = site.launch(&site.bin);
        let mut client = Session::login(&first, "admin");
        members::logins(&mut client, &second);
        let role = insert(
            &mut client,
            "roles",
            json!({"name":"验收角色","abilities":["admin.access","admin.media.view"]}),
        );
        let mut peer = Session::login(&second, "admin");
        menus::check(&mut client, &mut peer, db);
        let member = members::register(&mut client, &mut peer, role, db);
        let mut created = Session::login(&second, "new");
        access::groups(
            &mut client,
            &mut Session::login(&second, "admin"),
            &mut created,
            db,
            role,
            modules,
        );
        members::suspend(&mut client, &mut created, member, role, &site, true);
        let grant = format!("roles/{role}/users/2");
        client.call("PUT", &grant, json!({}), 204);
        let mut writer = Session::login(&first, "writer");
        writer.server = &second;
        organization::initial(&mut client, &mut writer, role, &site);
        let mut peer = Session::login(&second, "admin");
        let siblings = organization::transfer(
            &mut client,
            &mut peer,
            &mut writer,
            &site,
            role,
            member,
            modules,
        );
        files::avatar(&mut client, &mut peer, &mut writer, role, db);
        if modules {
            files::check(&mut client, &mut peer, db);
            trash::check(&mut client, &mut peer, db);
            children::limits(&mut client, &mut peer, db);
            children::check(&mut client, &mut peer, db);
            tree::check(&mut client, &mut peer, db, "blog-categories");
            if site.tables().iter().any(|name| name == "cms_sections") {
                tree::check(&mut client, &mut peer, db, "cms-sections");
            }
            selects::check(&mut client, &mut peer, db);
            history::check(&mut client, &mut peer, db);
            search::check(&mut client, &mut peer, db);
        }
        if mode == "linked" {
            summary::linked(&mut client, &mut peer);
        }
        if mode == "protected" {
            summary::protected(&mut client, &mut peer, db);
        }
        client.call("DELETE", &grant, Null, 204);
        writer.call("GET", "me", Null, 403);
        client.call("DELETE", "media/1", Null, 204);
        assert_eq!(one(db, "SELECT COUNT(*) FROM admin_media"), "0");
        db.fixture_write("DELETE FROM admin_role_users");
        client.call("GET", "me", Null, 403);
        siblings
    };
    siblings.finish(&site);
}
fn exercise(case: &str, mode: &str) {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let src = source();
    if env::var("DATABASE_SESSION_FIXTURE_CASE").as_deref() == Ok(case) {
        let bin = target_dir()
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
        return verify(driver, mode, &bin);
    }
    let file = src.join("modules/blog/src/admin/resources/articles.rs");
    let _model = match mode {
        "linked" => Some(host::HostFile::edit(
            file,
            &[(
                r#".writable("nullable|string|max:500")"#,
                r#".writable("nullable|required_if:title,Special|string|max:500")"#,
            )],
        )),
        "protected" => Some(host::HostFile::edit(
            file,
            &[(
                "impl Resource for Articles {",
                "impl Resource for Articles {\n    const PROTECTED_FIELDS: &'static [&'static str] = &[\"summary\"];",
            )],
        )),
        _ => None,
    };
    let features: &[&str] = match mode {
        "core" => &["admin-api"],
        "complete" => &["admin", "blog", "forum", "cms", "redis"],
        "linked" | "protected" => &["admin-api", "blog", "forum", "cms"],
        _ => unreachable!(),
    };
    let bin = build(&src, features);
    verify("sqlite", mode, &bin);
    for engine in ["mysql", "postgres"] {
        db::isolated(case, engine, || unreachable!());
    }
}
#[test]
fn core() {
    exercise("core", "core");
}
#[test]
fn complete() {
    exercise("complete", "complete");
}
#[test]
fn protected_summary() {
    exercise("protected_summary", "protected");
}
#[test]
fn linked_summary() {
    exercise("linked_summary", "linked");
}
