use super::*;
use openrust::{
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};
use openrust_admin::{Field, FieldType, SettingsPage};
use openrust_settings::{SettingsGroup, SettingsResult, SettingsServiceProvider};

#[tokio::test]
async fn absolute_session_deadline_is_per_device_and_never_slides() {
    let mut app = host(true).await;
    app.freeze_second().await.unwrap();
    let first = Client::login(&mut app, "admin@example.test").await;
    let second = Client::login(&mut app, "admin@example.test").await;
    let path = "settings/ui_security";
    let original = app
        .call(first.request("GET", path, json!({})))
        .await
        .unwrap()
        .json()["data"]["values"]
        .clone();
    assert_eq!(original["session_minutes"], 0);
    app.travel(3).minutes().await.unwrap();
    let later = Client::login(&mut app, "admin@example.test").await;
    app.call(later.request(
        "PATCH",
        path,
        json!({"original":original,"values":{"session_minutes":5}}),
    ))
    .await
    .unwrap()
    .assert_status(204);
    app.travel(119).seconds().await.unwrap();
    app.call(first.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_ok();
    app.travel(1).second().await.unwrap();
    app.call(first.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_status(401);
    let expired = app
        .call(second.request("GET", "session", json!({})))
        .await
        .unwrap();
    expired
        .assert_ok()
        .assert_json_path("data.authenticated", json!(false))
        .assert_json_path("data.allowed", json!(false));
    assert_ne!(expired.json()["data"]["csrf_token"], second.token);
    app.call(second.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_status(401);
    app.call(later.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_ok();
    let again = Client::login(&mut app, "admin@example.test").await;
    app.call(again.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_ok();
}

#[tokio::test]
async fn sms_login_binds_the_code_to_the_session_and_checks_access_again() {
    use openrust::notifications::{
        ChannelManager, Notifiable, Notification, NotificationFuture, NotificationResult,
        NotificationRoute,
        channels::{Channel, ChannelResponse},
        sms::{SmsSubmission, SmsSubmissionStatus},
    };
    #[derive(Default)]
    struct Phone(std::sync::Mutex<String>);
    impl Channel for Phone {
        fn send<'a>(
            &'a self,
            recipient: &'a dyn Notifiable,
            notice: &'a dyn Notification,
        ) -> NotificationFuture<'a, NotificationResult<Option<ChannelResponse>>> {
            Box::pin(async move {
                let Some(NotificationRoute::Sms(to)) =
                    recipient.route_notification_for("sms", notice)?
                else {
                    panic!()
                };
                assert_eq!(to, "+8613800000001");
                let sms = notice.to_sms(recipient, to)?.unwrap();
                *self.0.lock().unwrap() = sms.content().split_whitespace().last().unwrap().into();
                Ok(Some(ChannelResponse::Sms(SmsSubmission::new(
                    "fixture".into(),
                    SmsSubmissionStatus::Accepted,
                    vec![],
                ))))
            })
        }
    }
    let mut app = host(true).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("ALTER TABLE users ADD COLUMN phone TEXT", &[])
        .await
        .unwrap();
    db.statement("UPDATE users SET phone='+8613800000001' WHERE id=1", &[])
        .await
        .unwrap();
    let config = app
        .app()
        .make::<dyn openrust::contracts::config::Repository>()
        .await
        .unwrap();
    config
        .set("admin.login_fields", json!(["email", "phone"]))
        .unwrap();
    let phone = std::sync::Arc::new(Phone::default());
    app.app()
        .make::<ChannelManager>()
        .await
        .unwrap()
        .extend("sms", phone.clone());
    let admin = Client::login(&mut app, "admin@example.test").await;
    let path = "settings/ui_security";
    let original = app
        .call(admin.request("GET", path, json!({})))
        .await
        .unwrap()
        .json()["data"]["values"]
        .clone();
    let change = json!({"original":original,"values":{"sms_code":true,"password_login":false}});
    config
        .set(
            "sms",
            json!({"default":"main","drivers":{"main":{"driver":"fixture"}}}),
        )
        .unwrap();
    db.statement(
        "INSERT INTO users(id,email,phone) VALUES (2,'other@example.test','+8613800000001')",
        &[],
    )
    .await
    .unwrap();
    for sql in [
        "UPDATE users SET phone=NULL WHERE id=1",
        "UPDATE users SET phone='13800000001' WHERE id=1",
        "UPDATE users SET phone='+8613800000001' WHERE id=1",
    ] {
        db.statement(sql, &[]).await.unwrap();
        app.call(admin.request("PATCH", path, change.clone()))
            .await
            .unwrap()
            .assert_status(422);
        app.call(admin.request("GET", path, json!({})))
            .await
            .unwrap()
            .assert_json_path("data.values", &original);
    }
    assert!(phone.0.lock().unwrap().is_empty());
    db.statement("DELETE FROM users WHERE id=2", &[])
        .await
        .unwrap();
    for (driver, status) in [("log", 422), ("fixture", 204)] {
        config
            .set(
                "sms",
                json!({"default":"main","drivers":{"main":{"driver":driver}}}),
            )
            .unwrap();
        app.call(admin.request("PATCH", path, change.clone()))
            .await
            .unwrap()
            .assert_status(status);
    }
    let session = app.get("/api/admin/v1/session").await.unwrap();
    session.assert_json_path("data.login_methods", json!(["sms_code"]));
    let guest = Client::from(&session);
    app.call(guest.request(
        "POST",
        "login",
        json!({"email":"admin@example.test","password":"session-fixture"}),
    ))
    .await
    .unwrap()
    .assert_status(404);
    let mut payload = json!({"login":"+8613800000001","method":"sms_code"});
    for status in [204, 429] {
        app.call(guest.request("POST", "login/code", payload.clone()))
            .await
            .unwrap()
            .assert_status(status);
    }
    let code = phone.0.lock().unwrap().clone();
    assert_eq!(code.len(), 6);
    payload["code"] = json!(code);
    let other = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
    app.call(other.request("POST", "login", payload.clone()))
        .await
        .unwrap()
        .assert_status(401);
    db.statement("INSERT INTO admin_suspensions(user_id) VALUES (1)", &[])
        .await
        .unwrap();
    app.call(guest.request("POST", "login", payload.clone()))
        .await
        .unwrap()
        .assert_status(401);
    db.statement("DELETE FROM admin_suspensions WHERE user_id=1", &[])
        .await
        .unwrap();
    let signed = app
        .call(guest.request("POST", "login", payload.clone()))
        .await
        .unwrap();
    signed.assert_json_path("data.allowed", true);
    let account = Client::from(&signed);
    assert_ne!(account.token, guest.token);
    app.call(account.request("GET", "me", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.id", 1);
    app.call(guest.request("POST", "login", payload.clone()))
        .await
        .unwrap()
        .assert_status(403);
    app.call(other.request("POST", "login", payload))
        .await
        .unwrap()
        .assert_status(401);
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Site {
    title: String,
    registration_enabled: bool,
    layout: String,
    secret: String,
    internal: String,
}

impl SettingsGroup for Site {
    fn group() -> &'static str {
        "site"
    }
    fn defaults(_: &dyn openrust::contracts::config::Repository) -> SettingsResult<Self> {
        Ok(Self {
            title: "网站".into(),
            registration_enabled: false,
            layout: "list".into(),
            secret: "credential".into(),
            internal: "private".into(),
        })
    }
    fn encrypted() -> &'static [&'static str] {
        &["secret"]
    }
}

impl SettingsPage for Site {
    const PARAMETER_SCOPE: Option<&'static str> = Some("公开站点");
    const LABEL: &'static str = "网站设置";
    const FIELDS: &'static [Field] = &[
        Field::new("title", "网站名称").writable("required|string|max:30"),
        Field::new("layout", "布局")
            .options(&[("list", "列表"), ("grid", "网格")])
            .writable("required|string"),
        Field::new("registration_enabled", "开放注册")
            .kind(FieldType::Boolean)
            .writable("required|boolean"),
    ];
}

pub(super) struct Host;
impl ServiceProvider for Host {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move { SettingsServiceProvider::register_settings::<Site>(app).await })
    }
}

#[tokio::test]
#[ignore = "手工设置页面联调，使用 ADMIN_PREVIEW_PORT 指定本地端口"]
async fn settings_preview() {
    super::preview::serve(host(true).await).await;
}

#[tokio::test]
async fn password_policy_applies_to_new_members_personal_changes_and_artisan() {
    let mut app = host(true).await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    let path = "settings/ui_security";
    app.call(admin.request(
        "POST",
        "roles",
        json!({"name":"成员","abilities":["admin.access"]}),
    ))
    .await
    .unwrap()
    .assert_status(201);
    let member = |password: &str| {
        json!({
            "role_id":2,"name":"成员","email":"new@example.test",
            "password":password,"password_confirmation":password
        })
    };
    for (mode, weak) in [
        ("alphanumeric", "notanumberhere"),
        ("mixed", "lowercaseonly123"),
        ("strong", "NoSymbolsHere123"),
    ] {
        let page = app
            .call(admin.request("GET", path, json!({})))
            .await
            .unwrap();
        let change = json!({"original":page.json()["data"]["values"],"values":{"password_composition":mode}});
        app.call(admin.request("PATCH", path, change))
            .await
            .unwrap()
            .assert_status(204);
        app.call(admin.request("POST", "roles/members", member(weak)))
            .await
            .unwrap()
            .assert_status(422);
        app.app()
            .command("admin:user --create")
            .expects_question("姓名", "编辑")
            .expects_question("邮箱", "editor@example.test")
            .expects_password("密码", weak)
            .await
            .assert_failed();
    }
    let strong = "Abc!23";
    app.call(admin.request("POST", "roles/members", member(strong)))
        .await
        .unwrap()
        .assert_status(201);
    let update = json!({"current_password":"session-fixture","password":strong,"password_confirmation":strong});
    app.call(admin.request("PUT", "me/password", update))
        .await
        .unwrap()
        .assert_status(204);
    for email in ["admin@example.test", "new@example.test"] {
        let guest = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
        app.call(guest.request("POST", "login", json!({"email":email,"password":strong})))
            .await
            .unwrap()
            .assert_status(200);
    }
}

#[tokio::test]
async fn settings_cannot_remove_the_actors_last_unambiguous_sign_in() {
    let mut app = host(true).await;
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
        "INSERT INTO users(id,email,username,phone) VALUES(2,'other@example.test','13800000001','13800000002')",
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
    let path = "settings/ui_security";
    let page = app
        .call(admin.request("GET", path, json!({})))
        .await
        .unwrap();
    let original = &page.json()["data"]["values"];
    let change = json!({"original":original,"values":{"login_mode":"username_phone"}});
    for sql in [
        "UPDATE users SET username=NULL,phone=NULL WHERE id=1",
        "UPDATE users SET username='   ',phone='13800000002' WHERE id=1",
        "UPDATE users SET username=NULL,phone='13800000001' WHERE id=1",
    ] {
        db.statement(sql, &[]).await.unwrap();
        app.call(admin.request("PATCH", path, change.clone()))
            .await
            .unwrap()
            .assert_status(422);
        app.call(admin.request("GET", path, json!({})))
            .await
            .unwrap()
            .assert_json_path("data.values", original);
    }
    // 只启用手机号可排除另一账号的同值用户名，恢复默认组合则重新产生歧义。
    app.call(admin.request(
        "PATCH",
        path,
        json!({"original":original,"values":{"login_mode":"phone"}}),
    ))
    .await
    .unwrap()
    .assert_status(204);
    db.statement(
        "UPDATE users SET username='admin@example.test' WHERE id=2",
        &[],
    )
    .await
    .unwrap();
    db.statement("UPDATE users SET username='13800000002' WHERE id=1", &[])
        .await
        .unwrap();
    db.statement(
        "INSERT INTO users(id,email,username) VALUES(3,'third@example.test','13800000001')",
        &[],
    )
    .await
    .unwrap();
    let page = app
        .call(admin.request("GET", path, json!({})))
        .await
        .unwrap();
    let data = &page.json()["data"];
    let snapshot = json!({"original":data["values"],"revision":data["revision"]});
    for reset in [
        "settings/ui_security/reset",
        "settings/ui_security/reset/login_mode",
    ] {
        app.call(admin.request("POST", reset, snapshot.clone()))
            .await
            .unwrap()
            .assert_status(422);
    }
    let session = app.get("/api/admin/v1/session").await.unwrap();
    session.assert_json_path("data.login_fields", json!(["phone"]));
    app.call(Client::from(&session).request(
        "POST",
        "login",
        json!({"phone":"13800000001","password":"session-fixture"}),
    ))
    .await
    .unwrap()
    .assert_status(200);
    db.statement("UPDATE users SET username='owner' WHERE id=1", &[])
        .await
        .unwrap();
    app.call(admin.request("POST", "settings/ui_security/reset", snapshot))
        .await
        .unwrap()
        .assert_status(204);
}

#[tokio::test]
async fn login_modes_restrict_configured_identifiers_without_changing_accounts() {
    check_login_modes(true).await;
}

#[tokio::test]
async fn username_and_phone_can_replace_email_sign_in() {
    check_login_modes(false).await;
}

async fn check_login_modes(with_email: bool) {
    let mut app = host(true).await;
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
        "UPDATE users SET username='editor',phone='13800000001' WHERE id=1",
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
    let path = "settings/ui_security";
    for (mode, fields, blocked, allowed) in [
        (
            "email_username",
            json!(["email", "username"]),
            "13800000001",
            "editor",
        ),
        (
            "email_phone",
            json!(["email", "phone"]),
            "editor",
            "13800000001",
        ),
        ("email", json!(["email"]), "editor", "admin@example.test"),
        (
            "username",
            json!(["username"]),
            "admin@example.test",
            "editor",
        ),
        (
            "phone",
            json!(["phone"]),
            "admin@example.test",
            "13800000001",
        ),
        (
            "username_phone",
            json!(["username", "phone"]),
            "admin@example.test",
            "editor",
        ),
    ] {
        if mode.starts_with("email") != with_email {
            continue;
        }
        let page = app
            .call(admin.request("GET", path, json!({})))
            .await
            .unwrap();
        page.assert_json_path(
            "data.context.configured_fields",
            json!(["email", "username", "phone"]),
        );
        let payload =
            json!({"original":page.json()["data"]["values"],"values":{"login_mode":mode}});
        app.call(admin.request("PATCH", path, payload))
            .await
            .unwrap()
            .assert_status(204);
        for (login, status) in [(blocked, 401), (allowed, 200)] {
            let session = app.get("/api/admin/v1/session").await.unwrap();
            session.assert_json_path("data.login_fields", &fields);
            let guest = Client::from(&session);
            let key = if status == 200 && matches!(mode, "phone" | "username") {
                mode
            } else {
                "login"
            };
            app.call(guest.request(
                "POST",
                "login",
                json!({(key):login,"password":"session-fixture"}),
            ))
            .await
            .unwrap()
            .assert_status(status);
        }
    }
    let page = app
        .call(admin.request("GET", path, json!({})))
        .await
        .unwrap();
    app.call(admin.request(
        "POST",
        "settings/ui_security/reset",
        json!({"original":page.json()["data"]["values"]}),
    ))
    .await
    .unwrap()
    .assert_status(204);
    app.get("/api/admin/v1/session")
        .await
        .unwrap()
        .assert_json_path("data.login_fields", json!(["email", "username", "phone"]));
    config
        .set("admin.login_fields", json!(["username", "phone"]))
        .unwrap();
    let session = app.get("/api/admin/v1/session").await.unwrap();
    session.assert_json_path("data.login_fields", json!(["username", "phone"]));
    app.call(Client::from(&session).request(
        "POST",
        "login",
        json!({"email":"admin@example.test","password":"session-fixture"}),
    ))
    .await
    .unwrap()
    .assert_status(401);
    config.set("admin.login_fields", json!([])).unwrap();
    app.get("/api/admin/v1/session")
        .await
        .unwrap()
        .assert_json_path("data.login_fields", json!(["email"]));
    config.set("fortify", json!({"username":"phone"})).unwrap();
    app.call(admin.request("GET", path, json!({})))
        .await
        .unwrap()
        .assert_json_path("data.context.host_login", true);
    let session = app.get("/api/admin/v1/session").await.unwrap();
    session.assert_json_path("data.login_fields", json!(["phone"]));
    app.call(Client::from(&session).request(
        "POST",
        "login",
        json!({"email":"admin@example.test","password":"session-fixture"}),
    ))
    .await
    .unwrap()
    .assert_status(404);
}

#[tokio::test]
async fn site_settings_reject_stale_hidden_and_unauthorized_changes() {
    let mut app = host(true).await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    let path = "settings/site";
    let original = json!({"title":"网站","registration_enabled":false,"layout":"list"});
    let change = |values: serde_json::Value| {
        admin.request("PATCH", path, json!({"original":original,"values":values}))
    };
    app.call(admin.request("GET", "settings", json!({})))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.0.editable", true);
    let first = app
        .call(admin.request("GET", path, json!({})))
        .await
        .unwrap();
    first
        .assert_ok()
        .assert_json_path("data.values", &original)
        .assert_json_path("data.parameters.title.default", "网站")
        .assert_json_path("data.parameters.registration_enabled.overridden", false);
    app.call(admin.request(
        "POST",
        "settings/site/reset/title",
        json!({"original":original,"revision":null}),
    ))
    .await
    .unwrap()
    .assert_status(404);
    for hidden in ["secret", "credential", "internal", "private"] {
        assert!(!first.json().to_string().contains(hidden));
    }
    for values in [
        json!({"secret":"change"}),
        json!({"internal":"change"}),
        json!({"registration_enabled":"bad"}),
        json!({"layout":"unknown"}),
        json!({}),
    ] {
        app.call(change(values)).await.unwrap().assert_status(422);
    }
    let invalid = app.call(change(json!({"title":""}))).await.unwrap();
    invalid.assert_status(422);
    assert!(invalid.json()["errors"]["title"].is_array());
    app.call(change(
        json!({"title":"新版","registration_enabled":true,"layout":"grid"}),
    ))
    .await
    .unwrap()
    .assert_status(204);
    app.call(change(json!({"title":"旧表单"})))
        .await
        .unwrap()
        .assert_status(409);
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement(
        "DELETE FROM admin_role_permissions WHERE ability='admin.settings.site.update'",
        &[],
    )
    .await
    .unwrap();
    app.call(admin.request("GET", "settings", json!({})))
        .await
        .unwrap()
        .assert_json_path("data.0.editable", false);
    app.call(change(json!({"title":"只读"})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(admin.request("GET", path, json!({})))
        .await
        .unwrap()
        .assert_json_path(
            "data.values",
            json!({"title":"新版","registration_enabled":true,"layout":"grid"}),
        );
    db.statement("UPDATE admin_role_permissions SET ability='admin.settings.site.update' WHERE ability='admin.settings.site.view'",&[]).await.unwrap();
    app.call(admin.request("GET", "settings", json!({})))
        .await
        .unwrap()
        .assert_json_path(
            "data",
            json!([{"group":"ui_brand","label":"后台外观","editable":true},{"group":"ui_mail","label":"邮件与短信","editable":true},{"group":"ui_security","label":"注册与安全","editable":true},{"group":"ui_uploads","label":"上传与存储","editable":true,"switches":["jpeg","png","webp","pdf"]},{"group":"website","label":"网站设置","editable":true}]),
        );
    app.call(admin.request("GET", path, json!({})))
        .await
        .unwrap()
        .assert_status(403);
    app.call(change(json!({"title":"无权查看"})))
        .await
        .unwrap()
        .assert_status(403);
}

#[cfg(not(feature = "captcha"))]
#[tokio::test]
async fn missing_captcha_renderer_rejects_enablement_without_locking_out_users() {
    let mut app = host(true).await;
    let admin = Client::login(&mut app, "admin@example.test").await;
    let path = "settings/ui_security";
    let original = app
        .call(admin.request("GET", path, json!({})))
        .await
        .unwrap()
        .json()["data"]["values"]
        .clone();
    assert_eq!(original["login_captcha"], false);
    app.call(admin.request(
        "PATCH",
        path,
        json!({"original":original,"values":{"login_captcha":true}}),
    ))
    .await
    .unwrap()
    .assert_status(422);
    assert_eq!(
        app.call(admin.request("GET", path, json!({})))
            .await
            .unwrap()
            .json()["data"]["values"],
        original
    );
    let guest = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
    app.call(guest.request("POST", "login/captcha", json!({})))
        .await
        .unwrap()
        .assert_status(404);
    Client::login(&mut app, "admin@example.test").await;
}
