//! 资源深链接须根据当前授权和唯一的记录标识恢复，不能意外打开另一条记录。
#[path = "../../support/live_http.rs"]
pub mod http;
use acceptance::{Scratch, build, run, source};
use std::process::Command;

#[test]
fn resource_links_respect_identity_and_current_permissions() {
    let source = source();
    let binary = build(&source, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("admin-links");
    let root = scratch.path();
    let database = root.join("links.sqlite");
    let db = rusqlite::Connection::open(&database).unwrap();
    let app = || {
        let mut cmd = Command::new(&binary);
        cmd.current_dir(root)
            .env("APP_BASE_PATH", root)
            .env("DB_DATABASE", &database)
            .envs([
                ("APP_ENV", "testing"),
                ("APP_KEY", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
                ("APP_URL", "http://127.0.0.1"),
                ("DB_CONNECTION", "sqlite"),
                ("DB_URL", ""),
                ("DATABASE_URL", ""),
                ("DB_PREFIX", ""),
                ("CACHE_STORE", "file"),
                ("QUEUE_CONNECTION", "sync"),
                ("BCRYPT_ROUNDS", "4"),
                ("SESSION_DRIVER", "file"),
                ("SESSION_SECURE_COOKIE", "false"),
            ]);
        cmd
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.execute("INSERT INTO users(name,email,password) VALUES ('Fixture','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')",[]).unwrap();
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    let server = http::Server::launch(&mut app());
    let mut workspace = Command::new("node");
    workspace
        .current_dir(&source)
        .arg("tests/admin/workspace.mjs")
        .arg(format!("http://{}", server.address));
    assert!(run(&mut workspace, 60).success());

    let mut check = Command::new("node");
    check
        .current_dir(&source)
        .arg("tests/admin/links.mjs")
        .arg(format!("http://{}", server.address))
        .arg(&database);
    assert!(run(&mut check, 120).success());
}
