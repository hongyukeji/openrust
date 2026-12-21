//! 在隔离副本复用 Passport 的授权码、会话和资源服务夹具。
use acceptance::{Scratch, cargo, run, source};
use std::{fs, path::Path};

fn replace(path: &Path, from: &str, to: &str) {
    let source = fs::read_to_string(path).unwrap();
    assert_eq!(
        source.matches(from).count(),
        1,
        "找不到唯一的宿主入口 {from}"
    );
    fs::write(path, source.replace(from, to)).unwrap();
}

#[test]
fn owned_clients() {
    assert_eq!(
        std::env::var("REQUIRE_MYSQL").as_deref(),
        Ok("1"),
        "请使用独立 MySQL 验收夹具"
    );
    let tmp = Scratch::new("admin-passport");
    let root = tmp.application(&source());
    let pkg = root.join("vendor/openrust-passport");
    replace(
        &pkg.join("Cargo.toml"),
        "[dev-dependencies]",
        r#"[dev-dependencies]
openrust-admin = { path = "../openrust-admin", default-features = false, features = ["passport","ui"] }"#,
    );
    let flow = pkg.join("tests/authorization_code.rs");
    replace(
        &flow,
        "Box::new(PassportServiceProvider),",
        "Box::new(PassportServiceProvider), Box::new(openrust_admin::AdminServiceProvider),",
    );
    replace(
        &flow,
        r#"t.string("email", None);"#,
        r#"t.string("email", None);
                t.string("name", None).default("Editor");"#,
    );
    replace(
        &flow,
        r#"(2, 88, "bob@test")"#,
        r#"(2, 88, "bob@test"), (3, 3, "web@test")"#,
    );
    let mut body = fs::read_to_string(&flow).unwrap();
    body.push_str(include_str!("../../fixtures/admin/passport.rs"));
    fs::write(flow, body).unwrap();
    let log = tmp.path().join("report");
    let mut cmd = cargo();
    cmd.current_dir(&root)
        .env(
            "ADMIN_PASSPORT_BROWSER",
            root.join("tests/admin/passport.mjs"),
        )
        .args([
            "test",
            "--offline",
            "-p",
            "openrust-passport",
            "--test",
            "authorization_code",
            "--",
            "admin_owned_clients",
            "--exact",
            "--nocapture",
        ]);
    let status = run(cmd.stdout(fs::File::create_new(&log).unwrap()), 600);
    let result = fs::read_to_string(log).unwrap();
    println!("{result}");
    assert!(status.success());
    assert!(result.contains("test result: ok. 1 passed; 0 failed; 0 ignored;"));
}
