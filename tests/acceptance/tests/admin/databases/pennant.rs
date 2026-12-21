//! 独立宿主以应用模型为作用域，注册博客编辑器试用开关。
use super::*;
use acceptance::run;
use host::HostFile;

const PAGE: &str = "schemas/personal-features";
const SUBMIT: &str = "pages/personal-features/submit";

#[test]
fn personal_switches() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let src = source();
    let _provider = HostFile::edit(
        src.join("app/providers/app_service_provider.rs"),
        &[(
            "fn boot(&mut self, _app: &Application) -> HttpFuture<'_, ProviderResult> {\n        Box::pin(async {",
            r#"fn boot(&mut self, _app: &Application) -> HttpFuture<'_, ProviderResult> {
            Box::pin(async {
                openrust_pennant::Feature::define_value("article-preview", serde_json::json!(false))?;
                openrust_pennant::Feature::define_value("internal", serde_json::json!(true))?;
        "#,
        )],
    );
    let _web = HostFile::edit(
        src.join("routes/web.rs"),
        &[(
            "pub fn routes(route: &mut Router) {",
            r#"use crate::app::models::User;
        use openrust::http::{ApiResult,HttpError,HttpFuture,Request,Response,StatusCode};
        use openrust_admin::{FeatureSwitches,PersonalFeatures};
        impl PersonalFeatures for User {
            const SWITCHES:&'static [(&'static str,&'static str)]=&[("article-preview","文章编辑器预览")];
        }
        openrust_admin::register_page!(FeatureSwitches<User>);

        fn editor(request:&mut Request)->HttpFuture<'_, Result<Response,HttpError>>{
            Box::pin(async move {
                let scoped=openrust_pennant::Feature::for_request(request).await.map_err(|_|openrust::abort(503))?;
                let active=scoped.active("article-preview").await.map_err(|_|openrust::abort(503))?;
                Response::json(StatusCode::OK, ApiResult::success(if active{"preview"}else{"classic"}))
            })
        }
        pub fn routes(route:&mut Router){
            route.get("/api/admin/v1/editor",editor);
        "#,
        )],
    );
    let bin = build(&src, &["admin"]);
    let tmp = Scratch::new("personal-features");
    let driver = match (
        env::var_os("REQUIRE_POSTGRES"),
        env::var_os("REQUIRE_MYSQL"),
    ) {
        (Some(_), None) => "pgsql",
        (None, Some(_)) => "mysql",
        (None, None) => "sqlite",
        _ => panic!("一次只使用一个隔离数据库"),
    };
    let site = Site {
        host: modes::Host::new(tmp.path().join("app"), driver),
        bin,
    };
    let command = || {
        let mut cmd = site.command();
        cmd.env("PENNANT_STORE", "database");
        cmd
    };
    assert!(run(command().args(["artisan", "migrate", "--force"]), 60).success());
    site.db.fixture_write(site::ACCOUNT);
    site.db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Writer','writer@example.test',password FROM users WHERE id=1");
    for id in ["1", "2"] {
        assert!(run(command().args(["artisan", "admin:user", id]), 30).success());
    }
    let a = http::Server::launch(&mut command());
    let b = http::Server::launch(&mut command());
    let mut actor = Session::login(&a, "admin");
    let mut peer = on(&actor, &b);
    let mut writer = Session::login(&b, "writer");
    assert_eq!(get(&mut actor, "editor"), "classic");
    let form = get(&mut actor, PAGE);
    assert!(!form.to_string().contains("internal"));
    assert_eq!(form["blocks"][0]["items"][0][1], "已停用");
    let change = |op: &str| json!({"feature":"article-preview","operation":op});
    for invalid in [
        json!({"feature":"internal","operation":"activate"}),
        json!({"feature":"article-preview","operation":"activate","user_id":2}),
        change("global"),
    ] {
        actor.call("POST", SUBMIT, invalid, 422);
    }
    actor.call("POST", SUBMIT, change("activate"), 200);
    assert_eq!(get(&mut peer, "editor"), "preview");
    assert_eq!(get(&mut writer, "editor"), "classic");
    let count = || {
        one(
            &site.db,
            "SELECT COUNT(*) FROM features WHERE name='article-preview'",
        )
    };
    assert_eq!(count(), "2");
    let role = one(
        &site.db,
        "SELECT id FROM admin_roles WHERE name='administrator'",
    );
    for ability in [
        "admin.pages.personal-features.submit",
        "admin.pages.personal-features.view",
    ] {
        site.db.fixture_write(&format!(
            "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{ability}'"
        ));
        actor.call("POST", SUBMIT, change("deactivate"), 403);
        if ability.ends_with(".view") {
            peer.call("GET", PAGE, Null, 403);
        } else {
            assert!(get(&mut peer, PAGE).get("tool").is_none());
        }
        assert_eq!(get(&mut peer, "editor"), "preview");
        site.db.fixture_write(&format!(
            "INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{ability}')"
        ));
    }
    actor.call("POST", SUBMIT, change("deactivate"), 200);
    assert_eq!(get(&mut peer, "editor"), "classic");
    peer.call("POST", SUBMIT, change("activate"), 200);
    assert_eq!(get(&mut actor, "editor"), "preview");
    peer.call("POST", SUBMIT, change("forget"), 200);
    assert_eq!(count(), "1");
    assert_eq!(get(&mut actor, "editor"), "classic");
    assert_eq!(
        one(
            &site.db,
            "SELECT COUNT(*) FROM features WHERE name='internal'"
        ),
        "0"
    );
    let mut browser = Command::new("node");
    browser
        .current_dir(src)
        .arg("tests/admin/pennant.mjs")
        .arg(format!("http://{}", a.address));
    assert!(run(&mut browser, 60).success());
    assert_eq!(get(&mut actor, "editor"), "classic");
    assert_eq!(get(&mut writer, "editor"), "classic");
}
