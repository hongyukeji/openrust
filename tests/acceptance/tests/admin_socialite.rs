//! 只向隔离的 Fortify 测试宿主加入后台 Provider，复用本机 OAuth 协议和迁移夹具。
use acceptance::{Scratch, cargo, run, source};
use std::{fs, io::Write, path::Path};
fn replace(path: &Path, needle: &str, value: &str) {
    let text = fs::read_to_string(path).unwrap();
    assert_eq!(text.matches(needle).count(), 1, "{}", path.display());
    fs::write(path, text.replace(needle, value)).unwrap();
}
#[test]
fn admin_oauth() {
    let tmp = Scratch::new("admin-socialite");
    let root = tmp.application(&source());
    let pkg = root.join("vendor/openrust-fortify");
    replace(
        &pkg.join("Cargo.toml"),
        "[dev-dependencies]",
        r#"[dev-dependencies]
openrust-activitylog = { path = "../openrust-activitylog" }
openrust-settings = { path = "../openrust-settings" }
openrust-admin = { path = "../openrust-admin", default-features = false, features = ["ui", "activitylog", "settings", "sanctum"] }"#,
    );
    replace(
        &pkg.join("tests/starter_ui.rs"),
        ".with_providers(vec![",
        ".with_providers(openrust_activitylog::package_providers()).with_providers(openrust_settings::package_providers()).with_providers(openrust_admin::package_providers()).with_providers(vec![",
    );
    let mut test = fs::OpenOptions::new()
        .append(true)
        .open(pkg.join("tests/starter_ui/socialite.rs"))
        .unwrap();
    writeln!(
        test,
        "\n{}",
        include_str!("../../fixtures/admin/socialite.rs")
    )
    .unwrap();
    drop(test);
    // 动态增加的三个 dev-dependencies 只更新临时副本的锁文件，运行前确认发现了目标。
    let mut cmd = cargo();
    match (
        std::env::var_os("REQUIRE_MYSQL"),
        std::env::var_os("REQUIRE_POSTGRES"),
    ) {
        (Some(_), None) => {
            cmd.env("USER_KIT_DATABASE", "mysql").env(
                "USER_KIT_DATABASE_URL",
                std::env::var_os("TEST_MYSQL_URL").unwrap(),
            );
        }
        (None, Some(_)) => {
            cmd.env("USER_KIT_DATABASE", "pgsql").env(
                "USER_KIT_DATABASE_URL",
                std::env::var_os("TEST_POSTGRES_URL").unwrap(),
            );
        }
        (None, None) => {
            cmd.env("USER_KIT_DATABASE", "sqlite")
                .env_remove("USER_KIT_DATABASE_URL");
        }
        _ => panic!("一次只能使用一种隔离数据库"),
    }
    cmd.current_dir(&root)
        .env("ADMIN_CHECK", root.join("tests/admin/socialite.mjs"))
        .env("ADMIN_TOKEN_CHECK", root.join("tests/admin/sanctum.mjs"))
        .args([
            "test",
            "--offline",
            "-p",
            "openrust-fortify",
            "--features",
            "socialite",
            "--test",
            "starter_ui",
            "--",
            "socialite::admin_browser_",
            "--test-threads=1",
            "--nocapture",
        ]);
    let log = tmp.path().join("report");
    assert!(run(cmd.stdout(fs::File::create_new(&log).unwrap()), 600).success());
    let result = fs::read_to_string(log).unwrap();
    println!("{result}");
    for case in [
        "admin_browser_socialite",
        "admin_browser_socialite_cycle",
        "admin_browser_sanctum",
    ] {
        assert!(result.contains(&format!("test socialite::{case} ... ok")));
    }
    assert!(result.contains("test result: ok. 3 passed; 0 failed; 0 ignored;"));
}
