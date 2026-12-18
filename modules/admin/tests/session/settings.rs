use super::*;
use openrust::{
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};
use openrust_admin::{Field, FieldType, SettingsPage};
use openrust_settings::{SettingsGroup, SettingsResult, SettingsServiceProvider};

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
            json!([{"group":"ui_brand","label":"后台外观","editable":true},{"group":"ui_mail","label":"邮件与短信","editable":true},{"group":"ui_security","label":"注册与安全","editable":true},{"group":"ui_uploads","label":"上传与存储","editable":true},{"group":"website","label":"网站设置","editable":true}]),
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
