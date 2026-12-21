async fn prepare_admin(app: &Application) {
    use openrust::support::facades::Facade as _;
    openrust::support::facades::App::set_facade_application(Some(app), async {
        let migrator = app
            .make::<openrust::database::migrations::Migrator>()
            .await
            .unwrap();
        let installed = migrator.install(None).await.unwrap();
        let ran = migrator.run(None, &[], Default::default()).await.unwrap();
        assert_eq!(ran.is_empty(), !installed);
    })
    .await;
}

async fn verify_admin(
    db: &openrust::database::Connection,
    op: &Op,
    mysql: &str,
    replica: &Rp,
    cookie: &str,
) {
    const SESSION: &str = "/api/admin/v1/session";
    let guest = call(&replica.base, SESSION, None).await;
    assert_eq!(guest.status(), 200, "{:?}", guest.body());
    let v: Value = guest.json().unwrap();
    let data = &v["data"];
    assert!(data["login"].is_null());
    assert_eq!(data["login_methods"], json!([]));
    assert_eq!(
        data["host_methods"]["providers"],
        json!([{"name":"OIDC · work","url":"/login?from_admin=1"}])
    );
    assert!(!v.to_string().contains("secret"));
    let config = &replica.config;
    let key = "oidc.providers.work.redirect";
    let redirect = config.get(key).unwrap();
    for invalid in [json!("https://rp.test/other"), json!(null)] {
        config.set(key, invalid).unwrap();
        let paused = call(&replica.base, SESSION, None)
            .await
            .json::<Value>()
            .unwrap();
        assert_eq!(paused["data"]["host_methods"]["providers"], json!([]));
        assert_eq!(paused["data"]["login_methods"], json!([]));
    }
    config.set(key, redirect).unwrap();
    config.set("admin.oidc_providers", json!([])).unwrap();
    let paused = call(&replica.base, SESSION, None)
        .await
        .json::<Value>()
        .unwrap();
    assert_eq!(paused["data"]["host_methods"]["providers"], json!([]));
    config.set("admin.oidc_providers", json!(["work"])).unwrap();
    let resumed = call(&replica.base, SESSION, None)
        .await
        .json::<Value>()
        .unwrap();
    assert_eq!(
        resumed["data"]["host_methods"]["providers"],
        data["host_methods"]["providers"]
    );
    assert_eq!(op.calls.load(Ordering::SeqCst), 1);
    let permitted = |v: &Value| v["data"]["allowed"].as_bool().unwrap();
    let session = || async {
        call(&replica.base, SESSION, Some(cookie))
            .await
            .json::<Value>()
            .unwrap()
    };
    let first = session().await;
    assert_eq!(first["data"]["authenticated"], true);
    assert!(!permitted(&first));
    for sql in [
        "INSERT INTO admin_roles(id,name) VALUES(1,'OIDC')",
        "INSERT INTO admin_role_users(role_id,user_id) VALUES(1,101)",
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES(1,'admin.access')",
    ] {
        db.statement(sql, &[]).await.unwrap();
    }
    let active = session().await;
    assert!(permitted(&active), "{active}");
    assert!(active["data"]["password_update"].is_null());
    db.statement("INSERT INTO admin_suspensions(user_id) VALUES(101)", &[])
        .await
        .unwrap();
    assert!(!permitted(&session().await));
    db.statement("DELETE FROM admin_suspensions WHERE user_id=101", &[])
        .await
        .unwrap();
    assert!(permitted(&session().await));
    let browser = rp(&op.base, "client_secret_basic", Some(mysql), None).await;
    let base = browser.base.clone();
    let code = tokio::task::spawn_blocking(move || {
        std::process::Command::new("node")
            .arg(std::env::var_os("ADMIN_OIDC_CHECK").unwrap())
            .arg(base)
            .status()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(code.success());
    let entries = db
        .table("activity_log")
        .r#where("event", "=", "admin.api.login")
        .order_by("id")
        .get_rows()
        .await
        .unwrap();
    // 拒绝内置密码和成功的 OIDC 回调各一条，普通站点登录不计入后台。
    assert_eq!(entries.len(), 2);
    assert_eq!(
        entries[0].try_get::<Option<i64>>("causer_id").unwrap(),
        None
    );
    let denied = entries[0].try_get::<Value>("properties").unwrap();
    assert_eq!(denied["status"], 404);
    assert!(denied.get("session_ref").is_none() && denied.get("action").is_none());
    let entry = &entries[1];
    assert_eq!(entry.try_get::<i64>("causer_id").unwrap(), 101);
    let fields = entry.try_get::<Value>("properties").unwrap();
    assert_eq!(fields["action"], "oidc");
    assert_eq!(fields["status"], 200);
    assert!(
        fields["session_ref"]
            .as_str()
            .is_some_and(|s| s.len() == 32)
    );
    for secret in ["state", "nonce", "code-", "client_secret", "refresh_token"] {
        assert!(!fields.to_string().contains(secret));
    }
    browser.task.abort();
}
