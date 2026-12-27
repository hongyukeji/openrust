//! 将文档表单和测试字段安装到隔离源码，全部用例和三库共用同一份制品。
#[path = "admin/typed/batches.rs"]
mod batches;
#[path = "../../support/redis_service.rs"]
pub mod cache;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "admin/typed/dependent.rs"]
mod dependent;
#[path = "../../support/http_fixture.rs"]
pub mod fixture;
#[path = "admin/host.rs"]
mod host;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "admin/modes.rs"]
pub mod modes;
#[path = "admin/typed/prepare.rs"]
mod prepare;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;
use acceptance::{Scratch, build, source, target_dir};
use modes::Host;
use serde_json::{Value, json};
use session::Session;
use std::{
    env,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

const FEATURES: &[&str] = &["admin", "blog", "forum"];
type Scenario = fn(&Host, &Path, &Value);
fn verify(name: &str, bin: &Path, driver: &'static str, run: Scenario) {
    let tmp = Scratch::new("typed-forms");
    let mut host = Host::new(tmp.path().join("site"), driver);
    if name == "queued_actions" {
        host.database_queue = true;
    }
    host.check(bin, FEATURES, &json!({"blog":{"formats":["pdf"]}}));
    let spec: Value = serde_json::from_str(&host.artisan(bin, &["admin:openapi"])).unwrap();
    run(&host, bin, &spec);
    println!("{driver} 通过");
}
fn exercise(name: &str, run: Scenario) {
    static LOCK: Mutex<()> = Mutex::new(());
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if env::var("DATABASE_SESSION_FIXTURE_CASE").as_deref() == Ok(name) {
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
        verify(name, &bin, driver, run);
        return;
    }
    let bin = BIN.get_or_init(|| {
        let root = source();
        let _edits = prepare::apply(&root);
        build(&root, FEATURES)
    });
    verify(name, bin, "sqlite", run);
    for engine in ["mysql", "postgres"] {
        db::isolated(name, engine, || unreachable!());
    }
}
#[test]
fn dependent_choices() {
    exercise("dependent_choices", |host, bin, spec| {
        dependent::check(&host.launch(bin), spec)
    });
}
#[test]
fn queued_actions() {
    exercise("queued_actions", batches::check);
}
#[path = "admin/typed/browser.rs"]
mod browser;
#[path = "admin/export.rs"]
mod export;
#[path = "admin/typed/schema.rs"]
mod schema;
#[path = "admin/typed/tool.rs"]
mod tool;
#[path = "admin/typescript.rs"]
mod typescript;
#[path = "admin/typed/validation.rs"]
mod validation;
#[test]
fn typed_fields() {
    exercise("typed_fields", |host, bin, spec| {
        tool::check(host, &host.launch(bin), spec);
        schema::check(spec);
        let server = host.launch(bin);
        let mut api = Session::login(&server, "admin");
        validation::check(&mut api, host);
        browser::check(host, &server, api);
    });
}
