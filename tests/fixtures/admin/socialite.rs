async fn prepare_dashboard(server: &Server, db: &openrust::database::Connection) {
    let entries = openrust_activitylog::ActivitylogServiceProvider::migrations();
    let root = &server._root.0;
    let app = server._kernel.get_application();
    App::set_facade_application(Some(app), async {
        let migrator = Migrator::new(
            app.make::<openrust::database::DatabaseManager>()
                .await
                .unwrap(),
            Arc::new(MigrationRegistry(entries)),
            "audit_migrations".into(),
            root.clone(),
        );
        migrator.install(None).await.unwrap();
        for expected in [1, 0] {
            let applied = migrator
                .run(None, &[], Default::default())
                .await
                .unwrap_or_else(|e| panic!("审计迁移失败：{}", migration_error(&e)));
            assert_eq!(applied.len(), expected);
        }
    })
    .await;

    let mut schema = db.get_schema_builder();
    schema
        .create("settings", |t| {
            t.id();
            t.string("group", None);
            t.string("name", None);
            t.boolean("locked").default(false);
            t.json("payload");
            t.timestamps();
            t.unique(&["group", "name"], None);
        })
        .await
        .unwrap();
    schema
        .create("admin_roles", |t| {
            t.id();
            t.string("name", None);
        })
        .await
        .unwrap();
    schema
        .create("admin_role_permissions", |t| {
            t.integer("role_id");
            t.text("ability");
        })
        .await
        .unwrap();
    schema
        .create("admin_role_users", |t| {
            t.integer("role_id");
            t.integer("user_id");
        })
        .await
        .unwrap();
    schema
        .create("admin_suspensions", |t| {
            t.integer("user_id");
        })
        .await
        .unwrap();
}

async fn grant_dashboard(db: &openrust::database::Connection) {
    db.table("admin_roles")
        .insert(&[BTreeMap::from([
            ("id".into(), 1.into()),
            ("name".into(), "editor".into()),
        ])])
        .await
        .unwrap();
    for ability in [
        "admin.access",
        "admin.settings.ui_security.view",
        "admin.settings.ui_security.update",
        "admin.audit.view",
    ] {
        db.table("admin_role_permissions")
            .insert(&[BTreeMap::from([
                ("role_id".into(), 1.into()),
                ("ability".into(), ability.into()),
            ])])
            .await
            .unwrap();
    }
    db.table("admin_role_users")
        .insert(&[BTreeMap::from([
            ("role_id".into(), 1.into()),
            ("user_id".into(), 1.into()),
        ])])
        .await
        .unwrap();
}

#[tokio::test]
async fn admin_browser_socialite() {
    let protocol = mock().await;
    let server = server(&protocol, "full", false).await;
    let app = server._kernel.get_application();
    let db = app
        .make::<openrust::database::DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    prepare_dashboard(&server, &db).await;
    for granted in [false, true] {
        if granted {
            grant_dashboard(&db).await;
        }
        let origin = format!("http://{}", server.address);
        let output = tokio::task::spawn_blocking(move || {
            std::process::Command::new("node")
                .args([
                    &std::env::var("ADMIN_CHECK").unwrap(),
                    &origin,
                    &granted.to_string(),
                ])
                .stderr(std::process::Stdio::inherit())
                .output()
                .unwrap()
        })
        .await
        .unwrap();
        assert!(output.status.success());
        let result = String::from_utf8(output.stdout).unwrap();
        eprint!("{result}");
        assert_eq!(
            result.trim(),
            format!("后台 OAuth 回调与授权通过 {granted}")
        );
        assert_eq!(
            db.table("user_social_identities")
                .count_column("*")
                .await
                .unwrap(),
            1
        );
        let rows = db
            .table("activity_log")
            .r#where("event", "=", "admin.api.login")
            .get_rows()
            .await
            .unwrap();
        assert_eq!(rows.len(), 2 * usize::from(granted));
        if granted {
            assert_eq!(rows[0].try_get::<i64>("causer_id").unwrap(), 1);
            let session_refs: Vec<_> = rows
                .iter()
                .map(|r| {
                    let fields = r.try_get::<serde_json::Value>("properties").unwrap();
                    let raw = fields.to_string();
                    let link = fields["session_ref"].as_str().unwrap();
                    assert_eq!(link.len(), 32);
                    assert_eq!(fields["action"], "socialite");
                    assert!(!raw.contains("fixture-code") && !raw.contains("state"));
                    link.to_owned()
                })
                .collect();
            assert_ne!(session_refs[0], session_refs[1]);
            let props = rows[0]
                .try_get::<serde_json::Value>("properties")
                .unwrap()
                .to_string();
            assert!(
                props.contains("socialite")
                    && !props.contains("fixture-code")
                    && !props.contains("state")
            );
        }
    }
    let mut guest = browser(&server);
    let denied = web_login(&server, &protocol, &mut guest, "google", "new-subject").await;
    assert_eq!(denied.0, 302);
    assert!(location(&denied.1).ends_with("/login"));
    assert_eq!(db.table("users").count_column("*").await.unwrap(), 1);
    assert_eq!(
        db.table("user_social_identities")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    App::set_facade_application(Some(app), async {
        let policy = app
            .make::<openrust_settings::Settings<openrust_admin::security::Security>>()
            .await
            .unwrap();
        policy.reset("allow_registration").await.unwrap();
        policy.save().await.unwrap();
    })
    .await;
    register_local(&server).await;
    assert_eq!(db.table("users").count_column("*").await.unwrap(), 2);
    assert_eq!(
        db.table("admin_role_users")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn admin_browser_socialite_cycle() {
    let protocol = mock().await;
    let server = server(&protocol, "full", false).await;
    let app = server._kernel.get_application();
    let db = app
        .make::<openrust::database::DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    prepare_dashboard(&server, &db).await;
    let mut first = browser(&server);
    let account = web_login(&server, &protocol, &mut first, "google", "new-user").await;
    assert_eq!(account.0, 302);
    grant_dashboard(&db).await;
    // 已绑定身份在运行中停用和恢复。停用前已发起的授权也必须重新通过提供方检查。
    let config = app
        .make::<dyn openrust::contracts::config::Repository>()
        .await
        .unwrap();
    let key = "user.socialite.providers";
    let configured = config.get(key).unwrap();
    let mut pending = browser(&server);
    let start = "/auth/google/redirect?from_admin=1";
    let redirect = pending.exchange("GET", start, "", false).await;
    assert_eq!(redirect.0, 302);
    let callback = authorize(&protocol, &location(&redirect.1), "new-user").await;
    let before = pending.cookies.clone();
    config.set(key, json!([])).unwrap();
    let session = App::set_facade_application(Some(app), async {
        openrust::support::facades::Url::route("admin.api.session", &[], false).unwrap()
    })
    .await;
    let session = session.as_str();
    let disabled = pending.send("GET", session, "", true).await;
    assert_eq!(disabled.0, 200);
    let state: serde_json::Value = serde_json::from_str(&disabled.1).unwrap();
    assert_eq!(state["data"]["host_methods"]["providers"], json!([]));
    assert_eq!(pending.send("GET", start, "", false).await.0, 404);
    let rejected = pending.exchange("GET", &local(&callback), "", false).await;
    assert_eq!(rejected.0, 404);
    let me = format!("{}/me", session.strip_suffix("/session").unwrap());
    let me = me.as_str();
    assert_eq!(pending.send("GET", me, "", true).await.0, 401);
    config.set(key, configured).unwrap();
    pending.cookies = before;
    let replay = pending.exchange("GET", &local(&callback), "", false).await;
    assert_eq!(replay.0, 302);
    assert!(location(&replay.1).ends_with("/login"));
    assert_eq!(pending.send("GET", me, "", true).await.0, 401);
    let mut member = browser(&server);
    let result = web_login(&server, &protocol, &mut member, "google", "new-user").await;
    assert_eq!(result.0, 302);
    assert_eq!(member.send("GET", me, "", true).await.0, 200);
    assert_eq!(db.table("users").count_column("*").await.unwrap(), 1);
    assert_eq!(
        db.table("user_social_identities")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    db.table("admin_suspensions")
        .insert(&[BTreeMap::from([("user_id".into(), 1.into())])])
        .await
        .unwrap();
    assert_eq!(member.send("GET", me, "", true).await.0, 403);
    let revoked = member.send("GET", session, "", true).await;
    let state: serde_json::Value = serde_json::from_str(&revoked.1).unwrap();
    assert_eq!(state["data"]["allowed"], false);
    assert!(state["data"]["host_methods"].get("register").is_none());
    db.table("admin_suspensions")
        .r#where("user_id", "=", 1)
        .delete()
        .await
        .unwrap();
    // 普通站点登录或失败的回调不能被归到后台登录审计。
    assert_eq!(
        db.table("activity_log")
            .r#where("event", "=", "admin.api.login")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    assert_eq!(member.send("GET", me, "", true).await.0, 200);
}

#[tokio::test]
async fn admin_browser_sanctum() {
    let server = start_security("full", false, false, "api").await;
    let db = server
        ._kernel
        .get_application()
        .make::<openrust::database::DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let app = server._kernel.get_application();
    App::set_facade_application(Some(app), async {
        let migrator = app.make::<Migrator>().await.unwrap();
        migrator.install(None).await.unwrap();
        let applied = migrator
            .run(None, &[], Default::default())
            .await
            .unwrap_or_else(|error| panic!("后台迁移失败：{}", migration_error(&error)));
        assert!(
            applied
                .iter()
                .any(|m| m.name.ends_with("create_admin_tables"))
        );
        assert!(
            migrator
                .run(None, &[], Default::default())
                .await
                .unwrap()
                .is_empty()
        );
    })
    .await;
    register_token_user(&server).await;
    grant_dashboard(&db).await;
    let origin = format!("http://{}", server.address);
    let status = tokio::task::spawn_blocking(move || {
        std::process::Command::new("node")
            .arg(std::env::var_os("ADMIN_TOKEN_CHECK").unwrap())
            .arg(origin)
            .status()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(status.success());
    assert_eq!(
        db.table("personal_access_tokens")
            .count_column("*")
            .await
            .unwrap(),
        0
    );
    assert_eq!(db.table("users").count_column("*").await.unwrap(), 1);
}
