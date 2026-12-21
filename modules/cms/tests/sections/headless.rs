use super::*;

async fn seed() -> (TestApp, Client, i64, i64, i64) {
    let (mut app, author, reviewer) = Box::pin(translation_site::<true, true>()).await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Bulletin","handle":"bulletin"}),
    )
    .await;
    let section = create(
        &mut app,
        &author,
        "cms-sections",
        json!({"title":"Board","parent_id":0}),
    )
    .await;
    let input = json!({"model_id":model,"title":"News <b>","content":"Public <script>","section_id":section,"url_slug":"public-news","content_locale":"en"});
    let id = create(&mut app, &author, "cms-entries", input).await;
    let key = publish(&mut app, &author, &reviewer, id).await;
    app.call(author.request("PATCH",&format!("cms-entries/{id}"),json!({"title":"PRIVATE","content":"PRIVATE DRAFT","url_slug":"private-draft","section_id":null,"versions":{id.to_string():2}}))).await.unwrap().assert_ok();
    (app, reviewer, section, id, key)
}

#[tokio::test]
async fn feed_exposes_only_published_fields_and_applies_all_filters_before_paging() {
    let (mut app, reviewer, section, id, key) = Box::pin(seed()).await;
    let base = "/api/v1/cms/entries";
    for suffix in [
        "".to_owned(),
        format!("?section={section}&content_locale=en&slug=public-news&page=1"),
    ] {
        let response = app.get(&format!("{base}{suffix}")).await.unwrap();
        response
            .assert_ok()
            .assert_dont_see_html("PRIVATE")
            .assert_dont_see_html("private-draft");
        let doc = response.json();
        let row = &doc["data"][0];
        assert_eq!(
            doc["meta"],
            json!({"page":1,"per_page":20,"total":1,"total_pages":1})
        );
        assert_eq!(row["id"], id);
        assert_eq!(row["section"], section);
        assert_eq!(row["revision"], 2);
        assert_eq!(row["title"], "News <b>");
        assert_eq!(row["slug"], "public-news");
        assert_eq!(row["locale"], "en");
        assert_eq!(row.as_object().unwrap().len(), 8);
    }
    for q in [
        "page=0",
        "page=0001",
        "section=-2",
        "content_locale=bogus",
        "slug=admin",
        "slug=bad%2Fname",
        "review_state=pending",
        "content_locale[]=en",
    ] {
        app.get(&format!("{base}?{q}"))
            .await
            .unwrap()
            .assert_status(422);
    }
    for q in [
        "slug=private-draft",
        "content_locale=zh-Hans",
        "section=999",
        "page=2",
    ] {
        let reply = app.get(&format!("{base}?{q}")).await.unwrap();
        reply.assert_ok();
        assert_eq!(reply.json()["data"], json!([]));
    }
    app.call(reviewer.request(
        "POST",
        &format!("cms-reviews/{key}/actions/withdraw"),
        json!({"versions":{key.to_string():2}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    let gone = app.get(base).await.unwrap();
    gone.assert_ok();
    assert_eq!(gone.json()["meta"]["total"], 0);
    app.get(&format!("{base}/{id}"))
        .await
        .unwrap()
        .assert_status(404);
}

#[tokio::test]
#[ignore = "跨站浏览器验收需要本地 Chromium 和 ADMIN_PLAYWRIGHT_MODULE"]
async fn cross_origin_standalone_reader() {
    let (app, _, section, _, review) = Box::pin(seed()).await;
    let (addr, server) = fixture::listen(&app).await;
    let status = tokio::task::spawn_blocking(move || {
        std::process::Command::new("node")
            .arg("../../tests/admin/cms_reader.mjs")
            .args([
                addr.port().to_string(),
                section.to_string(),
                review.to_string(),
            ])
            .status()
            .unwrap()
    })
    .await
    .unwrap();
    server.abort();
    assert!(status.success());
}

#[tokio::test]
async fn feed_slices_the_visible_set_and_does_not_need_web_routes() {
    let mut app = Box::pin(site_on::<false, false, true>(Vec::new())).await;
    let author = editor(&mut app).await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Article","handle":"article"}),
    )
    .await;
    assert_eq!(model, 1);
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("WITH RECURSIVE seq(id) AS (SELECT 1 UNION ALL SELECT id+1 FROM seq WHERE id<23) INSERT INTO cms_entries(id,owner_id,model_id,title,content,content_locale) SELECT id,1,1,'Private','Draft','zh-Hans' FROM seq",&[]).await.unwrap();
    db.statement("INSERT INTO cms_entry_revisions(entry_id,editor_id,model_revision,revision,snapshot,saved_at,review_state,review_title,reviewed_at,opens_at,closes_at) SELECT id,1,1,1,'{}','2026-12-21','published','News','2026-12-21',CASE WHEN id=22 THEN 1 END,CASE WHEN id=22 THEN 10 END FROM cms_entries WHERE id<23",&[]).await.unwrap();
    app.get("/cms").await.unwrap().assert_status(404);
    for (page, count, first) in [(1, 20, 21), (2, 1, 1)] {
        let response = app
            .get(&format!(
                "/api/v1/cms/entries?content_locale=zh-Hans&page={page}"
            ))
            .await
            .unwrap();
        response.assert_ok().assert_dont_see_html("Private");
        let items = response.json();
        assert_eq!(
            items["meta"],
            json!({"page":page,"per_page":20,"total_pages":2,"total":21})
        );
        assert_eq!(items["data"].as_array().unwrap().len(), count);
        assert_eq!(items["data"][0]["id"], first);
    }
}
