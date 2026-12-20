#[tokio::test]
async fn admin_profile_verification() {
    let server = start().await;
    let app = server._kernel.get_application();
    let db = app
        .make::<openrust::database::DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let mut schema = db.get_schema_builder();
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
    schema
        .create("admin_media_references", |t| {
            t.text("settings_group");
            t.text("field_name");
            t.integer("media_id");
        })
        .await
        .unwrap();
    let mut client = Client {
        address: server.address,
        cookies: BTreeMap::new(),
        csrf: String::new(),
    };
    let path = "/api/admin/v1/me/profile";
    assert_eq!(client.send("GET", "/register", "", false).await.0, 200);
    let registration = json!({"name":"Editor","email":"editor@example.test","password":"long-password-123","password_confirmation":"long-password-123"});
    assert_eq!(
        client
            .send("POST", "/register", &registration.to_string(), true)
            .await
            .0,
        201
    );
    let old = server.mail_link("/email/verify/");
    assert_eq!(client.send("GET", &old, "", true).await.0, 204);
    assert_eq!(client.send("GET", path, "", true).await.0, 403);
    db.table("admin_roles")
        .insert(&[BTreeMap::from([
            ("id".into(), 1.into()),
            ("name".into(), "editor".into()),
        ])])
        .await
        .unwrap();
    db.table("admin_role_permissions")
        .insert(&[BTreeMap::from([
            ("role_id".into(), 1.into()),
            ("ability".into(), "admin.access".into()),
        ])])
        .await
        .unwrap();
    db.table("admin_role_users")
        .insert(&[BTreeMap::from([
            ("role_id".into(), 1.into()),
            ("user_id".into(), 1.into()),
        ])])
        .await
        .unwrap();
    async fn profile(client: &mut Client, path: &str) -> Value {
        let (status, body) = client.send("GET", path, "", true).await;
        assert_eq!(status, 200, "{body}");
        serde_json::from_str::<Value>(&body).unwrap()["data"].take()
    }
    let account = profile(&mut client, path).await;
    assert_eq!(account["email_verified"], true);
    assert_eq!(account["editable"], false);
    assert_eq!(account["profile_url"], "/user/profile");
    assert!(account.get("verification_url").is_none());
    assert_eq!(client.send("GET", "/user/profile", "", false).await.0, 200);
    assert_eq!(
        client
            .send("PATCH", path, r#"{"name":"New"}"#, true)
            .await
            .0,
        404
    );
    assert_eq!(
        client
            .send(
                "POST",
                "/user/confirm-password",
                r#"{"password":"long-password-123"}"#,
                true
            )
            .await
            .0,
        201
    );
    let (status, body) = client
        .send(
            "PUT",
            "/user/profile-information",
            r#"{"name":"New","email":"new@example.test"}"#,
            true,
        )
        .await;
    assert_eq!(status, 200, "{body}");
    let account = profile(&mut client, path).await;
    assert_eq!(account["email"], "new@example.test");
    assert_eq!(account["email_verified"], false);
    assert_eq!(account["verification_url"], "/email/verify");
    assert_eq!(client.send("GET", "/email/verify", "", false).await.0, 200);
    let new = server.mail_link("/email/verify/");
    assert_ne!(old, new);
    assert_eq!(client.send("GET", &old, "", true).await.0, 403);
    assert_eq!(client.send("GET", &new, "", true).await.0, 204);
    let verified = profile(&mut client, path).await;
    assert_eq!(verified["email_verified"], true);
    assert!(verified.get("verification_url").is_none());
    std::fs::write(std::env::var_os("ADMIN_VERIFIED").unwrap(), "ok").unwrap();
}
