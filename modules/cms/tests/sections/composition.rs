use super::*;
use module_cms::extensions::{BlockType, RegistrationError, Registry};
use openrust::{
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

fn block(kind: &str, input: &str) -> Value {
    json!({"block_kind":kind,"block_input":input})
}
fn page(model: i64, slug: &str, blocks: Vec<Value>) -> Value {
    json!({"title":"Feature page","page_slug":slug,"model_id":model,"content":"Highlights","page_blocks":blocks})
}

#[tokio::test]
async fn shared_cards_only_follow_public_versions_and_cannot_nest() {
    let (mut app, author, reviewer) = Box::pin(translation_site::<true, true>()).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("INSERT INTO admin_media(id,user_id,name,path,mime,bytes) VALUES (1,1,'guide.png','one.png','image/png',20)",&[]).await.unwrap();
    let model=create(&mut app,&author,"cms-models",json!({"title":"Catalog","handle":"catalog","attributes":[{"handle":"public_spec_size","label":"Size","kind":"text"}]})).await;
    let source=create(&mut app,&author,"cms-entries",json!({"title":"North","model_id":model,"page_layout":"product","content":"Chair","gallery_ids":[1],"attributes":[{"handle":"public_spec_size","field_value":"small"}]})).await;
    let card = block("feature", &source.to_string());
    for rows in [
        vec![card.clone()],
        vec![block("bad", "bad")],
        vec![block("feature", "0")],
        vec![block("text", "line"); 101],
    ] {
        app.call(author.request("POST", "cms-entries", page(model, "bad", rows)))
            .await
            .unwrap()
            .assert_status(422);
    }
    publish(&mut app, &author, &reviewer, source).await;
    let foreign = create(
        &mut app,
        &reviewer,
        "cms-models",
        json!({"title":"Other","handle":"other"}),
    )
    .await;
    app.call(reviewer.request(
        "POST",
        "cms-entries",
        page(foreign, "foreign", vec![card.clone()]),
    ))
    .await
    .unwrap()
    .assert_status(422);
    let mut ids = Vec::new();
    for slug in ["north", "south"] {
        let entry = create(
            &mut app,
            &author,
            "cms-entries",
            page(
                model,
                slug,
                vec![
                    block("heading", "Collection"),
                    card.clone(),
                    block("text", "<script>"),
                ],
            ),
        )
        .await;
        publish(&mut app, &author, &reviewer, entry).await;
        ids.push(entry);
        let link = format!("/cms/entries/{source}/revisions/2/gallery/1");
        app.get(&format!("/cms/pages/{slug}"))
            .await
            .unwrap()
            .assert_ok()
            .assert_see_html(&link)
            .assert_see_html("North")
            .assert_see_html("&lt;script&gt;");
        let api = app
            .get(&format!("/api/v1/cms/entries/{entry}"))
            .await
            .unwrap();
        let rows = &api.json()["data"]["blocks"];
        assert_eq!(rows[0]["kind"], "heading");
        assert_eq!(rows[1]["images"], json!([1]));
        assert_eq!(rows[2]["text"], "<script>");
        assert!(!rows.to_string().contains("block_input"));
    }
    let first = ids[0];
    for id in [first, ids[1]] {
        let invalid=app.call(author.request("PATCH",&format!("cms-entries/{first}"),json!({"versions":{first.to_string():2},"page_blocks":[block("feature",&id.to_string())]}))).await.unwrap();
        invalid.assert_status(422);
        assert!(invalid.json()["errors"]["page_blocks.0.block_input"].is_array());
    }
    app.call(author.request(
        "PATCH",
        &format!("cms-entries/{source}"),
        json!({"versions":{source.to_string():2},"title":"Fresh"}),
    ))
    .await
    .unwrap()
    .assert_ok();
    for slug in ["north", "south"] {
        app.get(&format!("/cms/pages/{slug}"))
            .await
            .unwrap()
            .assert_ok()
            .assert_see_html("North")
            .assert_dont_see_html("Fresh");
    }
    let review = publish_revision(&mut app, &author, &reviewer, source, 3).await;
    for slug in ["north", "south"] {
        app.get(&format!("/cms/pages/{slug}"))
            .await
            .unwrap()
            .assert_ok()
            .assert_see_html("Fresh")
            .assert_see_html("/revisions/4/gallery/1")
            .assert_dont_see_html("North");
    }
    app.call(reviewer.request(
        "POST",
        &format!("cms-reviews/{review}/actions/withdraw"),
        json!({"versions":{review.to_string():2}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    for slug in ["north", "south"] {
        app.get(&format!("/cms/pages/{slug}"))
            .await
            .unwrap()
            .assert_ok()
            .assert_see_html("Collection")
            .assert_dont_see_html("Fresh")
            .assert_dont_see_html("/gallery/");
    }
    for entry in ids {
        let body = app
            .get(&format!("/api/v1/cms/entries/{entry}"))
            .await
            .unwrap()
            .json()["data"]
            .clone();
        assert_eq!(body["blocks"].as_array().unwrap().len(), 2);
        assert!(!body.to_string().contains("Fresh"));
    }
}

struct Badge;
impl BlockType for Badge {
    fn project(&self, input: &str) -> Option<String> {
        match input {
            "private-42" => Some("Gold tier".into()),
            "unsafe" => Some("<script>".into()),
            _ => None,
        }
    }
}
struct Editorial;
impl ServiceProvider for Editorial {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.make::<Registry>()
                .await?
                .register_block("badge", Badge)?;
            Ok(())
        })
    }
}

#[tokio::test]
async fn external_block_only_exposes_its_reviewed_projection_while_installed() {
    let (mut app, author, reviewer) =
        Box::pin(section_site::<false, true>(vec![Box::new(Editorial)])).await;
    let registry = app.app().make::<Registry>().await.unwrap();
    assert!(matches!(
        registry.register_block("feature", Badge),
        Err(RegistrationError::Invalid(_))
    ));
    assert!(matches!(
        registry.register_block("badge", Badge),
        Err(RegistrationError::Duplicate(_))
    ));
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Badge","handle":"badge"}),
    )
    .await;
    for value in ["unsafe", "invalid"] {
        app.call(author.request(
            "POST",
            "cms-entries",
            page(model, "tier", vec![block("badge", value)]),
        ))
        .await
        .unwrap()
        .assert_status(422);
    }
    let id = create(
        &mut app,
        &author,
        "cms-entries",
        page(model, "tier", vec![block("badge", "private-42")]),
    )
    .await;
    let review = publish(&mut app, &author, &reviewer, id).await;
    let preview = app
        .call(reviewer.request("GET", &format!("cms-reviews/{review}?blocks=1"), json!({})))
        .await
        .unwrap()
        .json()["blocks"]
        .to_string();
    assert!(preview.contains("Gold tier") && !preview.contains("private-42"));
    let api = format!("/api/v1/cms/entries/{id}");
    let url = "/cms/pages/tier";
    for path in [url, api.as_str()] {
        app.get(path)
            .await
            .unwrap()
            .assert_ok()
            .assert_see_html("Gold tier")
            .assert_dont_see_html("private-42");
    }
    let mut disabled = Box::pin(test_site::<true>(vec![Box::new(extensions::PublicApi(
        Some(app.root().join("cms.sqlite")),
    ))]))
    .await;
    for path in [url, api.as_str()] {
        disabled
            .get(path)
            .await
            .unwrap()
            .assert_ok()
            .assert_dont_see_html("Gold tier")
            .assert_dont_see_html("private-42");
    }
    app.get(url).await.unwrap().assert_see_html("Gold tier");
}

#[tokio::test]
async fn one_to_a_hundred_cards_use_a_single_source_query() {
    let (mut app, author, reviewer) = Box::pin(translation_site::<true, true>()).await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let model=create(&mut app,&author,"cms-models",json!({"title":"Catalog","handle":"catalog","attributes":[{"handle":"public_spec_size","label":"Size","kind":"text"}]})).await;
    let mut cards = Vec::new();
    for i in 1..=10 {
        db.statement(&format!("INSERT INTO admin_media(id,user_id,name,path,mime,bytes) VALUES ({i},1,'pic{i}.png','pic{i}.png','image/png',20)"),&[]).await.unwrap();
    }
    for i in 1..=5 {
        let entry=create(&mut app,&author,"cms-entries",json!({"title":format!("Story <{i}>"),"model_id":model,"page_layout":"product","content":"Chair","gallery_ids":[i*2-1,i*2],"attributes":[{"handle":"public_spec_size","field_value":"small"}]})).await;
        publish(&mut app, &author, &reviewer, entry).await;
        cards.push(block("feature", &entry.to_string()));
    }
    let mut baseline = None;
    for n in [1, 100] {
        let slug = format!("batch-{n}");
        let rows = cards.iter().cycle().take(n).cloned().collect();
        let entry = create(&mut app, &author, "cms-entries", page(model, &slug, rows)).await;
        publish(&mut app, &author, &reviewer, entry).await;
        db.enable_query_log();
        db.flush_query_log();
        let page = app.get(&format!("/cms/pages/{slug}")).await.unwrap();
        let queries = db.get_query_log();
        db.disable_query_log();
        page.assert_ok();
        let html = page.text();
        assert_eq!(html.matches("<article>").count(), n);
        assert_eq!(html.matches("/gallery/").count(), 2 * n);
        let mut rest = html.as_str();
        for i in (1..=5).cycle().take(n) {
            rest = rest
                .split_once(&format!("Story &lt;{i}&gt;</a>"))
                .unwrap()
                .1;
        }
        let content = queries
            .iter()
            .filter(|q| {
                q.query.contains("cms_entry_revisions")
                    || q.query.contains("cms_entries")
                    || q.query.contains("admin_media")
                    || q.query.contains("cms_page_blocks")
            })
            .count();
        eprintln!(
            "blocks={n} content={content} total={} bytes={}",
            queries.len(),
            html.len()
        );
        assert!((2..=3).contains(&content));
        assert_eq!(*baseline.get_or_insert(queries.len()), queries.len());
    }
}

#[tokio::test]
async fn block_ids_follow_reordering_and_recovery_revalidates_input() {
    let (mut app, author, reviewer) = Box::pin(translation_site::<true, true>()).await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Notes","handle":"notes"}),
    )
    .await;
    let entry = create(
        &mut app,
        &author,
        "cms-entries",
        page(
            model,
            "notes",
            vec![block("text", "First"), block("heading", "Second")],
        ),
    )
    .await;
    let path = format!("cms-entries/{entry}");
    let read = || author.request("GET", &path, json!({}));
    let original = app.call(read()).await.unwrap().json()["data"]["page_blocks"].clone();
    let reversed = json!([original[1], original[0]]);
    let update = |user: &Client| {
        user.request(
            "PATCH",
            &path,
            json!({"versions":{entry.to_string():1},"page_blocks":reversed}),
        )
    };
    app.call(update(&reviewer))
        .await
        .unwrap()
        .assert_status(404);
    app.call(update(&author)).await.unwrap().assert_ok();
    app.call(update(&author)).await.unwrap().assert_status(409);
    let reordered = app.call(read()).await.unwrap().json()["data"]["page_blocks"].clone();
    for i in [0usize, 1] {
        assert!(original[i]["id"].is_i64());
        assert_eq!(reordered[i]["id"], original[1 - i]["id"]);
        assert_eq!(reordered[i]["block_input"], original[1 - i]["block_input"]);
    }
    app.call(author.request(
        "POST",
        &format!("{path}/actions/restore"),
        json!({"source_revision":1,"versions":{entry.to_string():2}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    let restored = app.call(read()).await.unwrap().json()["data"].clone();
    assert_eq!(restored["revision"], 3);
    assert_eq!(restored["page_blocks"][0]["block_input"], "First");
    assert_eq!(restored["page_blocks"][1]["block_input"], "Second");
    assert_eq!(restored["page_blocks"][1]["block_kind"], "heading");
    app.get("/cms/pages/notes")
        .await
        .unwrap()
        .assert_status(404);
}

#[tokio::test]
#[ignore = "需要 openrust-admin/ui、Chromium 和 ADMIN_PLAYWRIGHT_MODULE"]
async fn editor_reorders_real_page_blocks() {
    let (mut app, author, _reviewer) = Box::pin(translation_site::<true, true>()).await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Notes","handle":"notes"}),
    )
    .await;
    let entry = create(
        &mut app,
        &author,
        "cms-entries",
        page(
            model,
            "editor",
            vec![block("text", "First"), block("heading", "Second")],
        ),
    )
    .await;
    let (addr, server) = fixture::listen(&app).await;
    let status = tokio::task::spawn_blocking(move || {
        std::process::Command::new("node")
            .arg("../../tests/admin/cms_blocks.mjs")
            .arg(addr.port().to_string())
            .arg(entry.to_string())
            .status()
            .unwrap()
    })
    .await
    .unwrap();
    server.abort();
    assert!(status.success());
}

pub(super) async fn preview_path(app: &mut TestApp, author: &Client, id: i64) -> String {
    let response = app
        .call(author.request("GET", &format!("cms-entries/{id}?blocks=1"), json!({})))
        .await
        .unwrap();
    response.assert_ok();
    response.json()["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|b| b["body"].as_str())
        .find(|s| s.contains("/cms-preview/"))
        .expect("单页详情提供预览地址")
        .to_owned()
}

#[tokio::test]
async fn preview_is_private_bound_to_the_current_revision_and_expires() {
    let (mut app, author, reviewer) = Box::pin(translation_site::<true, true>()).await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Notes","handle":"notes"}),
    )
    .await;
    let id = create(
        &mut app,
        &author,
        "cms-entries",
        page(model, "notes", vec![block("text", "Draft only")]),
    )
    .await;
    app.freeze_time().await.unwrap();
    let url = preview_path(&mut app, &author, id).await;
    let visit = |user: &Client, url: &str| {
        user.request(
            "GET",
            url.strip_prefix("/api/admin/v1/").unwrap(),
            json!({}),
        )
    };
    let response = app.call(visit(&author, &url)).await.unwrap();
    response
        .assert_ok()
        .assert_see_html("Draft only")
        .assert_header_contains("Cache-Control", "no-store")
        .assert_header("X-Robots-Tag", "noindex, nofollow")
        .assert_header("Referrer-Policy", "no-referrer");
    app.call(visit(&reviewer, &url))
        .await
        .unwrap()
        .assert_status(404);
    app.call(visit(&author, &format!("{url}&altered=1")))
        .await
        .unwrap()
        .assert_status(403);
    app.call(
        http::Request::builder()
            .uri(&url)
            .header("accept", "application/json")
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_status(401);
    app.get("/cms/pages/notes")
        .await
        .unwrap()
        .assert_status(404);
    app.get(&format!("/api/v1/cms/entries/{id}"))
        .await
        .unwrap()
        .assert_status(404);
    app.travel(301).seconds().await.unwrap();
    app.call(visit(&author, &url))
        .await
        .unwrap()
        .assert_status(403);
    let fresh = preview_path(&mut app, &author, id).await;
    app.call(visit(&author, &fresh)).await.unwrap().assert_ok();
    publish(&mut app, &author, &reviewer, id).await;
    app.call(visit(&author, &fresh))
        .await
        .unwrap()
        .assert_status(404);
    app.call(author.request(
        "PATCH",
        &format!("cms-entries/{id}"),
        json!({"title":"Unreleased draft","versions":{id.to_string():2}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    let latest = preview_path(&mut app, &author, id).await;
    app.call(visit(&author, &latest))
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("Unreleased draft");
    app.get("/cms/pages/notes")
        .await
        .unwrap()
        .assert_ok()
        .assert_dont_see_html("Unreleased draft");
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement(
        "DELETE FROM admin_role_permissions WHERE ability='cms.entry.view'",
        &[],
    )
    .await
    .unwrap();
    app.call(visit(&author, &latest))
        .await
        .unwrap()
        .assert_status(403);
}

#[tokio::test]
async fn disabling_public_pages_removes_preview_urls_and_the_private_route() {
    let mut app = Box::pin(site_on::<false, false, true>(Vec::new())).await;
    let author = editor(&mut app).await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Notes","handle":"notes"}),
    )
    .await;
    let id = create(
        &mut app,
        &author,
        "cms-entries",
        page(model, "notes", vec![block("text", "Draft only")]),
    )
    .await;
    let response = app
        .call(author.request("GET", &format!("cms-entries/{id}?blocks=1"), json!({})))
        .await
        .unwrap();
    response.assert_ok();
    assert!(
        !response.json()["blocks"]
            .to_string()
            .contains("cms-preview")
    );
    app.call(author.request("GET", &format!("cms-preview/{id}/1"), json!({})))
        .await
        .unwrap()
        .assert_status(404);
    app.get("/cms/pages/notes")
        .await
        .unwrap()
        .assert_status(404);
    app.get(&format!("/api/v1/cms/entries/{id}"))
        .await
        .unwrap()
        .assert_status(404);
}
