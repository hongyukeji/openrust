//! 两套独立空站分别检查账号切换、首位管理员、作者和重新登录，避免混用限流与审计。
use super::modes::Host;
use super::{Session, http, site};
use acceptance::{Scratch, build, run, source};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value::Null, json};
use std::{fs, path::Path, process::Command};
fn browser(server: &http::Server, phase: &str, out: &Path, record: u64) {
    assert!(
        run(
            Command::new("node")
                .current_dir(source())
                .arg("tests/admin/layout.mjs")
                .arg(phase)
                .arg(format!("http://localhost:{}/admin", server.address.port()))
                .arg(out)
                .arg(record.to_string()),
            220
        )
        .success()
    );
}
fn install(path: &Path, name: &str, bin: &Path) -> Host {
    let host = Host::new(path.join(name), "sqlite");
    host.artisan(bin, &["migrate", "--force"]);
    host.db
        .fixture_write(&site::ACCOUNT.replace("Fixture", "管理员"));
    host.artisan(bin, &["admin:user", "1"]);
    host
}
fn grant(host: &Host, admin: &mut Session<'_>, edit: bool) -> u64 {
    host.db.fixture_write("INSERT INTO users(name,email,password) SELECT '作者','author@example.test',password FROM users WHERE id=1");
    let mut abilities = vec!["admin.access", "blog.article.view_any"];
    if edit {
        abilities.extend([
            "blog.article.view",
            "blog.article.create",
            "blog.article.update",
        ]);
    }
    let role = admin.call(
        "POST",
        "roles",
        json!({"name":"作者","abilities":abilities}),
        201,
    )["id"]
        .as_u64()
        .unwrap();
    admin.call("PUT", &format!("roles/{role}/users/2"), json!({}), 204);
    role
}
fn author(host: &Host, server: &http::Server, admin: &mut Session<'_>) {
    let role = grant(host, admin, true);
    let mut author = Session::login(server, "author");
    let entries = author.call("GET", "menus", Null, 200);
    let has = |name: &str| {
        entries
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["resource"] == name)
    };
    assert!(has("blog-articles") && !has("forum-topics") && !has("roles"));
    for path in ["schemas/forum-topics", "roles/members"] {
        author.call("GET", path, Null, 403);
    }
    browser(server, "author", &host.root, 0);
    admin.call("PUT",&format!("roles/{role}"),json!({"name":"作者","abilities":["admin.access","blog.article.view_any","blog.article.view"]}),200);
    browser(server, "readonly", &host.root, 0);
    author.call(
        "POST",
        "blog-articles",
        json!({"title":"拒绝","content":"只读"}),
        403,
    );
    admin.call("DELETE", &format!("roles/{role}/users/2"), json!({}), 204);
    author.call("GET", "blog-articles", Null, 403);
    assert_eq!(host.db.column("SELECT count(*) FROM blog_articles"), ["0"]);
}
fn branding(host: &Host, admin: &mut Session<'_>) -> u64 {
    let public = host.root.join("public");
    fs::create_dir_all(&public).unwrap();
    fs::write(public.join("logo.png"),STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap()).unwrap();
    for (path, values) in [
        (
            "settings/website",
            json!({"name":"山海书局","logo":"/logo.png"}),
        ),
        (
            "settings/ui_brand",
            json!({"title":"山海编辑部","logo":"/logo.png"}),
        ),
    ] {
        let original = admin.call("GET", path, Null, 200);
        admin.call(
            "PATCH",
            path,
            json!({"original":original["values"],"values":values}),
            204,
        );
    }
    let password = "Temporary-Admin9!";
    admin.call("PUT","me/password",json!({"current_password":"admin-session-fixture","password":password,"password_confirmation":password}),204);
    admin.call("GET", "me", Null, 401);
    admin.call("GET", "session", Null, 200);
    admin.call(
        "POST",
        "login",
        json!({"email":"admin@example.test","password":password}),
        200,
    );
    admin.call(
        "POST",
        "todos",
        json!({"title":"复核站点标识","priority":"urgent","status":"pending"}),
        201,
    )["id"]
        .as_u64()
        .unwrap()
}
#[test]
fn dashboard() {
    let tmp = Scratch::new("dashboard");
    {
        let server = super::launch(&super::preview_host());
        browser(&server, "preview", tmp.path(), 0);
    }
    let bin = build(&source(), &["admin", "blog", "cms", "forum"]);
    {
        let shared = install(tmp.path(), "shared", &bin);
        let server = shared.launch(&bin);
        grant(&shared, &mut Session::login(&server, "admin"), false);
        browser(&server, "appearance", &shared.root, 0);
    }
    let host = install(tmp.path(), "fresh", &bin);
    let record = {
        let server = host.launch(&bin);
        browser(&server, "fresh", &host.root, 0);
        let mut admin = Session::login(&server, "admin");
        author(&host, &server, &mut admin);
        branding(&host, &mut admin)
    };
    let ledger = || {
        host.db
            .column("SELECT migration FROM migrations ORDER BY id")
    };
    let before = ledger();
    host.artisan(&bin, &["migrate", "--force"]);
    assert_eq!(ledger(), before);
    browser(&host.launch(&bin), "restart", &host.root, record);
}
