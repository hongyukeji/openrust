#![cfg(feature = "inertia")]

use base64::{Engine as _, engine::general_purpose::URL_SAFE};
use openrust::{
    contracts::{foundation::Application as _, support::Responsable as _},
    database::Value,
    foundation::configuration::Routing,
    http::{HttpError, HttpFuture, Request, Response},
    inertia::{self, Middleware, Page, props},
    pagination::{Cursor, CursorPaginator, Paginator, PaginatorOptions, SimplePaginator},
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

struct Pages;

impl Middleware for Pages {
    fn version(&self) -> Option<String> {
        Some("current".into())
    }
}

fn projects(cursor: Option<&Cursor>) -> CursorPaginator<u64> {
    CursorPaginator::new(
        if cursor.is_some() {
            vec![9_u64, 10]
        } else {
            vec![7_u64, 9]
        },
        1,
        cursor,
        PaginatorOptions {
            cursor_name: Some("projects"),
            ..Default::default()
        },
        |&item| [("id", Value::Unsigned(item))],
    )
    .unwrap()
}

fn dashboard(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let encoded = request.query(Some("projects"))?;
        let cursor = encoded
            .as_ref()
            .and_then(serde_json::Value::as_str)
            .map(Cursor::from_encoded)
            .transpose()
            .unwrap();

        let users = Paginator::with_options(
            vec!["Ada"],
            6,
            2,
            Some(2),
            PaginatorOptions {
                page_name: Some("users"),
                ..Default::default()
            },
        )
        .unwrap();
        let teams = SimplePaginator::new(
            vec!["Engineering", "Support"],
            1,
            Some(3),
            PaginatorOptions {
                page_name: Some("teams"),
                ..Default::default()
            },
        )
        .unwrap();

        inertia::render(
            "Pages/Dashboard",
            props! {
                users => inertia::scroll(users),
                teams => inertia::scroll(teams),
                projects => inertia::scroll_with(move || async move { projects(cursor.as_ref()) }),
            },
        )
        .to_response(request)
        .await
    })
}

async fn invalid_cursor() -> Page {
    // 当前游标是客户端下一次访问的标识，即使本页没有前后页链接也必须可编码。
    let cursor = Cursor::new([("id", Value::Text("x".repeat(30_000)))], true).unwrap();
    let empty = CursorPaginator::new(
        Vec::<u64>::new(),
        1,
        Some(&cursor),
        PaginatorOptions::default(),
        |&item| [("id", Value::Unsigned(item))],
    )
    .unwrap();
    inertia::render(
        "Pages/Invalid",
        props! { projects => inertia::scroll(empty) },
    )
}

fn fixture() -> TestApp {
    let app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| Ok([
                ("app".into(), json!({"name":"Example","locale":"en","fallback_locale":"en","key":"a".repeat(32)})),
                ("session".into(), json!({"driver":"array"})),
            ].into()))
            .with_route_files(Routing::default().web(|router: &mut Router| {
                let middleware = inertia::middleware(Pages);
                router.get("/dashboard", dashboard).middleware(middleware.clone());
                router.get("/invalid", invalid_cursor).middleware(middleware);
                Ok(())
            }))
    }).unwrap();
    let root = app.app().base_path().join("resources/views");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("app.blade.html"),
        "<html><head>{!! $inertia_head !!}</head><body>{!! $inertia !!}</body></html>",
    )
    .unwrap();
    app
}

#[tokio::test]
async fn infinite_scroll_metadata_uses_real_native_paginator_state() {
    let fixture = fixture();
    let app = fixture.app();
    let response = MakesHttpRequests::get(app, "/dashboard").await;
    let page = response.assert_ok().assert_inertia();
    page.equals("users.data", json!(["Ada"]))
        .equals("teams.data", json!(["Engineering"]))
        .equals("projects.data", json!([7]));
    let meta = &page.page().metadata.scroll_props;
    assert_eq!(meta["users"].metadata.page_name, "users");
    assert_eq!(meta["users"].metadata.current_page, Some(json!(2)));
    assert_eq!(meta["users"].metadata.previous_page, Some(json!(1)));
    assert_eq!(meta["users"].metadata.next_page, Some(json!(3)));
    assert_eq!(meta["teams"].metadata.next_page, Some(json!(4)));
    assert_eq!(meta["projects"].metadata.current_page, Some(json!(1)));

    let cursor = page
        .prop("projects.next_cursor")
        .and_then(serde_json::Value::as_str)
        .unwrap();
    assert_eq!(meta["projects"].metadata.next_page, Some(json!(cursor)));
    let supplied = URL_SAFE.encode(br#"{"id":7,"_pointsToNextItems":true}"#);
    assert!(supplied.ends_with('='));
    let request = format!("/dashboard?projects={supplied}");
    let next = MakesHttpRequests::get(app, &request)
        .header("x-inertia", "true")
        .header("x-inertia-version", "current")
        .header("x-inertia-partial-component", "Pages/Dashboard")
        .header("x-inertia-partial-data", "projects")
        .header("x-inertia-infinite-scroll-merge-intent", "prepend")
        .await;
    let page = next.assert_ok().assert_inertia();
    page.equals("projects.data", json!([9])).missing("users");
    let meta = &page.page().metadata.scroll_props["projects"];
    assert_eq!(meta.metadata.current_page, Some(json!(supplied)));
    assert!(meta.metadata.previous_page.is_some());
    assert_eq!(page.page().metadata.prepend_props, ["projects.data"]);
}

#[tokio::test]
async fn oversized_current_cursor_surfaces_as_a_prop_failure() {
    let fixture = fixture();
    let response = MakesHttpRequests::get(fixture.app(), "/invalid").await;
    response.assert_status(500);
}
