//! 用真实历史应用升级框架和模块，检查原会话、迁移账本、页面和角色。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "admin/guide.rs"]
mod guide;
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
use acceptance::{Scratch, cargo, run, source, target_dir};
use modes::Host;
use serde_json::{Value, Value::Null, json};
use session::Session;
use std::{
    collections::BTreeSet,
    env, fs,
    path::Path,
    process::{Command, Stdio},
};

fn snapshot(repository: &Path, root: &Path, sha: &str, paths: &[&str]) {
    assert_eq!(sha.len(), 40);
    assert!(sha.bytes().all(|b| b.is_ascii_hexdigit()));
    let mut git = Command::new("git")
        .current_dir(repository)
        .args(["archive", "--format=tar", sha, "--"])
        .args(paths)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // 不保留归档时间，避免 Cargo 误认为覆盖后的模块仍然是旧源码。
    let extract = Command::new("tar")
        .args(["-xm", "-f", "-"])
        .current_dir(root)
        .stdin(git.stdout.take().unwrap())
        .status()
        .unwrap();
    assert!(git.wait().unwrap().success() && extract.success());
}

fn check_page(writer: &mut Session<'_>, menu: &Value, module: &Path, asset: &Path) {
    let entries = writer.call("GET", "menus", Null, 200);
    assert!(entries.as_array().unwrap().contains(menu));
    let schema = writer.call("GET", "schemas/briefing", Null, 200);
    let first = &schema["blocks"][0];
    assert_eq!(first["name"], "admin-editor");
    assert_eq!(first["data"], json!({"id":2}));
    let cookie = writer
        .cookies
        .values()
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    let get = |path| {
        let host = format!("localhost:{}", writer.server.address.port());
        let reply = writer.server.send_headers(
            "GET",
            path,
            "*/*",
            [("Cookie", cookie.as_str()), ("Host", host.as_str())],
        );
        assert_eq!(reply.status(), 200, "{path}");
        reply.body
    };
    let html = get("/admin/briefing");
    for marker in [
        "<title>编辑部</title>",
        r##"data-primary="#00796b""##,
        r#"data-components="/admin-components.js""#,
    ] {
        assert!(html.contains(marker), "{marker}");
    }
    for (path, file) in [
        ("/admin-components.js", module),
        ("/vendor/admin/admin.js", asset),
    ] {
        assert_eq!(get(path).as_bytes(), fs::read(file).unwrap(), "{path}");
    }
}

fn upgrade(from_module: bool) {
    let src = source();
    let repository = src
        .ancestors()
        .skip(1)
        .find(|p| p.join(".git").exists())
        .expect("请从带提交历史的仓库准备隔离源码");
    let target = env::var("ADMIN_UPGRADE_TARGET").unwrap_or_else(|_| "HEAD".into());
    let out = Command::new("git")
        .current_dir(repository)
        .args([
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{target}^{{commit}}"),
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let sha = String::from_utf8(out.stdout).unwrap();
    let start = if from_module {
        "363862bfcd361c285bea0c7a4e24dc9eb2a007c0"
    } else {
        "a431df24620558302907badef258bce19506c908"
    };
    println!("{start} -> {}", sha.trim());
    let tmp = Scratch::new("admin-upgrade");
    let root = tmp.path().join("admin-page-host");
    fs::create_dir(&root).unwrap();
    snapshot(repository, &root, start, &[]);
    guide::customize(&root, true);
    let module = root.join("public/admin-components.js");
    let originals = [
        module.clone(),
        root.join("app/briefing.rs"),
        root.join("app/mod.rs"),
        root.join("config/mod.rs"),
    ]
    .map(|p| {
        let data = fs::read(&p).unwrap();
        (p, data)
    });
    let old = root.join(if from_module {
        "modules/admin"
    } else {
        "vendor/openrust-admin"
    });
    let script = "resources/assets/admin.js";
    let original_script = fs::read(old.join(script)).unwrap();
    let host = Host::new(tmp.path().join("deploy"), "sqlite");
    fs::create_dir(host.root.join("public")).unwrap();
    fs::copy(&module, host.root.join("public/admin-components.js")).unwrap();
    let menu = json!({"resource":"briefing","label":"编辑周报","group":"内容"});
    let binary = host.root.join(format!("main{}", env::consts::EXE_SUFFIX));
    let mut retained = None;
    let mut ledger = Vec::new();
    for upgraded in [false, true] {
        if upgraded {
            fs::remove_dir_all(&old).unwrap();
            snapshot(
                repository,
                &root,
                sha.trim(),
                &["Cargo.toml", "Cargo.lock", "modules", "vendor"],
            );
            assert!(!root.join("modules/admin").exists());
            for (p, data) in &originals {
                assert_eq!(&fs::read(p).unwrap(), data, "{}", p.display());
            }
        }
        let asset = if upgraded {
            root.join("vendor/openrust-admin")
        } else {
            old.clone()
        }
        .join(script);
        if upgraded && !from_module {
            assert_ne!(fs::read(&asset).unwrap(), original_script);
        }
        let mut cmd = cargo();
        cmd.current_dir(&root)
            .args(["build", "--locked", "-p", "openrust", "--features", "admin"]);
        if !upgraded && !from_module {
            cmd.args([
                "--config",
                "profile.dev.package.openrust-routing-macros.opt-level=1",
            ]);
        }
        assert!(run(&mut cmd, 600).success());
        let staged = binary.with_extension("new");
        fs::copy(
            target_dir().join("debug").join(binary.file_name().unwrap()),
            &staged,
        )
        .unwrap();
        fs::rename(&staged, &binary).unwrap();
        assert!(host.artisan(&binary, &["route:list"]).contains("briefing"));
        if upgraded || from_module {
            let packages = host.artisan(&binary, &["package:discover"]);
            let expected = if upgraded {
                "openrust-admin"
            } else {
                "module-admin"
            };
            let actual = packages
                .split_whitespace()
                .filter(|s| matches!(*s, "openrust-admin" | "module-admin"))
                .collect::<Vec<_>>();
            assert_eq!(actual, [expected]);
        }
        host.artisan(&binary, &["migrate", "--force"]);
        if from_module {
            let rows=host.db.column("SELECT id || ':' || batch || ':' || migration FROM migrations WHERE migration LIKE '%admin%' ORDER BY id");
            if upgraded {
                assert!(rows.starts_with(&ledger));
                assert_eq!(
                    rows.len(),
                    rows.iter()
                        .map(|r| r.splitn(3, ':').nth(2).unwrap())
                        .collect::<BTreeSet<_>>()
                        .len()
                );
            } else {
                assert!(!rows.is_empty());
                ledger = rows;
            }
        }
        if !upgraded {
            host.db.fixture_write(site::ACCOUNT);
            host.db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Writer','writer@example.test',password FROM users WHERE id=1");
            host.artisan(&binary, &["admin:user", "1"]);
        }
        let server = host.launch(&binary);
        let mut admin = Session::login(&server, "admin");
        let (mut writer, role) = if upgraded {
            let (cookies, token, role) = retained.take().unwrap();
            assert_eq!(
                admin.call("GET", "dashboard", Null, 200)["links"],
                json!([])
            );
            (
                Session {
                    server: &server,
                    cookies,
                    token,
                    prefix: "/api",
                },
                role,
            )
        } else {
            admin.call("PUT", "menus", json!({"items":[menu]}), 204);
            let role = admin.call(
                "POST",
                "roles",
                json!({"name":"编辑","abilities":["admin.access","admin.pages.briefing.view"]}),
                201,
            )["id"]
                .clone();
            let role = role
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| role.to_string());
            admin.call("PUT", &format!("roles/{role}/users/2"), json!({}), 204);
            for kind in ["departments", "positions"] {
                admin.call(
                    "POST",
                    &format!("organization/{kind}"),
                    json!({"name":"编辑"}),
                    201,
                );
            }
            admin.call("PUT", "organization/members/2/1/1", json!({}), 204);
            (Session::login(&server, "writer"), role)
        };
        let mut assignment = json!({"department":1,"position":1});
        if upgraded || from_module {
            assignment["primary"] = json!(false);
        }
        assert_eq!(
            admin.call("GET", "organization?user=2", Null, 200)["assignments"],
            json!([assignment])
        );
        check_page(&mut writer, &menu, &module, &asset);
        if upgraded {
            admin.call("DELETE", &format!("roles/{role}/users/2"), Null, 204);
            writer.call("GET", "schemas/briefing", Null, 403);
        } else {
            retained = Some((writer.cookies, writer.token, role));
        }
    }
}

#[test]
fn published_page_and_legacy_module() {
    for from_module in [false, true] {
        upgrade(from_module);
    }
}
