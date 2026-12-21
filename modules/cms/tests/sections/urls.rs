use super::*;

async fn sitemap(app: &mut TestApp, path: &str) -> Vec<String> {
    let reply = app.get(path).await.unwrap();
    reply.assert_ok();
    let text = reply.text();
    let mut xml = quick_xml::Reader::from_str(&text);
    let mut urls = Vec::new();
    loop {
        match xml.read_event().unwrap() {
            quick_xml::events::Event::Start(tag) if tag.name().as_ref() == "loc" => {
                urls.push(xml.read_text(tag.name()).unwrap().as_ref().to_owned())
            }
            quick_xml::events::Event::Eof => return urls,
            _ => {}
        }
    }
}

#[tokio::test]
async fn canonical_addresses_follow_approved_snapshots_and_never_redirect_through_an_alias() {
    let (mut app, author, reviewer) = Box::pin(review_site::<true>()).await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Press","handle":"press"}),
    )
    .await;
    let draft = |slug: &str| json!({"model_id":model,"title":"Public news","content":"Story body","url_slug":slug,"seo_title":"News <script>","seo_description":"A & B <tag>"});
    for slug in [
        "pages",
        "entries",
        "admin",
        "a--b",
        "admin/page",
        "../other",
        "%2ffoo",
        "//wrong.test",
        "https://wrong.test",
        "News",
    ] {
        app.call(author.request("POST", "cms-entries", draft(slug)))
            .await
            .unwrap()
            .assert_status(422);
    }
    let entry = create(&mut app, &author, "cms-entries", draft("release")).await;
    app.call(author.request("POST", "cms-entries", draft("release")))
        .await
        .unwrap()
        .assert_status(422);
    let default = format!("/cms/entries/{entry}");
    app.get("/cms/release").await.unwrap().assert_status(404);
    assert!(sitemap(&mut app, "/cms/sitemap.xml").await.is_empty());
    publish(&mut app, &author, &reviewer, entry).await;
    let url = "http://localhost/cms/release";
    app.get(&default)
        .await
        .unwrap()
        .assert_status(301)
        .assert_redirect_to(url);
    app.get("/cms/release")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("<title>News &lt;script&gt;</title>")
        .assert_see_html("A &amp; B &lt;tag&gt;")
        .assert_see_html(url)
        .assert_dont_see_html("<script>");
    app.get("/cms/re%6cease").await.unwrap().assert_status(404);
    assert_eq!(sitemap(&mut app, "/cms/sitemap.xml").await, [url]);
    check_http(&app).await;
    let path = format!("cms-entries/{entry}");
    for (current, old, new) in [(2, "release", "revised"), (4, "revised", "final")] {
        let update = json!({"versions":{entry.to_string():current},"url_slug":new,"seo_title":format!("New {new}"),"seo_description":null});
        app.call(reviewer.request("PATCH", &path, update.clone()))
            .await
            .unwrap()
            .assert_status(404);
        app.call(author.request("PATCH", &path, update))
            .await
            .unwrap()
            .assert_ok();
        app.get(&format!("/cms/{new}"))
            .await
            .unwrap()
            .assert_status(404);
        app.get(&format!("/cms/{old}"))
            .await
            .unwrap()
            .assert_ok()
            .assert_dont_see_html(&format!("New {new}"));
        assert_eq!(
            sitemap(&mut app, "/cms/sitemap.xml").await,
            [format!("http://localhost/cms/{old}")]
        );
        publish_revision(&mut app, &author, &reviewer, entry, current + 1).await;
    }
    let target = "http://localhost/cms/final";
    for path in [&default, "/cms/release", "/cms/revised"] {
        app.get(path)
            .await
            .unwrap()
            .assert_status(301)
            .assert_redirect_to(target);
    }
    app.get("/cms/final")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("New final")
        .assert_see_html("Story body");
    app.call(author.request("POST", "cms-entries", draft("release")))
        .await
        .unwrap()
        .assert_status(422);
    assert_eq!(sitemap(&mut app, "/cms/sitemap.xml").await, [target]);
    let record = app
        .call(reviewer.request(
            "GET",
            "cms-reviews?filter[review_state]=published",
            json!({}),
        ))
        .await
        .unwrap()
        .json()["data"][0]["id"]
        .as_i64()
        .unwrap();
    app.call(reviewer.request(
        "POST",
        &format!("cms-reviews/{record}/actions/withdraw"),
        json!({"versions":{record.to_string():2}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    for path in [&default, "/cms/release", "/cms/revised", "/cms/final"] {
        app.get(path).await.unwrap().assert_status(404);
    }
    assert!(sitemap(&mut app, "/cms/sitemap.xml").await.is_empty());
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let mut schema = db.get_schema_builder();
    assert!(schema.has_table("cms_entry_paths").await.unwrap());
    app.artisan(["migrate:rollback", "--step=2", "--force"])
        .await
        .assert_successful();
    assert!(!schema.has_table("cms_entry_paths").await.unwrap());
    assert!(!schema.has_column("cms_entries", "url_slug").await.unwrap());
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    assert!(sitemap(&mut app, "/cms/sitemap.xml").await.is_empty());
    assert!(schema.has_table("cms_entry_paths").await.unwrap());
    assert!(schema.has_column("cms_entries", "url_slug").await.unwrap());
    app.get(&default).await.unwrap().assert_status(404);
}

#[tokio::test]
async fn sitemap_chunks_only_published_pages_and_uses_the_site_host() {
    let (mut app, author, reviewer) = Box::pin(media_site()).await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Page","handle":"page"}),
    )
    .await;
    let id = create(
        &mut app,
        &author,
        "cms-entries",
        json!({"title":"About","page_slug":"about","content":"About us","model_id":model}),
    )
    .await;
    publish(&mut app, &author, &reviewer, id).await;
    app.get("/cms/pages/about")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("<title>About</title>")
        .assert_see_html("http://localhost/cms/pages/about");
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("WITH RECURSIVE seq(id) AS (SELECT 2 UNION ALL SELECT id+1 FROM seq WHERE id<1003) INSERT INTO cms_entries(id,owner_id,model_id,title,content) SELECT id,1,1,'Draft','Example' FROM seq",&[]).await.unwrap();
    db.statement("INSERT INTO cms_entry_revisions(entry_id,editor_id,model_revision,revision,snapshot,saved_at,review_state,closes_at,opens_at) SELECT id,1,1,1,'{}','2026-12-21','published',CASE WHEN id=1002 THEN 10 END,CASE WHEN id=1002 THEN 1 END FROM cms_entries WHERE id BETWEEN 2 AND 1002",&[]).await.unwrap();
    assert_eq!(
        sitemap(&mut app, "/cms/sitemap.xml").await,
        [
            "http://localhost/cms/sitemap.xml?page=1",
            "http://localhost/cms/sitemap.xml?page=2"
        ]
    );
    let first = sitemap(&mut app, "/cms/sitemap.xml?page=1").await;
    assert_eq!(first.len(), 1000);
    assert_eq!(first[0], "http://localhost/cms/pages/about");
    assert_eq!(first[999], "http://localhost/cms/entries/1000");
    assert_eq!(
        sitemap(&mut app, "/cms/sitemap.xml?page=2").await,
        ["http://localhost/cms/entries/1001"]
    );
    app.get("/cms/sitemap.xml?page=0")
        .await
        .unwrap()
        .assert_status(422);
    app.get("/cms/sitemap.xml?page=3")
        .await
        .unwrap()
        .assert_status(404);
}

// 仅显式选择本次验收容器，绝不沿用开发库或其他测试的默认连接。
pub(super) fn connection() -> Option<Value> {
    let kind = std::env::var("CMS_TEST_DATABASE").ok()?;
    let (key, prefix, port) = match kind.as_str() {
        "mysql" => ("MYSQL", "mysql://root:", "3306/tcp"),
        "pgsql" => ("POSTGRES", "postgresql://acceptance:", "5432/tcp"),
        _ => panic!("未知的 CMS 验收数据库"),
    };
    assert_eq!(std::env::var(format!("REQUIRE_{key}")).as_deref(), Ok("1"));
    let id = std::env::var(format!("ACCEPTANCE_{key}_CONTAINER")).unwrap();
    let out = std::process::Command::new("docker")
        .args(["inspect", "--type", "container", &id])
        .output()
        .unwrap();
    assert!(out.status.success());
    let row = &serde_json::from_slice::<Value>(&out.stdout).unwrap()[0];
    assert!(
        row["Config"]["Labels"]["org.openrust.acceptance.run"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
    );
    assert!(
        row["HostConfig"]["Tmpfs"]
            .as_object()
            .is_some_and(|t| !t.is_empty())
    );
    let endpoint = &row["NetworkSettings"]["Ports"][port][0];
    assert_eq!(endpoint["HostIp"], "127.0.0.1");
    let port = endpoint["HostPort"]
        .as_str()
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let url = std::env::var(format!("TEST_{key}_URL")).unwrap();
    assert!(
        url.starts_with(prefix) && url.ends_with(&format!("@127.0.0.1:{port}/acceptance_fixture"))
    );
    Some(json!({"default":kind,"connections":{(kind):{"url":url}}}))
}

async fn check_http(app: &TestApp) {
    use openrust::contracts::http::Kernel as _;
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let router = axum::Router::new().fallback(move |request: axum::extract::Request| {
        let kernel = kernel.clone();
        async move { kernel.handle_transport(request).await }
    });
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    for (method, path, host) in [
        ("GET", "release", "untrusted.example.test"),
        ("GET", "release", "localhost"),
        ("HEAD", "release", "localhost"),
        ("GET", "sitemap.xml", "localhost"),
    ] {
        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        stream
            .write_all(
                format!(
                    "{method} /cms/{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).await.unwrap();
        if host != "localhost" {
            assert!(text.starts_with("HTTP/1.1 400"), "{text}");
            assert!(!text.contains("News"));
            continue;
        }
        assert!(text.starts_with("HTTP/1.1 200"), "{text}");
        let (_, body) = text.split_once("\r\n\r\n").unwrap();
        if method == "HEAD" {
            assert!(body.is_empty());
        } else {
            assert!(body.contains("http://localhost/cms/release"));
            assert!(!body.contains("untrusted.example.test"));
        }
    }
    server.abort();
}

#[tokio::test]
async fn page_alias_can_be_cleared_and_restored_without_redirect_cycles() {
    let (mut app, author, reviewer) = Box::pin(review_site::<false>()).await;
    let model = create(
        &mut app,
        &author,
        "cms-models",
        json!({"title":"Page","handle":"page"}),
    )
    .await;
    let draft = json!({"model_id":model,"page_slug":"about-us","title":"About","content":"About page","url_slug":"team","seo_title":"Our people"});
    for (key, n) in [
        ("url_slug", 81),
        ("seo_title", 161),
        ("seo_description", 321),
    ] {
        let mut invalid = draft.clone();
        invalid[key] = json!("a".repeat(n));
        app.call(author.request("POST", "cms-entries", invalid))
            .await
            .unwrap()
            .assert_status(422);
    }
    let id = create(&mut app, &author, "cms-entries", draft).await;
    let path = format!("cms-entries/{id}");
    let page = "/cms/pages/about-us";
    let pretty = "/cms/team";
    publish(&mut app, &author, &reviewer, id).await;
    app.get(page)
        .await
        .unwrap()
        .assert_status(301)
        .assert_redirect_to("http://localhost/cms/team");
    app.get(pretty)
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("<title>Our people</title>");
    app.call(author.request(
        "PATCH",
        &path,
        json!({"versions":{id.to_string():2},"url_slug":"","seo_title":null}),
    ))
    .await
    .unwrap()
    .assert_ok();
    publish_revision(&mut app, &author, &reviewer, id, 3).await;
    app.get(pretty)
        .await
        .unwrap()
        .assert_status(301)
        .assert_redirect_to("http://localhost/cms/pages/about-us");
    app.get(page)
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("<title>About</title>");
    assert_eq!(
        sitemap(&mut app, "/cms/sitemap.xml").await,
        ["http://localhost/cms/pages/about-us"]
    );
    app.call(author.request(
        "POST",
        &format!("{path}/actions/restore"),
        json!({"source_revision":1,"versions":{id.to_string():4}}),
    ))
    .await
    .unwrap()
    .assert_ok();
    app.get(page)
        .await
        .unwrap()
        .assert_ok()
        .assert_dont_see_html("Our people");
    publish_revision(&mut app, &author, &reviewer, id, 5).await;
    app.get(page)
        .await
        .unwrap()
        .assert_status(301)
        .assert_redirect_to("http://localhost/cms/team");
    app.get(pretty)
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("<title>Our people</title>");
}
