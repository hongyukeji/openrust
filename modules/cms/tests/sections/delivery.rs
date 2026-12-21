use super::*;

fn slot(handle: &str, ids: &[i64]) -> Value {
    let banners = ids
        .iter()
        .map(|image| {
            json!({
                "image_id":image,"alt_text":format!("Ad <{image}>"),
                "destination":if *image==1 {"/cms?x=1&y=2"}else{"https://example.test/news"},
                "starts_at":"2020-01-01T00:00:00Z","ends_at":"2099-01-01T00:00:00Z"
            })
        })
        .collect::<Vec<_>>();
    json!({"handle":handle,"visible":true,"title":handle,"image_ids":ids,"banners":banners})
}

async fn media(app: &TestApp) {
    // 1x1 PNG，使用真实私有磁盘和媒体转换。
    let pixel: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 4,
        0, 0, 0, 181, 28, 12, 2, 0, 0, 0, 11, 73, 68, 65, 84, 120, 218, 99, 100, 248, 15, 0, 1, 5,
        1, 1, 39, 24, 227, 102, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    let root = app.root().join("private");
    std::fs::create_dir_all(&root).unwrap();
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    for id in 1..=5 {
        let owner = if id == 5 { 2 } else { 1 };
        std::fs::write(root.join(format!("{id}.png")), pixel).unwrap();
        db.statement(&format!("INSERT INTO admin_media(id,user_id,name,path,mime,bytes) VALUES ({id},{owner},'{id}.png','{id}.png','image/png',{})",pixel.len()),&[]).await.unwrap();
    }
}
async fn landing(app: &mut TestApp, author: &Client, reviewer: &Client) -> i64 {
    let model = create(
        app,
        author,
        "cms-models",
        json!({"title":"Portal","handle":"portal"}),
    )
    .await;
    let blocks =
        ["hero", "aside", "empty"].map(|key| json!({"block_kind":"placement","block_input":key}));
    let page=create(app,author,"cms-entries",json!({"title":"Launch","model_id":model,"page_slug":"launch","content":"Welcome","page_blocks":blocks})).await;
    publish(app, author, reviewer, page).await;
    page
}

#[tokio::test]
async fn placement_scope_media_and_unsafe_destinations() {
    let (mut app, author, other) = Box::pin(translation_site::<true, true>()).await;
    media(&app).await;
    for bad in [
        "javascript:alert(1)",
        "//example.test",
        "https://user@example.test",
        "http://example.test",
        r"/\host",
        "https://test:bad",
    ] {
        let mut data = slot("hero", &[1]);
        data["banners"][0]["destination"] = json!(bad);
        let r = app
            .call(author.request("POST", "cms-placements", data))
            .await
            .unwrap();
        r.assert_status(422);
        assert!(
            r.json()["errors"]["banners.0.destination"].is_array(),
            "{bad}: {}",
            r.json()
        );
    }
    for (field, value) in [
        ("alt_text", json!(" ")),
        ("starts_at", json!("2026-01-01")),
        ("ends_at", json!("2019-12-01T00:00:00Z")),
        ("image_id", json!(4)),
    ] {
        let mut data = slot("hero", &[1]);
        data["banners"][0][field] = value;
        app.call(author.request("POST", "cms-placements", data))
            .await
            .unwrap()
            .assert_status(422);
    }
    app.call(author.request("POST", "cms-placements", slot("hero", &[5])))
        .await
        .unwrap()
        .assert_status(422);
    let hero = create(
        &mut app,
        &author,
        "cms-placements",
        slot("hero", &[3, 1, 2]),
    )
    .await;
    app.call(author.request("POST", "cms-placements", slot("hero", &[1])))
        .await
        .unwrap()
        .assert_status(422);
    create(&mut app, &other, "cms-placements", slot("hero", &[5])).await;
    create(&mut app, &author, "cms-placements", slot("aside", &[4])).await;
    create(&mut app, &author, "cms-placements", slot("empty", &[])).await;
    let page = landing(&mut app, &author, &other).await;

    let preview = super::composition::preview_path(&mut app, &author, page).await;
    let preview_request = |viewer: &Client| {
        viewer.request(
            "GET",
            preview.strip_prefix("/api/admin/v1/").unwrap(),
            json!({}),
        )
    };
    app.call(preview_request(&other))
        .await
        .unwrap()
        .assert_status(404);
    app.call(preview_request(&author))
        .await
        .unwrap()
        .assert_ok()
        .assert_header("X-Robots-Tag", "noindex, nofollow")
        .assert_see_html("Ad &lt;1&gt;")
        .assert_see_html("Ad &lt;4&gt;")
        .assert_dont_see_html("Ad &lt;5&gt;");
    let path = format!("cms-placements/{hero}");
    let patch = json!({"versions":{hero.to_string():1},"visible":false});
    app.call(other.request("PATCH", &path, patch.clone()))
        .await
        .unwrap()
        .assert_status(404);
    app.call(author.request(
        "PATCH",
        &path,
        json!({"versions":{hero.to_string():1},"handle":"changed"}),
    ))
    .await
    .unwrap()
    .assert_status(422);
    let data = app
        .get(&format!("/api/v1/cms/entries/{page}"))
        .await
        .unwrap()
        .json();
    let rows = data["data"]["blocks"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["banners"][0]["image"], 3);
    assert_eq!(rows[0]["banners"][1]["image"], 1);
    assert_eq!(rows[0]["banners"][2]["image"], 2);
    assert_eq!(rows[1]["banners"][0]["image"], 4);
    let base = format!("/cms/placements/{hero}/1/images");
    app.get(&format!("{base}/1"))
        .await
        .unwrap()
        .assert_ok()
        .assert_header("content-type", "image/png")
        .assert_header("cache-control", "private, no-store");
    for id in ["01", "4", "5"] {
        app.get(&format!("{base}/{id}"))
            .await
            .unwrap()
            .assert_status(404);
    }
    app.get("/cms/pages/launch")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("Ad &lt;1&gt;")
        .assert_see_html("carousel.js")
        .assert_dont_see_html("Ad &lt;5&gt;");
    app.call(author.request("PATCH", &path, patch.clone()))
        .await
        .unwrap()
        .assert_ok();
    app.call(author.request("PATCH", &path, patch))
        .await
        .unwrap()
        .assert_status(409);
    app.get(&format!("{base}/1"))
        .await
        .unwrap()
        .assert_status(404);
    app.get("/cms/pages/launch")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("Ad &lt;4&gt;")
        .assert_dont_see_html("carousel.js")
        .assert_dont_see_html("Ad &lt;1&gt;");
    app.call(preview_request(&author))
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("Ad &lt;4&gt;")
        .assert_dont_see_html("carousel.js")
        .assert_dont_see_html("Ad &lt;1&gt;");
}

#[tokio::test]
async fn delivery_window_is_half_open_across_two_instances() {
    let (mut app, author, other) = Box::pin(translation_site::<true, true>()).await;
    media(&app).await;
    let start = app.freeze_second().await.unwrap();
    let date = |offset| {
        openrust::time::Timestamp::from_second(
            start.as_date_time().timestamp().as_second() + offset,
        )
        .unwrap()
        .to_string()
    };
    let mut data = slot("hero", &[1]);
    data["banners"][0]["starts_at"] = json!(date(60));
    data["banners"][0]["ends_at"] = json!(date(120));
    let id = create(&mut app, &author, "cms-placements", data).await;
    for handle in ["aside", "empty"] {
        create(&mut app, &author, "cms-placements", slot(handle, &[])).await;
    }
    let entry = landing(&mut app, &author, &other).await;
    let db = if fixture::connection().is_none() {
        Some(app.root().join("cms.sqlite"))
    } else {
        None
    };
    let mut second = Box::pin(site_on::<true, true, true>(vec![Box::new(
        extensions::PublicApi(db),
    )]))
    .await;
    second.travel_to(start.clone());
    let link = format!("/cms/placements/{id}/1/images/1");
    for (delta, count) in [(0, 0), (60, 1), (59, 1), (1, 0)] {
        for site in [&mut app, &mut second] {
            site.travel(delta).seconds().await.unwrap();
            site.artisan(["schedule:run"]).await.assert_successful();
            let web = site.get("/cms/pages/launch").await.unwrap();
            web.assert_ok();
            assert_eq!(web.text().matches("Ad &lt;1&gt;").count(), count);
            let result = site
                .get(&format!("/api/v1/cms/entries/{entry}"))
                .await
                .unwrap();
            result.assert_ok();
            let result = result.json();
            assert_eq!(result["data"]["id"], entry);
            if count == 0 {
                assert!(result["data"].get("blocks").is_none());
            } else {
                assert_eq!(result["data"]["blocks"].as_array().unwrap().len(), count);
                assert_eq!(result["data"]["blocks"][0]["banners"][0]["image"], 1);
            }
        }
        app.get(&link)
            .await
            .unwrap()
            .assert_status(if count == 1 { 200 } else { 404 });
        app.call(author.request("GET", &format!("cms-placements/{id}"), json!({})))
            .await
            .unwrap()
            .assert_ok()
            .assert_see_html(&date(120));
    }
}

#[tokio::test]
#[ignore = "需要 Chromium 和 ADMIN_PLAYWRIGHT_MODULE"]
async fn browser_uses_keyboard_and_respects_reduced_motion() {
    let (mut app, author, other) = Box::pin(translation_site::<true, true>()).await;
    media(&app).await;
    for (key, ids) in [
        ("hero", vec![3, 1, 2]),
        ("aside", vec![4]),
        ("empty", vec![]),
    ] {
        create(&mut app, &author, "cms-placements", slot(key, &ids)).await;
    }
    landing(&mut app, &author, &other).await;
    let (addr, server) = fixture::listen(&app).await;
    let status = tokio::task::spawn_blocking(move || {
        std::process::Command::new("node")
            .arg("../../tests/admin/cms_banners.mjs")
            .arg(addr.port().to_string())
            .status()
            .unwrap()
    })
    .await
    .unwrap();
    server.abort();
    assert!(status.success());
}
