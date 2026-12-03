#![cfg(feature = "inertia")]

use openrust::{
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    http::{HttpError, Request},
    inertia::{self, Middleware, Page, Props, props},
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

struct Pages;

impl Middleware for Pages {
    fn version(&self) -> Option<String> {
        Some("current".into())
    }

    async fn share(&self, _: &mut Request) -> Result<Props, HttpError> {
        Ok(props! { language => "en" })
    }
}

async fn dashboard() -> Page {
    inertia::render(
        "Pages/Dashboard",
        props! {
            alerts => inertia::always(5),
            expanded => inertia::optional(|| async { "details" }),
            computed => inertia::lazy(|| async { 11 }),
            cached => inertia::once(|| async { "saved" }).once_as("panel-cache"),
            items => inertia::merge(json!([{"id":1}])),
            layout => inertia::deep_merge(json!({"panels":[{"id":1}]})),
            empty => inertia::null(),
        },
    )
}

fn fixture() -> TestApp {
    let app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| Ok([
                ("app".into(), json!({"name":"Example","locale":"en","fallback_locale":"en","key":"a".repeat(32)})),
                ("session".into(), json!({"driver":"array"})),
            ].into()))
            .with_routing(Routing::default().web(|router: &mut Router| {
                let middleware = inertia::middleware(Pages);
                router.inertia("/about", "Pages/About")?.middleware(middleware.clone());
                router.get("/dashboard", dashboard)?.middleware(middleware);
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
async fn direct_page_routes_keep_method_and_named_action_metadata() {
    let fixture = fixture();
    let app = fixture.app();
    let get = MakesHttpRequests::get(app, "/about").await;
    get.assert_ok()
        .assert_inertia()
        .component("Pages/About")
        .equals("language", "en")
        .missing("items");
    app.head("/about").await.assert_ok().assert_content("");
    let route = app
        .routes()
        .iter()
        .find(|route| route.uri == "about")
        .expect("direct page registered");
    assert_eq!(route.action, "inertia Pages/About");
    assert_eq!(route.method, "GET|HEAD");
}

#[tokio::test]
async fn prop_modifiers_control_partial_data_and_protocol_metadata() {
    let fixture = fixture();
    let app = fixture.app();
    let initial = MakesHttpRequests::get(app, "/dashboard").await;
    initial
        .assert_ok()
        .assert_inertia()
        .component("Pages/Dashboard")
        .equals("alerts", 5)
        .equals("computed", 11)
        .equals("cached", "saved")
        .equals("empty", json!(null))
        .missing("expanded");

    let partial = MakesHttpRequests::get(app, "/dashboard")
        .header("x-inertia", "true")
        .header("x-inertia-version", "current")
        .header("x-inertia-partial-component", "Pages/Dashboard")
        .header("x-inertia-partial-data", "expanded,items,layout")
        .await;
    let page = partial.assert_ok().assert_inertia();
    page.equals("alerts", 5)
        .equals("expanded", "details")
        .missing("computed");
    assert_eq!(page.page().metadata.merge_props, ["items"]);
    assert_eq!(page.page().metadata.deep_merge_props, ["layout"]);

    let cached = MakesHttpRequests::get(app, "/dashboard")
        .header("x-inertia", "true")
        .header("x-inertia-version", "current")
        .header("x-inertia-except-once-props", "panel-cache")
        .await;
    let page = cached.assert_ok().assert_inertia();
    page.missing("cached");
    assert_eq!(
        page.page().metadata.once_props["panel-cache"].prop,
        "cached"
    );
}
