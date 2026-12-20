//! 在 Fortify 真实登录、资料更新和验证通知管线上核验 Admin 的账号入口。
use acceptance::{Scratch, cargo, run, source};
use std::fs;

#[test]
fn admin_profile_defers_email_changes_and_verification_to_the_host() {
    let scratch = Scratch::new("admin-profile");
    let app = scratch.application(&source());
    let package = app.join("vendor/openrust-fortify");
    // 仅在临时应用引入后台，复用套件的真实 HTTP 客户端、内存邮件和签名 URL。
    let manifest = package.join("Cargo.toml");
    let original = fs::read_to_string(&manifest).unwrap();
    assert_eq!(original.matches("[dev-dependencies]").count(), 1);
    fs::write(
        manifest,
        original.replace(
            "[dev-dependencies]",
            r#"[dev-dependencies]
openrust-admin = { path = "../openrust-admin", default-features = false }"#,
        ),
    )
    .unwrap();
    let suite = package.join("tests/starter_ui.rs");
    let original = fs::read_to_string(&suite).unwrap();
    assert_eq!(original.matches(".with_providers(vec![").count(), 1);
    let mut test = original.replace(
        ".with_providers(vec![",
        ".with_providers(openrust_admin::package_providers()).with_providers(vec![",
    );
    test.push('\n');
    test.push_str(include_str!("admin/profile.fixture.rs"));
    fs::write(suite, test).unwrap();
    let verified = scratch.path().join("verified");
    let mut command = cargo();
    command
        .current_dir(&app)
        .env("ADMIN_VERIFIED", &verified)
        .env("USER_KIT_DATABASE", "sqlite")
        .env_remove("USER_KIT_REDIS_URL")
        .args([
            "test",
            "--offline",
            "-p",
            "openrust-fortify",
            "--features",
            "socialite",
            "--test",
            "starter_ui",
            "admin_profile_verification",
            "--",
            "--exact",
            "--nocapture",
        ]);
    assert!(run(&mut command, 600).success());
    assert_eq!(fs::read_to_string(verified).unwrap(), "ok");
}
