use super::*;

fn theme(user: &Client, name: &str, revision: i64) -> http::Request<Body> {
    user.request(
        "POST",
        "cms-themes/1/actions/activate",
        json!({"versions":{"1":revision},"theme":name}),
    )
}

async fn state(app: &mut TestApp, user: &Client, name: &str, revision: i64) {
    let response = app
        .call(user.request("GET", "cms-themes/1", json!({})))
        .await
        .unwrap();
    response.assert_ok();
    assert_eq!(response.json()["data"]["theme"], name);
    assert_eq!(response.json()["data"]["revision"], revision);
    app.get("/cms")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html(&format!("data-cms-theme=\"{name}\""));
}

#[tokio::test]
async fn site_theme_changes_require_a_fresh_revision_and_live_permission() {
    let (mut app, author, reviewer) = Box::pin(review_site::<true>()).await;
    let result = app.artisan(["admin:openapi"]).await;
    result.assert_successful();
    let doc: Value = serde_json::from_str(result.output()).unwrap();
    let routes = &doc["paths"];
    let ability = &routes["/cms-themes/{record}/actions/activate"]["post"]["x-ability"];
    assert_eq!(ability, "cms.theme.activate");
    assert!(routes["/cms-themes"].get("post").is_none());
    assert!(routes["/cms-themes/{record}"].get("patch").is_none());
    assert!(routes["/cms-themes/{record}"].get("delete").is_none());
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Story","handle":"story"}),
    )
    .await;
    let id = create(
        &mut app,
        &author,
        "cms-entries",
        json!({"model_id":model,"title":"New event","content":"Teaser","url_slug":"event"}),
    )
    .await;
    publish(&mut app, &author, &reviewer, id).await;
    state(&mut app, &author, "journal", 1).await;
    for input in ["../../head", "<script>", "unknown"] {
        app.call(theme(&author, input, 1))
            .await
            .unwrap()
            .assert_status(422);
    }
    app.call(theme(&author, "studio", 1))
        .await
        .unwrap()
        .assert_ok();
    state(&mut app, &reviewer, "studio", 2).await;
    app.get("/cms/event")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("data-cms-theme=\"studio\"")
        .assert_see_html("New event")
        .assert_see_html("http://localhost/cms/event");
    app.call(theme(&reviewer, "journal", 1))
        .await
        .unwrap()
        .assert_status(409);
    state(&mut app, &author, "studio", 2).await;
    app.call(theme(&reviewer, "journal", 2))
        .await
        .unwrap()
        .assert_ok();
    state(&mut app, &author, "journal", 3).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement(
        "DELETE FROM admin_role_permissions WHERE ability='cms.theme.activate'",
        &[],
    )
    .await
    .unwrap();
    app.call(theme(&author, "studio", 3))
        .await
        .unwrap()
        .assert_status(403);
    state(&mut app, &author, "journal", 3).await;
}

#[tokio::test]
async fn unavailable_theme_template_keeps_the_last_working_site() {
    let (mut app, author, _) = Box::pin(review_site::<false>()).await;
    let dir = app.root().join("resources/views/vendor/cms/themes");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("studio.blade.html");
    std::fs::write(&path, "@include('cms::themes.missing')").unwrap();
    app.call(theme(&author, "studio", 1))
        .await
        .unwrap()
        .assert_status(422);
    state(&mut app, &author, "journal", 1).await;
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "@include('cms::themes.missing')"
    );
}

#[tokio::test]
#[ignore = "浏览器验收需要本地 Chromium 和 ADMIN_PLAYWRIGHT_MODULE"]
async fn public_theme_browser() {
    let (mut app, author, reviewer) = Box::pin(review_site::<true>()).await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Story","handle":"story"}),
    )
    .await;
    for slug in ["launch", "event"] {
        let id=create(&mut app,&author,"cms-entries",json!({"model_id":model,"title":slug,"content":"Approved copy","url_slug":slug,"seo_description":"Text & <copy>"})).await;
        publish(&mut app, &author, &reviewer, id).await;
    }
    let (addr, server) = fixture::listen(&app).await;
    let status = tokio::task::spawn_blocking(move || {
        std::process::Command::new("node")
            .arg("../../tests/admin/cms_themes.mjs")
            .arg(addr.port().to_string())
            .status()
            .unwrap()
    })
    .await
    .unwrap();
    server.abort();
    assert!(status.success());
}
