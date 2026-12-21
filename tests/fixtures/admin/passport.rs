// 复用 Passport 授权码夹具。会话标识 77、88 分别对应不同模型主键 1、2。
openrust_admin::register_page!(openrust_admin::PassportClients<User>);

async fn grant_client_page(f: &Fixture, role: i64, subject: i64) {
    f.db.table("admin_roles")
        .insert(&[BTreeMap::from([
            ("id".into(), role.into()),
            ("name".into(), format!("client-{role}").into()),
        ])])
        .await
        .unwrap();
    f.db.table("admin_role_users")
        .insert(&[BTreeMap::from([
            ("role_id".into(), role.into()),
            ("user_id".into(), subject.into()),
        ])])
        .await
        .unwrap();
    for permission in ["admin.access", "admin.pages.passport-clients.view"] {
        f.db.table("admin_role_permissions")
            .insert(&[BTreeMap::from([
                ("role_id".into(), role.into()),
                ("ability".into(), permission.into()),
            ])])
            .await
            .unwrap();
    }
}

async fn submit_client(f: &Fixture, b: &Browser, data: J) -> reqwest::Response {
    f.client
        .post(format!(
            "{}/api/admin/v1/pages/passport-clients/submit",
            f.base
        ))
        .header("Accept", "application/json")
        .header("Cookie", &b.cookie)
        .header("X-CSRF-TOKEN", &b.csrf)
        .header("Content-Type", "application/json")
        .body(data.to_string())
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn admin_owned_clients() {
    assert!(required());
    let mut f = Fixture::new().await;
    f.passport
        .tokens_expire_in(Some(openrust_passport::GrantLifetime::Seconds(60)));
    f.passport
        .refresh_tokens_expire_in(Some(openrust_passport::GrantLifetime::Seconds(180)));
    let alice = f.login("alice@test").await;
    let bob = f.login("bob@test").await;
    let path = "/api/admin/v1/schemas/passport-clients";
    let get = |b: &Browser| {
        let cookie = b.cookie.clone();
        let f = &f;
        async move { f.wire(reqwest::Method::GET, path, &cookie, None).await }
    };
    assert_eq!(
        f.wire(reqwest::Method::GET, path, "", None).await.status(),
        401
    );
    assert_eq!(get(&alice).await.status(), 403);
    grant_client_page(&f, 1, 77).await;
    grant_client_page(&f, 2, 88).await;
    let create = json!({"operation":"create","name":"Reader","redirect_uri":CALLBACK});
    let read = get(&alice).await;
    assert_eq!(read.status(), 200);
    assert!(json_body(read).await["data"].get("tool").is_none());
    assert_eq!(
        submit_client(&f, &alice, create.clone()).await.status(),
        403
    );
    grant_client_page(&f, 3, 3).await;
    for role in [1_i64, 2, 3] {
        f.db.table("admin_role_permissions")
            .insert(&[BTreeMap::from([
                ("role_id".into(), role.into()),
                (
                    "ability".into(),
                    "admin.pages.passport-clients.submit".into(),
                ),
            ])])
            .await
            .unwrap();
    }
    assert_eq!(
        submit_client(&f, &alice, create.clone()).await.status(),
        422
    );
    let config = f
        .kernel
        .get_application()
        .make::<dyn openrust::contracts::config::Repository>()
        .await
        .unwrap();
    config
        .set("admin.passport_redirects", json!([CALLBACK]))
        .unwrap();
    let mut invalid = create.clone();
    invalid["redirect_uri"] = json!("https://other.test/callback");
    assert_eq!(submit_client(&f, &alice, invalid).await.status(), 422);
    let created = submit_client(&f, &alice, create).await;
    assert_eq!(created.status(), 200);
    let clients = get(&alice).await;
    assert_eq!(clients.status(), 200);
    let data = json_body(clients).await;
    let blocks = data["data"]["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0]["items"][0][1], "60 秒");
    assert_eq!(blocks[0]["items"][1][1], "180 秒");
    assert_eq!(blocks[1]["title"], "Reader");
    assert!(blocks[1].to_string().contains("read"));
    assert!(!data.to_string().contains(&f.secret));
    let id = blocks[1]["items"][0][1].as_str().unwrap().to_owned();
    assert!(!id.is_empty());
    assert_eq!(
        json_body(get(&bob).await).await["data"]["blocks"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let revoke = json!({"operation":"revoke","client_id":id});
    assert_eq!(submit_client(&f, &bob, revoke.clone()).await.status(), 404);
    let view = f.authorize(&alice, &id, true).await;
    let code = f.approve(&alice, &view).await;
    let tokens = f.token(&id, &code, Some(VERIFIER), None).await;
    assert_eq!(tokens.status(), 200);
    let body = json_body(tokens).await;
    assert_eq!(body["expires_in"], 60);
    let jwt = body["access_token"].as_str().unwrap();
    assert_eq!(jwt_claims(jwt)["scopes"], json!(["read"]));
    let refresh = body["refresh_token"].as_str().unwrap();
    assert_eq!(f.resource_token("/resource", jwt).await.status(), 200);
    f.db.table("admin_role_permissions")
        .r#where("role_id", "=", 1)
        .r#where("ability", "=", "admin.pages.passport-clients.submit")
        .delete()
        .await
        .unwrap();
    assert_eq!(
        submit_client(&f, &alice, revoke.clone()).await.status(),
        403
    );
    assert_eq!(f.resource_token("/resource", jwt).await.status(), 200);
    f.db.table("admin_role_permissions")
        .insert(&[BTreeMap::from([
            ("role_id".into(), 1.into()),
            (
                "ability".into(),
                "admin.pages.passport-clients.submit".into(),
            ),
        ])])
        .await
        .unwrap();
    assert_eq!(
        submit_client(&f, &alice, revoke.clone()).await.status(),
        200
    );
    assert_eq!(submit_client(&f, &alice, revoke).await.status(), 404);
    assert_eq!(f.resource_token("/resource", jwt).await.status(), 401);
    assert_eq!(
        json_body(get(&alice).await).await["data"]["blocks"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    f.public = id;
    let denied = f.refresh(refresh, None).await;
    assert_eq!(denied.status(), 401);
    assert_eq!(json_body(denied).await["error"], "invalid_client");
    let base = f.base.clone();
    let status = tokio::task::spawn_blocking(move || {
        std::process::Command::new("node")
            .arg(std::env::var_os("ADMIN_PASSPORT_BROWSER").unwrap())
            .arg(base)
            .arg(CALLBACK)
            .status()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(status.success());
    f.cleanup().await;
}
