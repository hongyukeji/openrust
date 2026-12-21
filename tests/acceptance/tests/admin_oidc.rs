//! 在隔离源码的 OIDC 双副本协议测试中接入后台，不给独立 RP 增加后台依赖。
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
fn bound_admin() {
    assert_eq!(
        std::env::var("REQUIRE_MYSQL").as_deref(),
        Ok("1"),
        "请使用独立 MySQL 验收夹具"
    );
    let tmp = Scratch::new("admin-oidc");
    let root = tmp.application(&source());
    let pkg = root.join("vendor/openrust-oidc");
    replace(
        &pkg.join("Cargo.toml"),
        "[dev-dependencies]",
        r#"[dev-dependencies]
openrust-admin = { path = "../openrust-admin", default-features = false, features = ["ui","activitylog","oidc"] }
openrust-activitylog = { path = "../openrust-activitylog" }"#,
    );
    let flow = pkg.join("tests/flow.rs");
    replace(
        &flow,
        r#"Route::get("/login", login)?;"#,
        r#"Route::get("/login", login)?.name("oidc.work.redirect")?;"#,
    );
    replace(
        &flow,
        r#"Route::get("/callback", callback)?;"#,
        r#"Route::get("/callback", callback)?.name("oidc.work.callback")?;"#,
    );
    replace(
        &flow,
        "Box::new(OidcServiceProvider),",
        r#"Box::new(OidcServiceProvider),
            Box::new(openrust_activitylog::ActivitylogServiceProvider),
            Box::new(openrust_admin::AdminServiceProvider),"#,
    );
    replace(
        &flow,
        "let mut app = Application::configure_at",
        r#"let app_config=settings.get_mut("app").unwrap();
    app_config["locale"]=json!("en");
    app_config["fallback_locale"]=json!("en");
    settings.insert("admin".into(),json!({"oidc_providers":["bad.", "missing","work","work"]}));
    let mut app = Application::configure_at"#,
    );
    replace(
        &flow,
        "let manager = app.make::<OidcManager>()",
        r#"prepare_admin(&app).await;
    let manager = app.make::<OidcManager>()"#,
    );
    replace(
        &flow,
        "assert_eq!(old[\"user\"], Value::Null);",
        r#"assert_eq!(old["user"], Value::Null);
    verify_admin(&db, &op, &mysql, &two, cookie).await;"#,
    );
    replace(
        &flow,
        "struct ReplayBarrier(",
        &format!(
            "{}\nstruct ReplayBarrier(",
            include_str!("../../fixtures/admin/oidc.rs")
        ),
    );
    replace(
        &flow,
        "struct Rp {",
        "struct Rp { config: Arc<dyn openrust::contracts::config::Repository>,",
    );
    replace(
        &flow,
        "let mut kernel = Kernel::new(app);",
        "let config=app.make::<dyn openrust::contracts::config::Repository>().await.unwrap(); let mut kernel = Kernel::new(app);",
    );
    replace(
        &flow,
        "    Rp {\n        base,",
        "    Rp {\n        config, base,",
    );
    // 协议夹具只有 cache，后台登录限流还使用同库原子锁。
    replace(
        &flow,
        "        \"CREATE TABLE cache(",
        r#"        "CREATE TABLE cache_locks(`key` VARCHAR(255) PRIMARY KEY,owner VARCHAR(255) NOT NULL,expiration BIGINT NOT NULL)",
        "CREATE TABLE cache("#,
    );
    replace(
        &flow,
        r#""sessions", "cache"]"#,
        r#""sessions", "cache","cache_locks"]"#,
    );
    let mut cmd = cargo();
    let log = tmp.path().join("report");
    cmd.current_dir(&root)
        .env("ADMIN_OIDC_CHECK", root.join("tests/admin/oidc.mjs"))
        .args([
            "test",
            "--offline",
            "-p",
            "openrust-oidc",
            "--test",
            "flow",
            "--",
            "mysql_shared_session_two_replicas_atomically_claim_callback",
            "--exact",
            "--nocapture",
        ]);
    assert!(run(cmd.stdout(fs::File::create_new(&log).unwrap()), 600).success());
    let result = fs::read_to_string(log).unwrap();
    println!("{result}");
    assert!(result.contains("test result: ok. 1 passed; 0 failed; 0 ignored;"));
    assert!(result.contains("后台 OIDC 独立客户端通过"));
}
