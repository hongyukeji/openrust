use openrust::{
    contracts::hashing::Hasher,
    database::{DatabaseManager, Value},
    hashing::{BcryptConfig, BcryptHasher, HashOptions},
    http::Body,
    testing::{MakesConsoleRequests, TestApp, TestResponse},
};
use serde_json::json;

#[cfg(all(feature = "captcha", feature = "settings"))]
#[path = "session/captcha.rs"]
mod captcha;
#[path = "session/delegated.rs"]
mod delegated;
#[path = "session/media.rs"]
mod media;
#[cfg(all(feature = "pulse", feature = "horizon", feature = "telescope"))]
#[path = "session/monitoring.rs"]
mod monitoring;
#[path = "session/notifications.rs"]
mod notifications;
#[path = "session/organization.rs"]
mod organization;
#[path = "support/preview.rs"]
mod preview;
#[cfg(feature = "settings")]
#[path = "session/settings.rs"]
mod settings;
#[path = "session/team_tasks.rs"]
mod team_tasks;

struct Reports;
impl openrust_admin::Resource for Reports {
    const PATH: &'static str = "reports";
    const ABILITY: &'static str = "report";
    const FIELDS: &'static [openrust_admin::Field] =
        &[openrust_admin::Field::new("id", "编号").sortable()];
    fn scope(
        actor: &serde_json::Value,
        _: openrust_admin::Operation,
    ) -> Result<openrust::database::query::Builder<'static>, openrust::http::HttpError> {
        openrust_admin::organization::same_department(
            openrust::support::facades::Db::table("reports")?,
            "owner_id",
            actor,
        )
    }
    fn creating(
        _: &serde_json::Value,
        values: openrust::database::query::Values,
    ) -> Result<openrust::database::query::Values, openrust::http::HttpError> {
        Ok(values)
    }
}

fn cookie(response: &TestResponse) -> String {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|v| v.split(';').next())
        .find(|v| v.starts_with("admin_session="))
        .unwrap()
        .to_owned()
}

async fn application() -> TestApp {
    host(false).await
}

async fn host(_with_settings: bool) -> TestApp {
    build_host(_with_settings, false).await
}

async fn build_host(_with_settings: bool, inbox: bool) -> TestApp {
    // 将启动和迁移夹具放到堆上，避免与长会话场景叠加占用测试线程栈。
    Box::pin(host_with_providers(_with_settings, inbox, vec![])).await
}

fn host_with_providers(
    _with_settings: bool,
    inbox: bool,
    extra: Vec<Box<dyn openrust::support::ServiceProvider>>,
) -> impl Future<Output = TestApp> {
    host_with_session_driver(_with_settings, inbox, extra, "array")
}

async fn host_with_session_driver(
    _with_settings: bool,
    inbox: bool,
    extra: Vec<Box<dyn openrust::support::ServiceProvider>>,
    driver: &'static str,
) -> TestApp {
    let mut providers = openrust_admin::package_providers();
    providers.extend(extra);
    #[cfg(feature = "activitylog")]
    let providers = providers
        .into_iter()
        .chain(openrust_activitylog::package_providers())
        .collect::<Vec<_>>();
    #[cfg(feature = "settings")]
    let providers = if _with_settings {
        providers
            .into_iter()
            .chain(openrust_settings::package_providers())
            .chain([Box::new(settings::Host) as Box<dyn openrust::support::ServiceProvider>])
            .collect()
    } else {
        providers
    };
    let mut app=TestApp::create(move |b|b.with_env("SESSION_DRIVER", driver).with_artisan_commands(|_|openrust::support::facades::Schedule::configure(|schedule|{
        schedule.call_with_output(|_,out|Box::pin(async move {out.stdout.push_str("private-output");Ok(())})).name("manual fixture").allow_manual_run();
        schedule.call_with_output(|_,_|Box::pin(async {Err(std::io::Error::other("private-exception").into())})).name("failure fixture").allow_manual_run();
        Ok(())
    })).with_config(|root,env|{
        std::fs::write(root.join("users.sqlite"),[]).unwrap();
        let driver = env.get_utf8("SESSION_DRIVER")?;
        let fingerprint = driver.is_some_and(|name| name.eq_ignore_ascii_case("database"));
        Ok([
            ("app".into(),json!({"locale":"en","fallback_locale":"en","key":"01234567890123456789012345678901","cipher":"AES-256-CBC"})),
            ("database".into(),json!({"default":"test","connections":{"test":{"driver":"sqlite","database":root.join("users.sqlite"),"max_connections":1}}})),
            ("cache".into(),json!({"default":"file","stores":{"file":{"driver":"file","path":root.join("cache"),"lock_path":root.join("locks")}}})),
            ("hashing".into(),json!({"driver":"bcrypt","bcrypt":{"rounds":4}})),
            ("session".into(),json!({"driver":driver,"cookie":"admin_session"})),
            ("filesystems".into(),json!({"default":"local","disks":{"local":{"driver":"local","root":root.join("private")}}})),
            ("auth".into(),json!({"defaults":{"guard":"web"},"guards":{"web":{"driver":"session","provider":"users"}},"providers":{"users":{"driver":"database","table":"users"}},"session_fingerprint_on_login":fingerprint})),
        ].into())
    }).with_route_files(openrust::foundation::configuration::Routing::default().api(move |router:&mut openrust::routing::Router| {
        #[cfg(feature="settings")]
        if _with_settings {openrust_admin::register_settings::<settings::Site>(router)?;}
        if inbox { notifications::routes(router)?; }
        openrust_admin::register::<Reports>(router)
    })).with_providers(providers)).unwrap();
    app.boot().await.unwrap();
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement(
        "CREATE TABLE users(id INTEGER PRIMARY KEY,name TEXT DEFAULT '用户',email TEXT,password TEXT,remember_token TEXT)",
        &[],
    )
    .await
    .unwrap();
    let hash = BcryptHasher::new(BcryptConfig {
        rounds: 4,
        verify: true,
        limit: None,
    })
    .make(b"session-fixture", &HashOptions::new())
    .await
    .unwrap();
    db.statement(
        "INSERT INTO users(id,email,password) VALUES (1,'admin@example.test',?)",
        &[Value::Text(hash)],
    )
    .await
    .unwrap();
    for _ in 0..2 {
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
        app.artisan(["admin:user", "1"]).await.assert_successful();
    }
    app
}

#[tokio::test]
async fn manual_tasks_report_results_without_leaking_output_or_faking_scheduler_heartbeat() {
    let mut app = application().await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    let response = app
        .call(admin.request("GET", "dashboard/schedule", json!({})))
        .await
        .unwrap();
    response.assert_ok();
    let data = response.json();
    for task in data["data"]["tasks"].as_array().unwrap() {
        let id = task["id"].as_str().unwrap();
        let path = format!("dashboard/schedule/{id}");
        let ok = task["name"] == "manual fixture";
        app.call(admin.request("POST", &format!("{path}/run"), json!({"command":"migrate"})))
            .await
            .unwrap()
            .assert_status(422);
        app.call(admin.request("POST", &format!("{path}/run"), json!({})))
            .await
            .unwrap()
            .assert_status(if ok { 204 } else { 500 });
        app.call(admin.request("GET", &format!("{path}/history"), json!({})))
            .await
            .unwrap()
            .assert_ok()
            .assert_json_path("data.0.source", "manual")
            .assert_json_path("data.0.status", if ok { "succeeded" } else { "failed" })
            .assert_dont_see("private-");
    }
    assert_eq!(data["data"]["tasks"].as_array().unwrap().len(), 2);
    app.call(admin.request("GET", "dashboard/schedule", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.heartbeat.status", "unknown");
}

#[tokio::test]
async fn scheduler_activity_distinguishes_stale_and_future_records_without_exposing_output() {
    use openrust::contracts::cache::Repository as _;
    let mut app = application().await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    let cache = app
        .app()
        .make::<openrust::cache::CacheManager>()
        .await
        .unwrap()
        .store(None)
        .unwrap();
    let now = openrust::time::Timestamp::now().as_second();
    for (at, status) in [(now - 3600, "stale"), (now + 3600, "clock_skew")] {
        let record = json!({"at":at,"exit_code":1,"duration_ms":42,"output":"private-output"});
        cache
            .put("admin:heartbeat:schedule", &record.into(), None)
            .await
            .unwrap();
        app.call(admin.request("GET", "dashboard/schedule", json!({})))
            .await
            .unwrap()
            .assert_ok()
            .assert_json_path("data.heartbeat.status", status)
            .assert_json_path("data.heartbeat.exit_code", 1)
            .assert_dont_see("private-output");
    }
}

#[tokio::test]
async fn queue_dashboard_reads_the_current_default_and_handles_missing_connections() {
    use openrust::contracts::foundation::Application as _;

    let mut app = application().await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    let config = app.app().config().unwrap();
    let dashboard = || admin.request("GET", "dashboard/queue", json!({}));
    config.set("queue.default", json!("sync")).unwrap();
    app.call(dashboard())
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.connection", "sync")
        .assert_json_path("data.controllable", false);
    config.set("queue.default", json!("missing")).unwrap();
    app.call(dashboard()).await.unwrap().assert_status(503);
    config.set("queue.default", json!("sync")).unwrap();
    app.call(dashboard()).await.unwrap().assert_ok();
}

#[tokio::test]
async fn inspection_matches_runtime_and_omits_handler_details() {
    let mut app = application().await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    let system = app
        .call(admin.request("GET", "dashboard/system", json!({})))
        .await
        .unwrap();
    system
        .assert_ok()
        .assert_json_path("data.os", std::env::consts::OS);
    let snapshot = app
        .call(admin.request("GET", "dashboard/routes", json!({})))
        .await
        .unwrap();
    snapshot.assert_ok();
    let routes = snapshot.json();
    let routes = routes["data"].as_array().unwrap();
    assert_eq!(
        routes.len() as u64,
        system.json()["data"]["route_count"].as_u64().unwrap()
    );
    assert!(
        routes
            .iter()
            .any(|r| r["uri"].as_str().unwrap().ends_with("/dashboard/routes"))
    );
    assert!(
        routes
            .iter()
            .all(|r| r.get("handler").is_none() && r.get("middleware").is_none())
    );
    app.call(admin.request("GET", "dashboard/packages", json!({})))
        .await
        .unwrap()
        .assert_ok();
}

#[tokio::test]
async fn empty_form_omits_create_and_update_from_schema_and_grants() {
    let mut app = application().await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    app.call(admin.request("GET", "schemas/reports", json!({})))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.writable", json!([]))
        .assert_json_path("data.actions", json!(["view", "delete"]));
    let me = app
        .call(admin.request("GET", "me", json!({})))
        .await
        .unwrap();
    let data = me.json();
    let grants = data["data"]["abilities"].as_array().unwrap();
    let labels = data["data"]["permission_labels"].as_object().unwrap();
    assert!(labels["report.view"]["group"].is_string());
    assert!(labels.keys().all(|key| grants.contains(&json!(key))));
    assert!(grants.contains(&json!("report.view")));
    for name in ["report.create", "report.update"] {
        assert!(!grants.contains(&json!(name)));
    }
}

#[tokio::test]
async fn create_admin_is_atomic_and_supports_session_login() {
    let mut app = application().await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("ALTER TABLE users ADD COLUMN created_at TEXT", &[])
        .await
        .unwrap();
    app.app()
        .command("admin:user --create -n")
        .await
        .assert_failed();
    app.app()
        .command("admin:user --create")
        .expects_question("姓名", "编辑")
        .expects_question("邮箱", "invalid")
        .await
        .assert_failed();
    let confirm = "创建用户 editor@example.test 并为管理员角色授予全部已登记能力？";
    for password in ["short", &"字".repeat(25)] {
        app.app()
            .command("admin:user --create")
            .expects_question("姓名", "编辑")
            .expects_question("邮箱", "editor@example.test")
            .expects_password("密码", password)
            .await
            .assert_failed();
    }
    app.app()
        .command("admin:user --create")
        .expects_question("姓名", "编辑")
        .expects_question("邮箱", "editor@example.test")
        .expects_password("密码", "session-fixture")
        .expects_password("确认密码", "mismatch")
        .await
        .assert_failed();
    for (step, approved) in [false, true, true, true].into_iter().enumerate() {
        if step == 1 {
            db.statement("CREATE TRIGGER deny_grant BEFORE INSERT ON admin_role_users BEGIN SELECT RAISE(ABORT,'deny'); END",&[]).await.unwrap();
        }
        if step == 2 {
            db.statement("DROP TRIGGER deny_grant", &[]).await.unwrap();
        }
        app.app()
            .command("admin:user --create")
            .expects_question("姓名", "编辑")
            .expects_question("邮箱", "Editor@example.test")
            .expects_password("密码", "session-fixture")
            .expects_password("确认密码", "session-fixture")
            .expects_confirmation(confirm, approved)
            .await
            .assert_exit_code(u8::from(step != 2));
        assert_eq!(
            db.table("users").count_column("*").await.unwrap(),
            if step < 2 { 1 } else { 2 }
        );
    }
    let editor = Client::login(&mut app, "editor@example.test").await;
    let created = db
        .table("users")
        .r#where("id", "=", 2)
        .pluck::<String>("created_at")
        .await
        .unwrap();
    assert!(!created[0].is_empty());
    app.call(editor.request("GET", "roles", json!({})))
        .await
        .unwrap()
        .assert_ok();
}

#[tokio::test]
async fn interactive_grant_requires_a_valid_id_and_confirmation() {
    let app = application().await;
    let app = app.app();
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("INSERT INTO users(id,email,password) SELECT 2,'new@example.test',password FROM users WHERE id=1",&[]).await.unwrap();
    app.command("admin:user -n").await.assert_failed();
    app.command("admin:user")
        .expects_question("已有用户编号", "0")
        .await
        .assert_failed();
    let confirm = "将用户 2 加入管理员角色并为该角色授予全部已登记能力？";
    for approved in [false, true, true] {
        app.command("admin:user")
            .expects_question("已有用户编号", "2")
            .expects_confirmation(confirm, approved)
            .await
            .assert_exit_code(u8::from(!approved));
        let count = db
            .table("admin_role_users")
            .r#where("user_id", "=", 2)
            .count_column("*")
            .await
            .unwrap();
        assert_eq!(count, u64::from(approved));
    }
}

#[tokio::test]
async fn login_rotates_cookie_and_logout_revokes_it() {
    let mut app = application().await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let session = app.get("/api/admin/v1/session").await.unwrap();
    session
        .assert_ok()
        .assert_json_path("data.authenticated", false);
    let initial = cookie(&session);
    let post = |action: &str, session: &str, token: &str, data: serde_json::Value| {
        http::Request::post(format!("/api/admin/v1/{action}"))
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("cookie", session)
            .header("x-csrf-token", token)
            .body(Body::from(data.to_string()))
            .unwrap()
    };
    let me = |session: &str| {
        http::Request::get("/api/admin/v1/me")
            .header("cookie", session)
            .header("accept", "application/json")
            .body(Body::empty())
            .unwrap()
    };
    let token = session.json()["data"]["csrf_token"]
        .as_str()
        .unwrap()
        .to_owned();
    #[cfg(feature = "activitylog")]
    app.call(post(
        "login",
        &initial,
        &token,
        json!({"email":"admin@example.test","password":"wrong-secret"}),
    ))
    .await
    .unwrap()
    .assert_status(401);
    let login = app
        .call(post(
            "login",
            &initial,
            &token,
            json!({"email":"admin@example.test","password":"session-fixture"}),
        ))
        .await
        .unwrap();
    login
        .assert_ok()
        .assert_json_path("data.allowed", true)
        .assert_json_path("data.profile_available", true);
    let signed_in = cookie(&login);
    let menus = || {
        http::Request::get("/api/admin/v1/menus")
            .header("cookie", &signed_in)
            .body(Body::empty())
            .unwrap()
    };
    app.call(menus())
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path(
            if cfg!(feature = "activitylog") {
                "data.5.resource"
            } else {
                "data.4.resource"
            },
            "reports",
        );
    db.statement(
        "DELETE FROM admin_role_permissions WHERE ability='report.view_any'",
        &[],
    )
    .await
    .unwrap();
    app.call(menus())
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data", expected_menus(json!([{"resource":"menus","label":"菜单设置"},{"resource":"roles","label":"角色管理"}]),0));
    let next = login.json()["data"]["csrf_token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(next, token);
    app.call(me(&initial)).await.unwrap().assert_status(401);
    app.call(me(&signed_in))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.id", 1);
    db.statement("DELETE FROM admin_role_users WHERE user_id=1", &[])
        .await
        .unwrap();
    app.call(me(&signed_in)).await.unwrap().assert_status(403);
    #[cfg(feature = "activitylog")]
    app.call(post(
        "roles",
        &signed_in,
        &next,
        json!({"name":"private-role"}),
    ))
    .await
    .unwrap()
    .assert_status(403);
    app.call(post("logout", &signed_in, &next, json!({})))
        .await
        .unwrap()
        .assert_status(204);
    app.call(me(&signed_in)).await.unwrap().assert_status(401);
    #[cfg(feature = "activitylog")]
    {
        let rows = db
            .table("activity_log")
            .r#where("log_name", "=", "admin")
            .order_by_column("id", "asc")
            .get_rows()
            .await
            .unwrap();
        assert_eq!(rows.len(), 4);
        let mut session_ref = None;
        for (row, (event, status, actor)) in rows.iter().zip([
            ("login", 401, None),
            ("login", 200, Some(1)),
            ("roles.store", 403, Some(1)),
            ("logout", 204, Some(1)),
        ]) {
            let name = format!("admin.api.{event}");
            assert_eq!(row.try_get::<String>("event").unwrap(), name);
            assert_eq!(row.try_get::<String>("description").unwrap(), name);
            assert_eq!(row.try_get::<Option<i64>>("causer_id").unwrap(), actor);
            let properties: serde_json::Value =
                serde_json::from_str(&row.try_get::<String>("properties").unwrap()).unwrap();
            let mut expected = json!({"status":status});
            if event == "login" {
                expected["action"] = json!("password");
                if status == 200 {
                    let link = properties["session_ref"].as_str().unwrap();
                    assert_eq!(link.len(), 32);
                    assert!(link.bytes().all(|b| b.is_ascii_alphanumeric()));
                    assert!(!signed_in.contains(link));
                    session_ref = Some(link.to_owned());
                }
            }
            if actor.is_some() {
                expected["module"] = json!(event.split('.').next().unwrap());
                expected["session_ref"] = json!(session_ref.as_ref().unwrap());
            }
            if matches!(status, 401 | 403) {
                expected["security"] = json!("risk");
                expected["risk"] = json!("denied");
                expected["severity"] = json!("warning");
            }
            assert_eq!(properties, expected);
        }
    }
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.artisan(["admin:user", "1"]).await.assert_successful();
}

fn expected_menus(mut menus: serde_json::Value, position: usize) -> serde_json::Value {
    menus
        .as_array_mut()
        .unwrap()
        .push(json!({"resource":"todos","label":"待办事项","personal":true,"personal_tasks":true}));
    menus.as_array_mut().unwrap().insert(
        if position == 0 { 1 } else { position },
        json!({"resource":"organization","label":"部门岗位"}),
    );
    menus.as_array_mut().unwrap().insert(
        if position == 0 { 1 } else { position },
        json!({"resource":"notifications","label":"消息中心","personal":true}),
    );
    menus
        .as_array_mut()
        .unwrap()
        .insert(position, json!({"resource":"media","label":"附件管理"}));
    if cfg!(feature = "activitylog") {
        menus
            .as_array_mut()
            .unwrap()
            .insert(position, json!({"resource":"audit","label":"操作日志"}));
    }
    menus
}

struct Client {
    cookie: String,
    token: String,
}
impl Client {
    fn request(&self, method: &str, path: &str, data: serde_json::Value) -> http::Request<Body> {
        http::Request::builder()
            .method(method)
            .uri(format!("/api/admin/v1/{path}"))
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .header("cookie", &self.cookie)
            .header("x-csrf-token", &self.token)
            .body(Body::from(data.to_string()))
            .unwrap()
    }
    fn from(response: &TestResponse) -> Self {
        response.assert_ok();
        Self {
            cookie: cookie(response),
            token: response.json()["data"]["csrf_token"]
                .as_str()
                .unwrap()
                .to_owned(),
        }
    }
    async fn login(app: &mut TestApp, email: &str) -> Self {
        let guest = Self::from(&app.get("/api/admin/v1/session").await.unwrap());
        Self::from(
            &app.call(guest.request(
                "POST",
                "login",
                json!({"email":email,"password":"session-fixture"}),
            ))
            .await
            .unwrap(),
        )
    }
}

#[tokio::test]
#[cfg(feature = "activitylog")]
async fn audit_is_scoped_paginated_and_does_not_change_write_results() {
    let mut app = application().await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    for _ in 0..20 {
        app.call(admin.request("PATCH", "me/profile", json!({"name":"测试姓名"})))
            .await
            .unwrap()
            .assert_status(204);
    }
    db.statement("UPDATE activity_log SET properties='{\"password\":\"hidden\",\"status\":204}',description='sensitive' WHERE id=21",&[]).await.unwrap();
    db.statement(
        "INSERT INTO activity_log(log_name,description) VALUES ('other','private')",
        &[],
    )
    .await
    .unwrap();
    let first = app
        .call(admin.request("GET", "audit", json!({})))
        .await
        .unwrap();
    first
        .assert_ok()
        .assert_json_path("data.next", 2)
        .assert_json_path("data.items.0.event", "admin.api.profile.update")
        .assert_json_path("data.items.0.status", 204);
    let body = first.json();
    assert_eq!(body["data"]["items"].as_array().unwrap().len(), 20);
    let logins = app
        .call(admin.request("GET", "audit?event=admin.api.login&actor=1", json!({})))
        .await
        .unwrap();
    logins
        .assert_ok()
        .assert_json_path("data.items.0.event", "admin.api.login");
    assert_eq!(logins.json()["data"]["items"].as_array().unwrap().len(), 1);
    app.call(admin.request("GET", "audit?actor=2", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.items", json!([]));
    for invalid in ["audit?event=login", "audit?actor=0"] {
        app.call(admin.request("GET", invalid, json!({})))
            .await
            .unwrap()
            .assert_status(422);
    }
    for private in ["password", "hidden", "sensitive", "private", "测试姓名"] {
        assert!(!body.to_string().contains(private));
    }
    app.call(admin.request("GET", "audit?before=2", json!({})))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.items.0.event", "admin.api.login")
        .assert_json_path("data.next", serde_json::Value::Null);
    app.call(admin.request("GET", "audit?before=0", json!({})))
        .await
        .unwrap()
        .assert_status(422);
    db.statement(
        "DELETE FROM admin_role_permissions WHERE ability='admin.audit.view'",
        &[],
    )
    .await
    .unwrap();
    let directory = app
        .call(admin.request("GET", "roles/members", json!({})))
        .await
        .unwrap();
    directory.assert_ok();
    assert!(
        directory.json()["data"]["items"][0]
            .get("last_login")
            .is_none()
    );
    app.call(admin.request("GET", "audit", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    db.statement("DROP TABLE activity_log", &[]).await.unwrap();
    app.call(admin.request("PATCH", "me/profile", json!({"name":"保存成功"})))
        .await
        .unwrap()
        .assert_status(204);
    app.call(admin.request("GET", "me/profile", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.name", "保存成功");
}

#[tokio::test]
async fn personal_token_link_requires_the_adapter_and_the_complete_host_routes() {
    use openrust::{
        foundation::Application,
        http::{HttpError, HttpFuture, Request, Response},
        routing::RouteGroup,
        support::{ProviderResult, ServiceProvider, facades::Route},
    };
    fn endpoint(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async { Ok(Response::no_content()) })
    }
    struct Kit(bool);
    impl ServiceProvider for Kit {
        fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
            Box::pin(async move {
                self.load_routes_from(app, || {
                    Route::group(RouteGroup::new(), |router| {
                        router
                            .get("/account/keys", endpoint)
                            .name("user.api-tokens.index");
                        router
                            .post("/account/keys", endpoint)
                            .name("user.api-tokens.store");
                        Ok(())
                    })
                })?;
                if self.0 {
                    self.load_routes_from(app, || {
                        Route::group(RouteGroup::new(), |router| {
                            router
                                .delete("/account/keys/{token}", endpoint)
                                .name("user.api-tokens.destroy");
                            Ok(())
                        })
                    })?;
                }
                Ok(())
            })
        }
    }
    for complete in [false, true] {
        let mut app = Box::pin(host_with_providers(
            false,
            false,
            vec![Box::new(Kit(complete))],
        ))
        .await;
        let admin = Client::login(&mut app, "admin@example.test").await;
        app.app()
            .make::<dyn openrust::contracts::config::Repository>()
            .await
            .unwrap()
            .set("fortify", json!({}))
            .unwrap();
        let result = app
            .call(admin.request("GET", "session", json!({})))
            .await
            .unwrap();
        result.assert_ok().assert_json_path("data.allowed", true);
        let json = result.json();
        let methods = &json["data"]["host_methods"];
        assert!(methods.is_object());
        if complete && cfg!(feature = "sanctum") {
            assert_eq!(methods["api_tokens"], "/account/keys");
        } else {
            assert!(methods.get("api_tokens").is_none());
        }
    }
}

#[tokio::test]
async fn host_login_exposes_only_registered_provider_routes() {
    use openrust::http::{HttpError, HttpFuture, Request, Response};
    fn endpoint(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async { Ok(Response::no_content()) })
    }
    let mut app=TestApp::create(|b|b.with_config(|_,_|Ok([
        ("app".into(),json!({"url":"http://localhost","locale":"en","fallback_locale":"en","key":"01234567890123456789012345678901","cipher":"AES-256-CBC"})),
        ("database".into(),json!({"default":"test","connections":{"test":{"driver":"sqlite","database":":memory:"}}})),
        ("hashing".into(),json!({"driver":"bcrypt","bcrypt":{"rounds":4}})),
        ("session".into(),json!({"driver":"array","cookie":"admin_session"})),
        ("auth".into(),json!({"defaults":{"guard":"web"},"guards":{"web":{"driver":"session","provider":"users"}},"providers":{"users":{"driver":"database","table":"users"}}})),
        ("user".into(),json!({"socialite":{"providers":["github","../invalid","https://example.test"]}})),
    ].into())).with_route_files(openrust::foundation::configuration::Routing::default().web(|router:&mut openrust::routing::Router|{
        router.post("/account/sign-in",endpoint).name("login.store");
        router.get("/account/recover",endpoint).name("password.request");
        router.get("/account/oauth/{provider}",endpoint).name("user.providers.redirect");
        router.get("/account/options",endpoint).name("passkey.login-options");
        Ok(())
    })).with_providers(openrust_admin::package_providers())).unwrap();
    app.boot().await.unwrap();
    let guest = app.get("/api/admin/v1/session").await.unwrap();
    let export = app.artisan(["admin:openapi"]).await;
    export.assert_successful();
    let spec: serde_json::Value = serde_json::from_str(export.output()).unwrap();
    let cookie = &spec["components"]["securitySchemes"]["session"];
    assert_eq!(cookie["name"], "admin_session");
    assert_eq!(cookie["in"], "cookie");
    let paths = &spec["paths"];
    assert!(paths.get("/login").is_none() && paths.get("/login/code").is_none());
    assert_eq!(paths["/session"]["get"]["security"], json!([]));
    assert_eq!(
        paths["/logout"]["post"]["parameters"][0]["name"],
        "X-CSRF-TOKEN"
    );
    assert_eq!(paths["/me"]["get"]["x-ability"], "admin.access");
    guest
        .assert_ok()
        .assert_json_path("data.login", "/account/sign-in")
        .assert_json_path(
            "data.host_methods",
            json!({"forgot_password":"/account/recover","providers":[{"name":"github","url":"/account/oauth/github?from_admin=1"}]}),
        );
}

#[tokio::test]
async fn oidc_takeover_never_falls_back_to_local_credentials_on_incomplete_setup() {
    let mut app = application().await;
    let config = app
        .app()
        .make::<dyn openrust::contracts::config::Repository>()
        .await
        .unwrap();
    for names in [json!(["work"]), json!([]), json!("invalid")] {
        config.set("admin.oidc_providers", names).unwrap();
        let guest = app.get("/api/admin/v1/session").await.unwrap();
        guest
            .assert_ok()
            .assert_json_path("data.login_methods", json!([]))
            .assert_json_path("data.host_methods.providers", json!([]));
        let client = Client::from(&guest);
        for path in ["login", "login/code", "login/captcha"] {
            app.call(client.request(
                "POST",
                path,
                json!({"email":"admin@example.test","password":"session-fixture"}),
            ))
            .await
            .unwrap()
            .assert_status(404);
        }
    }
    config.set("admin.oidc_providers", json!(null)).unwrap();
    let member = Client::login(&mut app, "admin@example.test").await;
    app.call(member.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_ok();
}

#[tokio::test]
async fn login_resolves_enabled_identifiers_and_rejects_ambiguous_accounts() {
    let mut app = application().await;
    let session = app.get("/api/admin/v1/session").await.unwrap();
    session.assert_json_path("data.login_fields", json!(["email"]));
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    for sql in [
        "ALTER TABLE users ADD COLUMN username TEXT",
        "ALTER TABLE users ADD COLUMN phone TEXT",
        "UPDATE users SET username='root',phone='13800000001' WHERE id=1",
        "INSERT INTO users(id,email,username,phone,password) SELECT 2,'reader@example.test','reader','13800000002',password FROM users WHERE id=1",
    ] {
        db.statement(sql, &[]).await.unwrap();
    }
    app.app()
        .make::<dyn openrust::contracts::config::Repository>()
        .await
        .unwrap()
        .set(
            "admin.login_fields",
            json!(["email", "username", "phone", "name"]),
        )
        .unwrap();
    for (login, password, status) in [
        ("root", "wrong", 401),
        ("用户", "session-fixture", 401),
        ("reader", "session-fixture", 403),
        (" root ", "session-fixture", 200),
        ("13800000001", "session-fixture", 200),
        ("admin@example.test", "session-fixture", 200),
    ] {
        let session = app.get("/api/admin/v1/session").await.unwrap();
        session.assert_json_path("data.login_fields", json!(["email", "username", "phone"]));
        let guest = Client::from(&session);
        let result = app
            .call(guest.request("POST", "login", json!({"login":login,"password":password})))
            .await
            .unwrap();
        result.assert_status(status);
        if status == 200 {
            let user = Client::from(&result);
            app.call(user.request("GET", "me", json!({})))
                .await
                .unwrap()
                .assert_json_path("data.id", 1);
            app.call(user.request("GET", "me/profile", json!({})))
                .await
                .unwrap()
                .assert_ok()
                .assert_json_path("data.username", "root")
                .assert_json_path("data.phone", "13800000001");
            app.call(user.request(
                "PATCH",
                "me/profile",
                json!({"name":"Admin","phone":"13800000002"}),
            ))
            .await
            .unwrap()
            .assert_status(422);
        }
    }
    db.statement("UPDATE users SET username='13800000001' WHERE id=2", &[])
        .await
        .unwrap();
    let guest = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
    app.call(guest.request(
        "POST",
        "login",
        json!({"login":"13800000001","password":"session-fixture"}),
    ))
    .await
    .unwrap()
    .assert_status(401);
}

#[tokio::test]
async fn personal_password_checks_share_one_limit_independent_of_member_creation() {
    let mut app = application().await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    for _ in 0..3 {
        app.call(admin.request("POST", "roles/members", json!({})))
            .await
            .unwrap()
            .assert_status(422);
    }
    for (method, path, status) in [
        ("PUT", "me/password", 422),
        ("DELETE", "me/devices", 404),
        ("DELETE", "me/other-sessions", 422),
        ("PUT", "me/password", 422),
        ("DELETE", "me/other-sessions", 422),
        ("DELETE", "me/devices", 429),
        ("PUT", "me/password", 429),
        ("POST", "roles/members", 422),
    ] {
        app.call(admin.request(method, path, json!({})))
            .await
            .unwrap()
            .assert_status(status);
    }
}

#[tokio::test]
async fn database_devices_can_be_listed_and_revoked_with_a_mixed_case_driver() {
    let mut app = Box::pin(host_with_session_driver(false, false, vec![], "DaTaBaSe")).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.get_schema_builder()
        .create("sessions", |table| {
            table.string("id", 255).primary();
            table.big_integer("user_id").nullable();
            table.string("ip_address", 45).nullable();
            table.text("user_agent").nullable();
            table.long_text("payload");
            table.integer("last_activity");
        })
        .await
        .unwrap();

    let current = Client::login(&mut app, "admin@example.test").await;
    let other = Client::login(&mut app, "admin@example.test").await;
    let devices = app
        .call(current.request("GET", "me/devices", json!({})))
        .await
        .unwrap();
    devices
        .assert_ok()
        .assert_json_path("data.listed", true)
        .assert_json_path("data.items.0.current", true)
        .assert_json_path("data.items.1.current", false);
    let device = devices.json()["data"]["items"][1]["device"].clone();
    assert!(device.as_str().is_some_and(|handle| handle.len() == 64));
    app.call(current.request(
        "DELETE",
        "me/devices",
        json!({"current_password":"session-fixture", "device":device}),
    ))
    .await
    .unwrap()
    .assert_status(204);
    app.call(other.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_status(401);
    app.call(current.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_ok();
}

#[tokio::test]
async fn logout_other_sessions_checks_password_and_preserves_current_device() {
    let mut app = application().await;
    let first = Client::login(&mut app, "admin@example.test").await;
    let second = Client::login(&mut app, "admin@example.test").await;
    let path = "me/other-sessions";
    let proof = json!({"current_password":"session-fixture"});
    let guest = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
    app.call(guest.request("DELETE", path, proof.clone()))
        .await
        .unwrap()
        .assert_status(401);
    for invalid in [
        json!({"current_password":"wrong"}),
        json!({"current_password":"session-fixture","id":2}),
    ] {
        app.call(first.request("DELETE", path, invalid))
            .await
            .unwrap()
            .assert_status(422);
    }
    app.call(second.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_ok();
    app.call(first.request("DELETE", path, proof.clone()))
        .await
        .unwrap()
        .assert_status(204);
    app.call(first.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_ok();
    app.call(second.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_status(401);
    app.app()
        .make::<dyn openrust::contracts::config::Repository>()
        .await
        .unwrap()
        .set("fortify", json!({}))
        .unwrap();
    app.call(first.request("DELETE", path, proof))
        .await
        .unwrap()
        .assert_status(404);
}

#[tokio::test]
async fn password_change_requires_proof_and_revokes_the_current_session() {
    let mut app = application().await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    let path = "me/password";
    let next = "六个字符刚好";
    let body =
        json!({"current_password":"session-fixture","password":next,"password_confirmation":next});
    let guest = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
    app.call(guest.request("PUT", path, body.clone()))
        .await
        .unwrap()
        .assert_status(401);
    for (field, value) in [
        ("current_password", "bad"),
        ("password_confirmation", "bad"),
        ("id", "2"),
    ] {
        let mut invalid = body.clone();
        invalid[field] = json!(value);
        app.call(admin.request("PUT", path, invalid))
            .await
            .unwrap()
            .assert_status(422);
    }
    app.call(admin.request(
        "PUT",
        path,
        json!({"current_password":"session-fixture","password":"五个字符短","password_confirmation":"五个字符短"}),
    ))
    .await
    .unwrap()
    .assert_status(422);
    app.call(admin.request("PUT", path, body))
        .await
        .unwrap()
        .assert_status(204);
    app.call(admin.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_status(401);
    for (password, status) in [("session-fixture", 401), (next, 200)] {
        let client = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
        app.call(client.request(
            "POST",
            "login",
            json!({"email":"admin@example.test","password":password}),
        ))
        .await
        .unwrap()
        .assert_status(status);
    }
}

#[tokio::test]
async fn host_profile_management_disables_direct_updates() {
    let mut app = application().await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    app.app()
        .make::<dyn openrust::contracts::config::Repository>()
        .await
        .unwrap()
        .set("fortify", json!({}))
        .unwrap();
    app.call(admin.request("GET", "me/profile", json!({})))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.editable", false);
    app.call(admin.request("PATCH", "me/profile", json!({"name":"禁止修改"})))
        .await
        .unwrap()
        .assert_status(404);
    app.call(admin.request("PUT", "me/avatar", json!({"original":null,"media_id":null})))
        .await
        .unwrap()
        .assert_status(404);
    app.call(admin.request("PUT", "me/password", json!({})))
        .await
        .unwrap()
        .assert_status(404);
    for method in ["GET", "PUT"] {
        app.call(admin.request(method, "roles/members/2/password", json!({})))
            .await
            .unwrap()
            .assert_status(404);
    }
    app.call(admin.request("GET", "me/profile", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.name", "用户");
}

#[tokio::test]
async fn member_directory_limits_role_disclosure_and_rechecks_stale_grants() {
    let mut app = application().await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("INSERT INTO users(id,email,password) SELECT 2,'manager@example.test',password FROM users WHERE id=1",&[]).await.unwrap();
    db.statement("INSERT INTO users(id,email,password) SELECT 3,'member@example.test',password FROM users WHERE id=1",&[]).await.unwrap();
    let admin = Client::login(&mut app, "admin@example.test").await;
    for (name, abilities) in [
        ("成员专员", json!(["admin.access", "admin.users.manage"])),
        ("准入", json!(["admin.access"])),
        ("报表", json!(["report.view_any"])),
    ] {
        app.call(admin.request("POST", "roles", json!({"name":name,"abilities":abilities})))
            .await
            .unwrap()
            .assert_status(201);
    }
    for path in ["roles/2/users/2", "roles/3/users/3", "roles/4/users/3"] {
        app.call(admin.request("PUT", path, json!({})))
            .await
            .unwrap()
            .assert_status(204);
    }
    let manager = Client::login(&mut app, "manager@example.test").await;
    let reset = "roles/members/3/password";
    app.call(admin.request("GET", reset, json!({})))
        .await
        .unwrap()
        .assert_ok();
    // 仅获委派权限的非内置管理员，以及不能授出目标全部权限的管理员都不能接管账号。
    db.statement(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES(2,'admin.users.reset_password')",
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "DELETE FROM admin_role_permissions WHERE role_id=1 AND ability='report.view_any'",
        &[],
    )
    .await
    .unwrap();
    for operator in [&manager, &admin] {
        for method in ["GET", "PUT"] {
            app.call(operator.request(method, reset, json!({})))
                .await
                .unwrap()
                .assert_status(403);
        }
    }
    db.statement(
        "DELETE FROM admin_role_permissions WHERE role_id=2 AND ability='admin.users.reset_password'",
        &[],
    )
    .await
    .unwrap();
    db.statement(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES(1,'report.view_any')",
        &[],
    )
    .await
    .unwrap();
    let devices = "roles/members/3/devices";
    for method in ["GET", "DELETE"] {
        app.call(manager.request(method, devices, json!({})))
            .await
            .unwrap()
            .assert_status(403);
    }
    db.statement(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES(2,'admin.sessions.view')",
        &[],
    )
    .await
    .unwrap();
    app.call(manager.request("GET", devices, json!({})))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.listed", json!(false))
        .assert_json_path("data.items", json!([]));
    app.call(manager.request("DELETE", devices, json!({})))
        .await
        .unwrap()
        .assert_status(403);
    for target in [1, 2] {
        app.call(manager.request("GET", &format!("roles/members/{target}/devices"), json!({})))
            .await
            .unwrap()
            .assert_status(403);
    }
    db.statement(
        "DELETE FROM admin_role_permissions WHERE role_id=2 AND ability='admin.sessions.view'",
        &[],
    )
    .await
    .unwrap();
    app.call(manager.request("GET", devices, json!({})))
        .await
        .unwrap()
        .assert_status(403);
    #[cfg(feature = "excel")]
    {
        use calamine::{Reader, Xlsx};
        let path = "roles/members/export";
        app.call(manager.request("POST", path, json!({"ids":[3]})))
            .await
            .unwrap()
            .assert_status(403);
        db.statement(
            "INSERT INTO admin_role_permissions(role_id,ability) VALUES(2,'admin.users.export')",
            &[],
        )
        .await
        .unwrap();
        db.statement("UPDATE users SET name='=1+1' WHERE id=3", &[])
            .await
            .unwrap();
        for (ids, status) in [
            (vec![1, 3], 403),
            (vec![2], 403),
            (vec![3, 3], 422),
            (vec![3, 99], 404),
        ] {
            app.call(manager.request("POST", path, json!({"ids":ids})))
                .await
                .unwrap()
                .assert_status(status);
        }
        let response = app
            .call(manager.request("POST", path, json!({"ids":[3]})))
            .await
            .unwrap();
        response.assert_ok().assert_download("members.xlsx");
        let mut book = Xlsx::new(std::io::Cursor::new(response.body())).unwrap();
        let range = book.worksheet_range_at(0).unwrap().unwrap();
        assert_eq!(
            range
                .rows()
                .map(|row| row.iter().map(ToString::to_string).collect::<Vec<_>>())
                .collect::<Vec<_>>(),
            [
                ["id", "name", "roles", "status"],
                ["3", "=1+1", "准入", "granted"]
            ]
        );
        assert!(book.worksheet_formula("Sheet1").unwrap().is_empty());
        db.statement(
            "DELETE FROM admin_role_permissions WHERE role_id=2 AND ability='admin.users.export'",
            &[],
        )
        .await
        .unwrap();
        app.call(manager.request("POST", path, json!({"ids":[3]})))
            .await
            .unwrap()
            .assert_status(403);
    }
    app.call(manager.request("PUT", "roles/members/suspensions", json!({"ids":[3]})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(manager.request("PUT", "roles/members/3/suspension", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    for path in ["dashboard/system", "dashboard/routes", "dashboard/packages"] {
        app.call(manager.request("GET", path, json!({})))
            .await
            .unwrap()
            .assert_status(403);
    }
    let directory = app
        .call(manager.request("GET", "roles/members", json!({})))
        .await
        .unwrap();
    directory
        .assert_ok()
        .assert_json_path("data.organization", json!(null))
        .assert_json_path(
            "data.roles",
            json!([{"id":2,"name":"成员专员"},{"id":3,"name":"准入"}]),
        )
        .assert_json_path("data.items.0.role_ids", json!([]))
        .assert_json_path("data.items.1.id", 3)
        .assert_json_path("data.items.1.role_ids", json!([3]));
    assert!(
        directory.json()["data"]["items"][0]
            .get("assignments")
            .is_none()
    );
    app.call(manager.request("GET", "roles/members?assignment=departments:1", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(admin.request(
        "PUT",
        "roles/3",
        json!({"name":"准入","abilities":["admin.access","report.view_any"]}),
    ))
    .await
    .unwrap()
    .assert_ok();
    for method in ["PUT", "DELETE"] {
        app.call(manager.request(method, "roles/3/users/3", json!({})))
            .await
            .unwrap()
            .assert_status(403);
    }
    app.call(admin.request("GET", "roles/members?search=3", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.items.0.role_ids", json!([3, 4]));
}

#[tokio::test]
async fn member_identifiers_require_opt_in_and_remain_unambiguous() {
    let mut app = application().await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    for sql in [
        "ALTER TABLE users ADD COLUMN username TEXT",
        "ALTER TABLE users ADD COLUMN phone TEXT",
        "UPDATE users SET username='root',phone='13800000001' WHERE id=1",
    ] {
        db.statement(sql, &[]).await.unwrap();
    }
    let config = app
        .app()
        .make::<dyn openrust::contracts::config::Repository>()
        .await
        .unwrap();
    config
        .set("admin.login_fields", json!(["email", "username", "phone"]))
        .unwrap();
    let admin = Client::login(&mut app, "admin@example.test").await;
    app.call(admin.request(
        "POST",
        "roles",
        json!({"name":"专员","abilities":["admin.access","admin.users.manage"]}),
    ))
    .await
    .unwrap()
    .assert_status(201);
    let path = "roles/members";
    let account = json!({"role_id":2,"name":"成员","email":"member@example.test","password":"session-fixture","password_confirmation":"session-fixture","username":"member","phone":"13800000002"});
    app.call(admin.request("POST", path, account.clone()))
        .await
        .unwrap()
        .assert_status(422);
    config
        .set(
            "admin.member_fields",
            json!(["username", "phone", "email", "password"]),
        )
        .unwrap();
    let mut incomplete = account.clone();
    let values = incomplete.as_object_mut().unwrap();
    values.remove("username");
    values.remove("phone");
    for (login, expected) in [
        (json!(["username", "phone"]), json!(["username", "phone"])),
        (json!(["phone"]), json!(["phone"])),
    ] {
        config.set("admin.login_fields", login).unwrap();
        app.call(admin.request("GET", path, json!({})))
            .await
            .unwrap()
            .assert_json_path("data.initial_identifiers", expected);
        app.call(admin.request("POST", path, incomplete.clone()))
            .await
            .unwrap()
            .assert_status(422);
    }
    config.set("admin.member_fields", json!([])).unwrap();
    app.call(admin.request("GET", path, json!({})))
        .await
        .unwrap()
        .assert_json_path("data.initial_identifiers", json!([]));
    app.call(admin.request("POST", path, incomplete))
        .await
        .unwrap()
        .assert_status(422);
    config
        .set("admin.login_fields", json!(["username", "phone"]))
        .unwrap();
    config
        .set("admin.member_fields", json!(["username", "phone"]))
        .unwrap();
    app.call(admin.request("POST", path, account))
        .await
        .unwrap()
        .assert_status(201);
    config
        .set("admin.login_fields", json!(["email", "username", "phone"]))
        .unwrap();
    app.call(admin.request("GET", path, json!({})))
        .await
        .unwrap()
        .assert_json_path("data.initial_identifiers", json!(null));
    for (key, value, status) in [
        ("username", "root", 409),
        ("phone", "13800000001", 409),
        ("username", "admin@example.test", 422),
        ("phone", "not-a-phone", 422),
        ("username", "13800000003", 422),
        ("email", "changed@example.test", 422),
    ] {
        app.call(admin.request(
            "PATCH",
            "roles/members/2",
            json!({"name":"成员",(key):value}),
        ))
        .await
        .unwrap()
        .assert_status(status);
    }
    app.call(admin.request(
        "PATCH",
        "roles/members/2",
        json!({"name":"成员","username":"作者_2","phone":"+8613800000002"}),
    ))
    .await
    .unwrap()
    .assert_status(204);
    app.call(admin.request("GET", path, json!({})))
        .await
        .unwrap()
        .assert_json_path("data.member_fields", json!(["username", "phone"]))
        .assert_json_path("data.items.0.username", "作者_2");
    let lookup = "roles/members/lookup";
    for login in ["MEMBER@example.test", "作者_2", "+8613800000002"] {
        app.call(admin.request("POST", lookup, json!({"login":login})))
            .await
            .unwrap()
            .assert_ok()
            .assert_json_path("meta.total", 1)
            .assert_json_path("data.items.0.id", 2);
    }
    for login in ["root", "作者%", "13800000002"] {
        app.call(admin.request("POST", lookup, json!({"login":login})))
            .await
            .unwrap()
            .assert_ok()
            .assert_json_path("meta.total", 0);
    }
    config
        .set("admin.member_fields", json!(["username"]))
        .unwrap();
    app.call(admin.request("POST", lookup, json!({"login":"+8613800000002"})))
        .await
        .unwrap()
        .assert_json_path("meta.total", 0);
    for (login, status) in [
        ("member", 401),
        ("13800000002", 401),
        ("作者_2", 200),
        ("+8613800000002", 200),
    ] {
        let guest = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
        app.call(guest.request(
            "POST",
            "login",
            json!({"login":login,"password":"session-fixture"}),
        ))
        .await
        .unwrap()
        .assert_status(status);
    }
    let manager = Client::login(&mut app, "member@example.test").await;
    app.call(manager.request("POST", lookup, json!({"login":"root"})))
        .await
        .unwrap()
        .assert_status(403);
    let directory = app
        .call(manager.request("GET", path, json!({})))
        .await
        .unwrap();
    directory
        .assert_json_path("data.member_fields", json!([]))
        .assert_dont_see("13800000001");
}

#[tokio::test]
async fn account_creation_commits_with_role_and_limits_profile_edits() {
    let mut app = application().await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    let path = "roles/members";
    app.call(admin.request("GET", "roles/members?sort=created_at", json!({})))
        .await
        .unwrap()
        .assert_status(422);
    app.call(admin.request("GET", "roles/members?created_from=2024-01-01", json!({})))
        .await
        .unwrap()
        .assert_status(422);
    for (name, abilities) in [
        ("成员专员", json!(["admin.access", "admin.users.manage"])),
        ("无准入", json!(["report.view_any"])),
    ] {
        app.call(admin.request("POST", "roles", json!({"name":name,"abilities":abilities})))
            .await
            .unwrap()
            .assert_status(201);
    }
    app.call(admin.request("GET", path, json!({})))
        .await
        .unwrap()
        .assert_json_path("data.initial_roles", json!([2]));
    let mut body = json!({"name":" 新成员 ","email":"New@example.test","password":"session-fixture","password_confirmation":"session-fixture","role_id":2});
    for (key, value, status) in [
        ("role_id", json!(1), 403),
        ("role_id", json!(3), 422),
        ("password_confirmation", json!("wrong"), 422),
        ("id", json!(5), 422),
    ] {
        let mut invalid = body.clone();
        invalid[key] = value;
        app.call(admin.request("POST", path, invalid))
            .await
            .unwrap()
            .assert_status(status);
    }
    app.call(admin.request("POST", path, body.clone()))
        .await
        .unwrap()
        .assert_status(201)
        .assert_json_path("data", json!({"id":2}));
    app.call(admin.request("POST", path, body.clone()))
        .await
        .unwrap()
        .assert_status(409);
    let member = Client::login(&mut app, "new@example.test").await;
    app.call(member.request("GET", path, json!({})))
        .await
        .unwrap()
        .assert_json_path("data.manage_accounts", false);
    body["email"] = json!("third@example.test");
    app.call(member.request("POST", path, body.clone()))
        .await
        .unwrap()
        .assert_status(403);
    for (client, user, input, status) in [
        (&member, 1, json!({"name":"越权"}), 403),
        (&admin, 1, json!({"name":"自己"}), 403),
        (
            &admin,
            2,
            json!({"name":"越权","email":"other@example.test"}),
            422,
        ),
        (&admin, 2, json!({"name":"编辑"}), 204),
    ] {
        app.call(client.request("PATCH", &format!("{path}/{user}"), input))
            .await
            .unwrap()
            .assert_status(status);
    }
    app.call(member.request("GET", "me/profile", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.name", "编辑")
        .assert_json_path("data.email", "new@example.test");
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("CREATE TRIGGER deny_member BEFORE INSERT ON admin_role_users BEGIN SELECT RAISE(ABORT,'deny'); END",&[]).await.unwrap();
    app.call(admin.request("POST", path, body))
        .await
        .unwrap()
        .assert_status(500);
    assert!(
        !db.table("users")
            .r#where("email", "=", "third@example.test")
            .exists()
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn bulk_access_rejects_protected_targets_and_rolls_back_failed_writes() {
    let mut app = application().await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("INSERT INTO users(id,email) VALUES(2,'a@example.test'),(3,'b@example.test'),(4,'root@example.test')",&[]).await.unwrap();
    db.statement(
        "INSERT INTO admin_role_users(role_id,user_id) VALUES(1,4)",
        &[],
    )
    .await
    .unwrap();
    let admin = Client::login(&mut app, "admin@example.test").await;
    let path = "roles/members/suspensions";
    for (ids, status) in [
        (vec![], 422),
        (vec![2, 2], 422),
        (vec![2, 1], 403),
        (vec![2, 4], 403),
        (vec![2, 99], 404),
    ] {
        app.call(admin.request("PUT", path, json!({"ids":ids})))
            .await
            .unwrap()
            .assert_status(status);
        assert_eq!(
            db.table("admin_suspensions")
                .count_column("*")
                .await
                .unwrap(),
            0
        );
    }
    db.statement("CREATE TRIGGER deny_suspend BEFORE INSERT ON admin_suspensions WHEN NEW.user_id=3 BEGIN SELECT RAISE(ABORT,'deny'); END",&[]).await.unwrap();
    app.call(admin.request("PUT", path, json!({"ids":[3,2]})))
        .await
        .unwrap()
        .assert_status(500);
    assert_eq!(
        db.table("admin_suspensions")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn releasing_a_retired_scope_rolls_back_department_links_on_error() {
    let mut app = application().await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let admin = Client::login(&mut app, "admin@example.test").await;
    let path = "roles/2/scopes/retired";
    let body = json!({"resource":"old-reports","operation":"write","original":{"mode":"selected","departments":[5]}});
    for statement in [
        "INSERT INTO admin_roles(name) VALUES('旧报表')",
        "INSERT INTO admin_data_scopes(role_id,resource,operation,mode) VALUES(2,'old-reports','write','selected')",
        "INSERT INTO admin_scope_departments(role_id,resource,operation,department_id) VALUES(2,'old-reports','write',5)",
        "CREATE TRIGGER prevent_release BEFORE DELETE ON admin_data_scopes BEGIN SELECT RAISE(ABORT,'fixture'); END",
    ] {
        db.statement(statement, &[]).await.unwrap();
    }
    app.call(admin.request("DELETE", "roles/1/scopes/retired", body.clone()))
        .await
        .unwrap()
        .assert_status(403);
    app.call(admin.request(
        "DELETE",
        path,
        json!({"operation":"write","resource":"old-reports"}),
    ))
    .await
    .unwrap()
    .assert_status(422);
    app.call(admin.request("DELETE", path, body.clone()))
        .await
        .unwrap()
        .assert_status(500);
    app.call(admin.request("GET", "roles/scopes", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.retired.0.departments", json!([5]));
    db.statement("DROP TRIGGER prevent_release", &[])
        .await
        .unwrap();
    app.call(admin.request("DELETE", path, body.clone()))
        .await
        .unwrap()
        .assert_status(204);
    app.call(admin.request("DELETE", path, body))
        .await
        .unwrap()
        .assert_status(409);
}

#[tokio::test]
async fn synchronizing_permissions_protects_builtin_and_unassignable_roles() {
    let mut app = application().await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let admin = Client::login(&mut app, "admin@example.test").await;
    app.call(admin.request(
        "POST",
        "roles",
        json!({"name":"临时角色","abilities":["admin.access","report.view_any"]}),
    ))
    .await
    .unwrap()
    .assert_status(201);
    db.statement("INSERT INTO admin_role_permissions(role_id,ability) VALUES(1,'obsolete.read'),(2,'obsolete.read')",&[]).await.unwrap();
    let body = json!({"name":"临时角色","original":["admin.access","obsolete.read","report.view_any"],"inactive":["obsolete.read"]});
    let path = "roles/2/permissions/sync";
    app.call(admin.request("POST", "roles/1/permissions/sync", body.clone()))
        .await
        .unwrap()
        .assert_status(403);
    app.call(admin.request("GET", "permissions", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.stale.0.role", 2);
    db.statement(
        "DELETE FROM admin_role_permissions WHERE role_id=1 AND ability='report.view_any'",
        &[],
    )
    .await
    .unwrap();
    app.call(admin.request("GET", "permissions", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.stale", json!([]));
    app.call(admin.request("POST", path, body.clone()))
        .await
        .unwrap()
        .assert_status(403);
    db.statement(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES(1,'report.view_any')",
        &[],
    )
    .await
    .unwrap();
    app.call(admin.request("POST", path, body.clone()))
        .await
        .unwrap()
        .assert_json_path("data.removed", 1);
    app.call(admin.request("POST", path, body))
        .await
        .unwrap()
        .assert_status(409);
    app.call(admin.request("GET", "roles?search=role-2", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.0.editable", true);
}

#[tokio::test]
async fn copying_roles_requires_delegable_permissions_and_preserves_scope_protection() {
    let mut app = application().await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("INSERT INTO users(id,email,password) SELECT 2,'manager@example.test',password FROM users WHERE id=1",&[]).await.unwrap();
    let admin = Client::login(&mut app, "admin@example.test").await;
    for (name, ability) in [
        ("角色专员", "admin.roles.manage"),
        ("活动编辑", "admin.media.upload"),
    ] {
        app.call(admin.request(
            "POST",
            "roles",
            json!({"name":name,"abilities":["admin.access",ability]}),
        ))
        .await
        .unwrap()
        .assert_status(201);
    }
    app.call(admin.request("PUT", "roles/2/users/2", json!({})))
        .await
        .unwrap()
        .assert_status(204);
    let manager = Client::login(&mut app, "manager@example.test").await;
    let original = json!({"name":"活动编辑","code":"role-3","description":"","abilities":["admin.access","admin.media.upload"]});
    let payload = json!({"name":"复核编辑","original":original});
    app.call(manager.request("GET", "roles?search=role-3", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.0.editable", false);
    app.call(manager.request("POST", "roles/3/copy", payload.clone()))
        .await
        .unwrap()
        .assert_status(403);
    app.call(admin.request("POST", "roles/1/copy", payload.clone()))
        .await
        .unwrap()
        .assert_status(403);
    db.statement(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES(2,'admin.media.upload')",
        &[],
    )
    .await
    .unwrap();
    db.statement("INSERT INTO admin_data_scopes(role_id,resource,operation,mode) VALUES(3,'articles','read','own')",&[]).await.unwrap();
    app.call(manager.request("POST", "roles/3/copy", payload.clone()))
        .await
        .unwrap()
        .assert_status(403);
    db.statement("CREATE TRIGGER refuse_scope BEFORE INSERT ON admin_data_scopes BEGIN SELECT RAISE(ABORT,'fixture'); END",&[]).await.unwrap();
    app.call(admin.request("POST", "roles/3/copy", payload.clone()))
        .await
        .unwrap()
        .assert_status(500);
    assert_eq!(db.table("admin_roles").count_column("*").await.unwrap(), 3);
    db.statement("DROP TRIGGER refuse_scope", &[])
        .await
        .unwrap();
    app.call(admin.request("POST", "roles/3/copy", payload))
        .await
        .unwrap()
        .assert_status(201);
    app.call(admin.request("GET", "roles?kind=invalid", json!({})))
        .await
        .unwrap()
        .assert_status(422);
}

#[tokio::test]
async fn role_changes_apply_to_live_sessions_and_protect_administrators() {
    let mut app = application().await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("INSERT INTO users(id,email,password) SELECT 2,'reader@example.test',password FROM users WHERE id=1",&[]).await.unwrap();
    let admin = Client::login(&mut app, "admin@example.test").await;
    // 各阶段共享登录态，分开轮询以限制调试构建的栈占用。
    Box::pin(assign_reader_role(&mut app, &admin)).await;
    let reader = Client::login(&mut app, "reader@example.test").await;
    Box::pin(verify_member_access(&mut app, &admin, &reader)).await;
    Box::pin(verify_role_menus(&mut app, &db, &admin, &reader)).await;
    Box::pin(verify_role_revocation(&mut app, &admin, &reader)).await;
}

async fn assign_reader_role(app: &mut TestApp, admin: &Client) {
    let role = json!({"name":"读者","abilities":["admin.access","report.view_any"]});
    app.call(admin.request("POST", "roles", json!({"name":"","abilities":[]})))
        .await
        .unwrap()
        .assert_status(422);
    app.call(admin.request(
        "POST",
        "roles",
        json!({"name":"未知","abilities":["unknown"]}),
    ))
    .await
    .unwrap()
    .assert_status(403);
    app.call(admin.request("POST", "roles", role.clone()))
        .await
        .unwrap()
        .assert_status(201)
        .assert_json_path("data.id", 2);
    app.call(admin.request("GET", "roles", json!({})))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.1.name", "读者");
    app.call(admin.request("PUT", "roles/1", role.clone()))
        .await
        .unwrap()
        .assert_status(403);
    app.call(admin.request("PUT", "roles/2/users/1", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    for query in ["", "?search=2", "?search=%E7%94%A8"] {
        app.call(admin.request("GET", &format!("roles/2/candidates{query}"), json!({})))
            .await
            .unwrap()
            .assert_ok()
            .assert_json_path("data", json!([{"id":2,"name":"用户"}]))
            .assert_json_path("meta.total", 1);
    }
    app.call(admin.request("GET", "roles/2/candidates?search=reader", json!({})))
        .await
        .unwrap()
        .assert_json_path("data", json!([]));
    app.call(admin.request("GET", "roles/2/candidates?page=2", json!({})))
        .await
        .unwrap()
        .assert_json_path("data", json!([]))
        .assert_json_path("meta.total", 1);
    app.call(admin.request("PUT", "roles/2/users/2", json!({})))
        .await
        .unwrap()
        .assert_status(204);
    app.call(admin.request("DELETE", "roles/2", json!({})))
        .await
        .unwrap()
        .assert_status(409);
}

async fn verify_member_access(app: &mut TestApp, admin: &Client, reader: &Client) {
    let suspension = "roles/members/2/suspension";
    app.call(admin.request("PUT", "roles/members/1/suspension", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    for _ in 0..2 {
        app.call(admin.request("PUT", suspension, json!({})))
            .await
            .unwrap()
            .assert_status(204);
    }
    app.call(reader.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(reader.request("GET", "session", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.allowed", false)
        .assert_json_path("data.profile_available", false)
        .assert_json_path("data.password_update", json!(null));
    app.call(admin.request("GET", "roles/members?search=2", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.items.0.suspended", true);
    app.call(admin.request("DELETE", suspension, json!({})))
        .await
        .unwrap()
        .assert_status(204);
    app.call(reader.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_ok();
    let profile = "me/profile";
    app.call(reader.request("GET", "roles/members", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(reader.request("GET", "roles/members?group_id=0", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(reader.request("PUT", "roles/groups/1/members", json!({"ids":[2]})))
        .await
        .unwrap()
        .assert_status(403);
    let directory = app
        .call(admin.request("GET", "roles/members?search=2", json!({})))
        .await
        .unwrap();
    let mut expected = json!({"id":2,"name":"用户","email":"reader@example.test","role_ids":[2],"group_ids":[],"assignments":[],"status":"granted","suspended":false,"can_suspend":true,"can_view_devices":true,"can_reset_password":true,"can_export":cfg!(feature="excel")});
    if cfg!(feature = "activitylog") {
        let history = app
            .call(admin.request("GET", "audit?actor=2&event=admin.api.login", json!({})))
            .await
            .unwrap();
        let login = &history.json()["data"]["items"][0];
        assert!(login["created_at"].is_i64());
        expected["last_login"] = json!({"created_at":login["created_at"],"ip":login["ip"]});
    }
    directory
        .assert_ok()
        .assert_json_path("data.roles", json!([{"id":2,"name":"读者"}]))
        .assert_json_path("data.groups", json!([]))
        .assert_json_path("data.items", json!([expected]))
        .assert_json_path("meta.total", 1);
    app.call(admin.request("GET", "roles/members?page=2", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.items", json!([]))
        .assert_json_path("meta.total", 1);
    app.call(admin.request("GET", "roles/members?page=0", json!({})))
        .await
        .unwrap()
        .assert_status(422);
    app.call(reader.request("GET",profile,json!({}))).await.unwrap().assert_ok().assert_json_path("data",json!({"id":2,"name":"用户","email":"reader@example.test","roles":["读者"],"editable":true}));
    for body in [
        json!({"id":1,"name":"冒名"}),
        json!({"abilities":["admin.roles.manage"],"name":"越权"}),
        json!({"email":"other@example.test"}),
    ] {
        app.call(reader.request("PATCH", profile, body))
            .await
            .unwrap()
            .assert_status(422);
    }
    for name in [
        json!(null),
        json!("  "),
        json!(false),
        json!("字".repeat(101)),
    ] {
        let invalid = app
            .call(reader.request("PATCH", profile, json!({"name":name})))
            .await
            .unwrap();
        invalid.assert_status(422);
        assert!(invalid.json()["errors"]["name"].is_array());
    }
    app.call(reader.request("PATCH", profile, json!({"name":" 阅读者 "})))
        .await
        .unwrap()
        .assert_status(204);
    app.call(reader.request("GET", profile, json!({})))
        .await
        .unwrap()
        .assert_json_path("data.name", "阅读者");
    app.call(admin.request("GET", profile, json!({})))
        .await
        .unwrap()
        .assert_json_path("data.name", "用户");
    app.call(admin.request("GET", "roles/2/candidates", json!({})))
        .await
        .unwrap()
        .assert_json_path("meta.total", 0);
    app.call(reader.request("GET", "roles/2/candidates", json!({})))
        .await
        .unwrap()
        .assert_status(403);
}

async fn verify_role_menus(
    app: &mut TestApp,
    db: &openrust::database::Connection,
    admin: &Client,
    reader: &Client,
) {
    let layout = json!({"items":[{"resource":"reports","label":"报表","group":"统计"},{"resource":"roles","label":"角色","group":"系统"},{"resource":"menus","label":"导航","group":"系统"}]});
    app.call(reader.request("PUT", "menus", layout.clone()))
        .await
        .unwrap()
        .assert_status(403);
    app.call(admin.request("PUT", "menus", layout.clone()))
        .await
        .unwrap()
        .assert_status(204);
    app.call(admin.request(
        "PUT",
        "menus",
        json!({"items":[{"resource":"unknown","label":"未登记"}]}),
    ))
    .await
    .unwrap()
    .assert_status(403);
    app.call(admin.request(
        "PUT",
        "menus",
        json!({"items":[layout["items"][0],layout["items"][0]]}),
    ))
    .await
    .unwrap()
    .assert_status(422);
    app.call(admin.request("GET", "menus", json!({})))
        .await
        .unwrap()
        .assert_json_path("data", expected_menus(layout["items"].clone(), 3));
    let config = app
        .app()
        .make::<dyn openrust::contracts::config::Repository>()
        .await
        .unwrap();
    config
        .set(
            "admin.personal_pages",
            json!(["reports", "roles", "missing"]),
        )
        .unwrap();
    let mut personal = layout["items"].clone();
    personal[0]["personal"] = json!(true);
    app.call(admin.request("GET", "menus", json!({})))
        .await
        .unwrap()
        .assert_json_path("data", expected_menus(personal, 3));
    config.set("admin.personal_pages", json!([])).unwrap();
    for stale in [
        json!([{"resource":"reports","label":"周报","group":"统计"}]),
        json!([{"resource":"reports","label":"报表","group":"商务"}]),
        json!([layout["items"][1], layout["items"][0]]),
    ] {
        let items = if stale.as_array().unwrap().len() == 1 {
            json!([layout["items"][0]])
        } else {
            json!([layout["items"][0], layout["items"][1]])
        };
        app.call(admin.request("PUT", "menus", json!({"items":items,"original":stale})))
            .await
            .unwrap()
            .assert_status(409);
    }
    app.call(admin.request(
        "PUT",
        "menus",
        json!({"original":[layout["items"][0]],"items":[{"resource":"reports","label":"月报"}]}),
    ))
    .await
    .unwrap()
    .assert_status(204);
    app.call(admin.request("GET", "menus", json!({})))
        .await
        .unwrap()
        .assert_json_path(
            "data",
            expected_menus(json!([{"resource":"reports","label":"月报"},layout["items"][1],layout["items"][2]]),3),
        );
    assert_eq!(
        db.table("admin_menus")
            .where_null("resource")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
}

async fn verify_role_revocation(app: &mut TestApp, admin: &Client, reader: &Client) {
    let profile = "me/profile";
    let members = app
        .call(admin.request("GET", "roles/2/users?page=1", json!({})))
        .await
        .unwrap();
    members
        .assert_ok()
        .assert_json_path("data", json!([{"id":2,"name":"阅读者"}]))
        .assert_json_path("meta.total", 1);
    app.call(reader.request("GET", "roles/2/users", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(reader.request("GET", "menus", json!({})))
        .await
        .unwrap()
        .assert_json_path("data", json!([{"resource":"reports","label":"月报"},{"resource":"notifications","label":"消息中心","personal":true}]));
    app.call(reader.request("PUT", "roles/1/users/2", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(reader.request(
        "PUT",
        "roles/2",
        json!({"name":"读者","abilities":["admin.roles.manage"]}),
    ))
    .await
    .unwrap()
    .assert_status(403);
    app.call(admin.request(
        "PUT",
        "roles/2",
        json!({"name":"读者","abilities":["admin.access"]}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.call(reader.request("GET", "menus", json!({})))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path(
            "data",
            json!([{"resource":"notifications","label":"消息中心","personal":true}]),
        );
    app.call(admin.request("DELETE", "roles/2/users/2", json!({})))
        .await
        .unwrap()
        .assert_status(204);
    app.call(admin.request("GET", "roles/members", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.items.0.role_ids", json!([]));
    app.call(reader.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(reader.request("PATCH", profile, json!({"name":"撤权后"})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(admin.request("DELETE", "roles/2", json!({})))
        .await
        .unwrap()
        .assert_status(204);
}
