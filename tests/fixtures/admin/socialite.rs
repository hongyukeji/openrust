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
        .create("activity_log", |t| {
            t.id();
            t.text("log_name");
            t.text("description");
            t.text("event").nullable();
            t.nullable_morphs("subject", Some("subject"), None);
            t.nullable_morphs("causer", Some("causer"), None);
            t.text("request_id").nullable();
            t.json("properties").nullable();
            t.json("attribute_changes").nullable();
            t.timestamps();
        })
        .await
        .unwrap();
    schema
        .create("admin_roles", |t| {
            t.id();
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
    for granted in [false, true] {
        if granted {
            db.table("admin_roles")
                .insert(&[BTreeMap::from([("id".into(), 1.into())])])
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
        let origin = format!("http://{}", server.address);
        let status = tokio::task::spawn_blocking(move || {
            std::process::Command::new("node")
                .args([
                    &std::env::var("ADMIN_CHECK").unwrap(),
                    &origin,
                    &granted.to_string(),
                ])
                .status()
                .unwrap()
        })
        .await
        .unwrap();
        assert!(status.success());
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
                    let raw = r.try_get::<String>("properties").unwrap();
                    let fields: serde_json::Value = serde_json::from_str(&raw).unwrap();
                    let link = fields["session_ref"].as_str().unwrap();
                    assert_eq!(link.len(), 32);
                    assert_eq!(fields["action"], "socialite");
                    assert!(!raw.contains("fixture-code") && !raw.contains("state"));
                    link.to_owned()
                })
                .collect();
            assert_ne!(session_refs[0], session_refs[1]);
            let props = rows[0].try_get::<String>("properties").unwrap();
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
