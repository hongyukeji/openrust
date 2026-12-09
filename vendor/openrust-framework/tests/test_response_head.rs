use std::panic::{AssertUnwindSafe, catch_unwind};

use openrust::{
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    head::AssertableHead,
    http::{Json, Response, StatusCode},
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
    view::view,
};
use serde_json::json;

fn broken() -> Response {
    Response::stream(
        StatusCode::OK,
        futures_util::stream::iter([
            Ok("<head><title>Partial</title></head>"),
            Err(std::io::Error::other("测试传输中断")),
        ]),
    )
    .header(http::header::CONTENT_TYPE, "text/html".parse().unwrap())
}

fn fixture() -> TestApp {
    let app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"locale":"en","key":"a".repeat(32)}))].into())
            })
            .with_routing(Routing::default().routes(|router: &mut Router| {
                router.get("/article", || {
                    view("article", ()).with("title", "News & Notes")
                })?;
                router.get("/duplicate", || view("duplicate", ()))?;
                router.get("/implicit", || view("implicit", ()))?;
                router.get("/json", || Json(json!({"title":"JSON"})))?;
                router.get("/broken", || async { broken() })?;
                Ok(())
            }))
    })
    .unwrap();
    let views = app.app().base_path().join("resources/views");
    std::fs::create_dir_all(&views).unwrap();
    std::fs::write(
        views.join("article.blade.html"),
        r#"<!DOCTYPE html><html lang="en"><head>
        <!-- <meta name="comment-only" content="hidden"> -->
        <title>{{ $title }}</title>
        <meta PROPERTY="og:title" content="{{ $title }}" data-inertia="og-title">
        <link rel=canonical href="https://example.test/article?lang=en&amp;page=1">
        <script type="application/ld+json">{"@type":"Article","name":"A & B"}</script>
        <script>const text = "<meta name='script-only' content='hidden'>";</script>
        <template><meta name="template-only" content="hidden"></template>
        </head><body><meta name="body-only" content="hidden"><h1>{{ $title }}</h1></body></html>"#,
    )
    .unwrap();
    std::fs::write(
        views.join("duplicate.blade.html"),
        "<html><head><title>A</title><title>B</title></head><body></body></html>",
    )
    .unwrap();
    std::fs::write(
        views.join("implicit.blade.html"),
        "<title>Implicit</title><meta name=description content=before><body><meta name=after content=hidden></body>",
    )
    .unwrap();
    app
}

#[tokio::test]
async fn asserts_real_blade_metadata_and_ignores_non_head_markup() {
    let fixture = fixture();
    let response = MakesHttpRequests::get(fixture.app(), "/article").await;
    let head: AssertableHead = response.assert_ok().assert_view_is("article").assert_head();
    let _ = head
        .title("News & Notes")
        .meta("og:title", "News & Notes")
        .link("canonical", "https://example.test/article?lang=en&page=1")
        .schema("Article")
        .has("og-title")
        .has("canonical")
        .missing("script-only")
        .missing("comment-only")
        .missing("template-only")
        .missing("body-only");
    let _ = MakesHttpRequests::get(fixture.app(), "/implicit")
        .await
        .assert_ok()
        .assert_head()
        .title("Implicit")
        .meta("description", "before")
        .missing("after");
}

#[tokio::test]
async fn rejects_duplicate_titles_non_html_and_incomplete_responses() {
    let fixture = fixture();
    let duplicate = MakesHttpRequests::get(fixture.app(), "/duplicate").await;
    assert!(catch_unwind(AssertUnwindSafe(|| duplicate.assert_head().title("A"))).is_err());
    let json = MakesHttpRequests::get(fixture.app(), "/json").await;
    assert!(catch_unwind(AssertUnwindSafe(|| json.assert_head())).is_err());
    let partial = MakesHttpRequests::get(fixture.app(), "/broken").await;
    partial.assert_body_failed();
    let Err(failure) = catch_unwind(AssertUnwindSafe(|| partial.assert_head())) else {
        panic!("不完整正文应使 Head 断言失败");
    };
    let message = failure.downcast_ref::<String>().unwrap();
    assert!(message.contains("测试传输中断"), "{message}");
}
