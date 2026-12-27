//! 同一份应用制品覆盖三库，真实浏览器与纯 API 进程使用同一个隔离数据库。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/http_fixture.rs"]
pub mod fixture;
#[path = "admin/host.rs"]
mod host;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "admin/independent.rs"]
mod independent;
#[path = "admin/modes.rs"]
pub mod modes;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;
#[path = "admin/typescript.rs"]
mod typescript;
use acceptance::{Scratch, build, run, source, target_dir};
use host::HostFile;
use modes::Host;
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};

const NORMAL: &[&str] = &["admin", "blog", "forum"];
const COMPLETE: &[&str] = &["admin", "blog", "forum", "cms"];
static LOCK: Mutex<()> = Mutex::new(());

fn exchange(host: &Host, pure: &Path, index: usize, request: &fixture::Request) {
    assert_eq!(request.method, "POST");
    assert_eq!(request.uri, "/verify");
    let values: Vec<Value> = serde_json::from_slice(&request.body).unwrap();
    let args = values
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| v.as_u64().unwrap().to_string())
        })
        .collect::<Vec<_>>();
    let server = host.launch(pure);
    let spec = host.artisan(pure, &["admin:openapi"]);
    let consumer = match index {
        0 => {
            assert_eq!(args.len(), 2);
            for path in ["/admin", "/vendor/admin/admin.js"] {
                assert_eq!(server.send("GET", path, "*/*", None).status(), 404);
            }
            let api: Value = serde_json::from_str(&spec).unwrap();
            let tag = &api["paths"]["/blog-tags"]["post"]["requestBody"]["content"]["application/json"]
                ["schema"];
            assert_eq!(tag["required"], json!(["name"]));
            assert_eq!(tag["properties"]["status"]["type"], "string");
            assert_eq!(
                tag["properties"]["status"]["enum"],
                json!(["active", "disabled"])
            );
            for path in ["/blog-articles", "/blog-articles/trash"] {
                let fields = &api["paths"][path]["get"]["responses"]["200"]["content"]["application/json"]
                    ["schema"]["properties"]["data"]["items"]["properties"];
                assert_eq!(fields["cover_id"]["x-admin-media"], "image");
                assert_eq!(fields["cover_id"]["x-related-ability"], "admin.media.view");
                assert!(fields.get("attachment_ids").is_none());
            }
            include_str!("../../admin/relations_client.mts")
        }
        1 => {
            assert_eq!(args.len(), 1);
            include_str!("../../admin/cms_client.mts")
        }
        _ => panic!("额外的客户端调用"),
    };
    let client = PathBuf::from(env::var_os("ADMIN_CLIENT_DIR").unwrap());
    typescript::verify(
        &client,
        server.address.port(),
        spec.as_bytes(),
        consumer,
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
    );
}

fn verify(driver: &'static str, mode: &str, bin: &Path, pure: &Path) {
    let tmp = Scratch::new("relation-editor");
    let full = mode == "exchange";
    let mut host = Host::new(tmp.path().join("site"), driver);
    host.check(bin, if full { COMPLETE } else { NORMAL }, &json!({}));
    let server = host.launch(bin);
    let check = fixture::Fixture::new();
    let browser = || {
        let mut cmd = Command::new("node");
        cmd.current_dir(source())
            .arg("tests/admin/relations.mjs")
            .arg(server.address.port().to_string())
            .arg(tmp.path())
            .arg(mode)
            .arg(if full { check.url() } else { "-".to_owned() })
            .arg(if full { "cms" } else { "plain" });
        assert!(run(&mut cmd, 600).success());
    };
    if full {
        check.respond(
            2,
            |i, req| {
                exchange(&host, pure, i, req);
                fixture::Reply::json(json!({}))
            },
            browser,
        );
    } else {
        browser();
    }
    println!("{driver} {mode} 关系编辑器通过");
}

struct Saved(PathBuf);
impl Drop for Saved {
    fn drop(&mut self) {
        fs::remove_file(&self.0).unwrap();
    }
}

fn exercise(case: &str, mode: &str) {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let src = source();
    let pure = target_dir()
        .join("debug")
        .join(format!("relations-api{}", env::consts::EXE_SUFFIX));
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
        verify(driver, mode, &bin, &pure);
        return;
    }
    let full = mode == "exchange";
    let _saved = full.then(|| {
        let built = build(&src, &["admin-api", "blog", "forum", "cms"]);
        // 用独占工作流内的硬链接保留 API 制品，供三库子进程读取。
        // 上次进程强停可能未执行 Drop。只移除独占缓存里这个测试保留的链接。
        match fs::remove_file(&pure) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => panic!("无法回收 API 测试制品：{error}"),
        }
        fs::hard_link(built, &pure).unwrap();
        Saved(pure.clone())
    });
    let rule = match mode {
        "linked" => Some(r#".writable("nullable|required_if:title,Special|string|max:500")"#),
        "conditional" => Some(
            r#".only_when_required().writable("nullable|required_if:title,Special,Priority|required_if:content,Express|string|max:500")"#,
        ),
        "normal" | "exchange" => None,
        _ => unreachable!(),
    };
    let _model = rule.map(|value| {
        HostFile::edit(
            src.join("modules/blog/src/admin/resources/articles.rs"),
            &[(r#".writable("nullable|string|max:500")"#, value)],
        )
    });
    let bin = build(&src, if full { COMPLETE } else { NORMAL });
    verify("sqlite", mode, &bin, &pure);
    for engine in ["mysql", "postgres"] {
        db::isolated(case, engine, || unreachable!());
    }
}

#[test]
fn standard() {
    exercise("standard", "normal");
}
#[test]
fn linked_summary() {
    exercise("linked_summary", "linked");
}
#[test]
fn conditional_summary() {
    exercise("conditional_summary", "conditional");
}
#[test]
fn independent_clients() {
    exercise("independent_clients", "exchange");
}
