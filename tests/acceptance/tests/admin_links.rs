//! 登录、资源深链接和个人待办均须按当前身份及授权访问。
mod admin;
#[path = "admin/configured.rs"]
mod configured;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
use acceptance::{Scratch, build, run, source};
use admin::site;
use std::process::Command;

#[test]
fn resource_links_respect_identity_and_current_permissions() {
    let source = source();
    let binary = build(&source, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("admin-links");
    let root = scratch.path();
    let app = admin::application(&binary, root);
    let database = root.join("links.sqlite");
    let server = http::Server::launch(&mut app());
    let mut workspace = Command::new("node");
    workspace
        .current_dir(&source)
        .arg("tests/admin/workspace.mjs")
        .arg(format!("http://{}", server.address));
    // 暗色模式在两种视口下逐页等待真实接口和资产加载。
    assert!(run(&mut workspace, 240).success());

    let mut check = Command::new("node");
    check
        .current_dir(&source)
        .arg("tests/admin/links.mjs")
        .arg(format!("http://{}", server.address))
        .arg(&database);
    assert!(run(&mut check, 120).success());
}

#[test]
fn login_restores_only_authorized_pages_without_replaying_writes() {
    browser_case("admin-login", "tests/admin/signin.mjs", 90);
}

#[test]
fn team_tasks_follow_the_current_assignee_only() {
    let source = source();
    let binary = build(&source, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("admin-team");
    let root = scratch.path();
    let driver = match (
        std::env::var_os("REQUIRE_MYSQL"),
        std::env::var_os("REQUIRE_POSTGRES"),
    ) {
        (Some(_), None) => "mysql",
        (None, Some(_)) => "pgsql",
        (None, None) => "sqlite",
        _ => panic!("一次只能选择一个隔离数据库"),
    };
    let db = db::Database::new(driver, root);
    let app = || {
        let mut cmd = site::command(&binary, root);
        db.configure(&mut cmd);
        cmd
    };
    for _ in 0..2 {
        assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    }
    db.fixture_write(site::ACCOUNT);
    for id in 2..=5 {
        db.fixture_write(&format!("INSERT INTO users(name,email,password) SELECT 'Member{id}','m{id}@example.test',password FROM users WHERE id=1"));
    }
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    let first = http::Server::launch(&mut app());
    let second = http::Server::launch(&mut app());
    let mut browser = Command::new("node");
    browser
        .current_dir(source)
        .arg("tests/admin/team_tasks.mjs")
        .arg(format!("http://{}", first.address))
        .arg(format!("http://{}", second.address));
    assert!(run(&mut browser, 120).success());
    assert_eq!(
        db.column("SELECT result FROM admin_team_tasks WHERE id=1"),
        ["Reviewed successfully"]
    );
    assert_eq!(
        db.column("SELECT content FROM admin_todos WHERE id=1"),
        ["Do not share"]
    );
}

#[test]
fn personal_tasks_remain_private_across_browser_and_api() {
    browser_case("admin-tasks", "tests/admin/tasks.mjs", 120);
}

#[test]
fn personal_profile_and_password_require_the_current_identity() {
    browser_case("admin-settings", "tests/admin/profile.mjs", 90);
}

#[test]
fn organization_tree_and_assignments_follow_current_parents() {
    browser_case("admin-organization", "tests/admin/organization.mjs", 120);
}

#[test]
fn account_preferences_and_activity_follow_the_signed_in_member() {
    browser_case("admin-preferences", "tests/admin/preferences.mjs", 120);
}

#[test]
fn captcha_refresh_and_login_follow_security_settings() {
    browser_case("admin-captcha", "tests/admin/captcha.mjs", 90);
}

#[test]
fn member_identifiers_are_editable_only_for_authorized_accounts() {
    let source = source();
    let binary = build(&source, &["admin", "blog", "forum"]);
    let scratch = Scratch::new("admin-members");
    let root = scratch.path();
    let app = admin::application(&binary, root);
    let command = configured::application(root, app, |admin| {
        admin["login_fields"] = serde_json::json!(["email", "username", "phone"]);
        admin["member_fields"] = serde_json::json!(["username", "phone"]);
    });
    run_browser(root, command, "tests/admin/members.mjs", 90);
}

fn browser_case(name: &str, script: &str, timeout: u64) {
    let source = source();
    let binary = build(&source, &["admin", "blog", "forum"]);
    let scratch = Scratch::new(name);
    let root = scratch.path();
    let app = admin::application(&binary, root);
    run_browser(root, app(), script, timeout);
}

fn run_browser(root: &std::path::Path, mut app: Command, script: &str, timeout: u64) {
    let server = http::Server::launch(&mut app);
    let mut check = Command::new("node");
    check
        .current_dir(source())
        .arg(script)
        .arg(format!("http://{}", server.address))
        .arg(root.join("links.sqlite"));
    assert!(run(&mut check, timeout).success());
}
