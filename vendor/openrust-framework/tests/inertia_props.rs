#![cfg(feature = "inertia")]

use std::time::{Duration, UNIX_EPOCH};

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

    async fn share(&self, _: &Request) -> Result<Props, HttpError> {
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

async fn delivery() -> Result<Page, HttpError> {
    inertia::share("tenant", "Example")?;
    Ok(inertia::render(
        "Pages/Delivery",
        props! {
            records => inertia::merge(json!({"data":[{"id":1,"title":"Arrival"}],"recent":[2]}))
                .append_at("data")
                .prepend_at("recent")
                .match_on("data.id"),
            memo => inertia::once(|| async { "fresh" })
                .once_as("delivery")
                .until(Duration::from_secs(180))
                .fresh_if(true),
            totals => inertia::defer(|| async { 47 }).group("summary"),
            tasks => inertia::defer(|| async { 2 }).group("sidebar"),
        },
    )
    .flash("ready", true)
    .clear_history()
    .encrypt_history(true))
}

fn fixture() -> TestApp {
    let app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| Ok([
                ("app".into(), json!({"name":"Example","locale":"en","fallback_locale":"en","key":"a".repeat(32)})),
                ("session".into(), json!({"driver":"array"})),
            ].into()))
            .with_middleware(|middleware, _| {
                middleware.web(|web| { web.append(inertia::middleware(Pages)); });
            })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                router.inertia("/about", "Pages/About")?;
                router.get("/dashboard", dashboard);
                router.get("/delivery", delivery);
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
async fn page_assertions_and_group_reloads_dispatch_through_the_application() {
    let fixture = fixture();
    let response = MakesHttpRequests::get(fixture.app(), "/delivery")
        .header("x-inertia", "true")
        .header("x-inertia-version", "current")
        .header("x-inertia-except-once-props", "delivery")
        .await;
    let page = response.assert_ok().assert_inertia();
    page.component("Pages/Delivery")
        .version("current")
        .equals("tenant", "Example")
        .equals("memo", "fresh")
        .has_any(&["records", "totals"])
        .scope("records", |records| {
            records
                .has_count_in("data", 1..=2)
                .contains("recent", 2)
                .each("data", |row| row.satisfies("id", |id: u64| id > 0).etc())
                .etc()
        })
        .first("records.data", |row| row.equals("title", "Arrival").etc())
        .deferred("summary", &["totals"])
        .deferred("sidebar", &["tasks"])
        .flash("ready", true)
        .has_flash("ready")
        .missing_flash("other");
    let data = page.page();
    assert!(data.clear_history && data.encrypt_history);
    let expiry = data.metadata.once_props["delivery"].expires_at.unwrap();
    assert!(UNIX_EPOCH + Duration::from_millis(expiry) > std::time::SystemTime::now());
    assert_eq!(data.metadata.merge_props, ["records.data"]);
    assert_eq!(data.metadata.prepend_props, ["records.recent"]);
    assert_eq!(data.metadata.match_props_on, ["records.data.id"]);

    let deferred = page.load_deferred_groups(&["sidebar"]).await;
    deferred
        .equals("tasks", 2)
        .missing("totals")
        .missing("records");
    let partial = page.reload_only(&["records"]).await;
    partial.has("records").missing("memo");
    assert_eq!(partial.page().metadata.match_props_on, ["records.data.id"]);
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
        .find(|route| route.uri == "/about")
        .expect("direct page registered");
    assert_eq!(route.handler, "inertia Pages/About");
    assert_eq!(route.methods, ["GET", "HEAD"]);
}

struct GroupMarker(&'static str);

impl openrust::contracts::http::Middleware for GroupMarker {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: openrust::http::BorrowedNext<'a>,
    ) -> openrust::http::HttpFuture<'a, Result<openrust::http::Response, HttpError>> {
        Box::pin(async move {
            let session = request.session().is_ok();
            Ok(next.run(request).await.header(
                self.0.parse().unwrap(),
                if session { "session" } else { "no-session" }
                    .parse()
                    .unwrap(),
            ))
        })
    }
}

#[tokio::test]
async fn configured_groups_keep_the_default_stack_and_are_isolated() {
    let mut fixture = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"name":"Example","locale":"en","key":"a".repeat(32)}),
                    ),
                    ("session".into(), json!({"driver":"array"})),
                ]
                .into())
            })
            .with_middleware(|middleware, _| {
                middleware.web(|web| {
                    web.prepend(GroupMarker("x-web-before"))
                        .append(GroupMarker("x-web-after"));
                });
                middleware.api(|api| {
                    api.append(GroupMarker("x-api"));
                });
            })
            .with_route_files(
                Routing::default()
                    .web(|router: &mut Router| {
                        router.get("/probe", || "web");
                        Ok(())
                    })
                    .api(|router: &mut Router| {
                        router.get("/probe", || "api");
                        Ok(())
                    }),
            )
    })
    .unwrap();
    let web = fixture.get("/probe").await.unwrap();
    web.assert_ok()
        .assert_header("x-web-before", "no-session")
        .assert_header("x-web-after", "session");
    let api = fixture.get("/api/probe").await.unwrap();
    api.assert_ok()
        .assert_header("x-api", "no-session")
        .assert_header_missing("x-web-after");
}

#[tokio::test]
async fn configured_group_edits_follow_call_order_and_middleware_identity() {
    let mut fixture = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"name":"Example","locale":"en","key":"a".repeat(32)}),
                    ),
                    ("session".into(), json!({"driver":"array"})),
                ]
                .into())
            })
            .with_middleware(|middleware, _| {
                middleware.alias("marker", std::sync::Arc::new(GroupMarker("x-alias")));
                middleware.web(|group| {
                    assert!(group.contains::<openrust::routing::middleware::SubstituteBindings>());
                    assert!(!group.contains::<GroupMarker>());
                    group
                        .prepend(GroupMarker("x-old-first"))
                        .append(GroupMarker("x-old-last"))
                        .replace(GroupMarker("x-replaced"));
                    assert!(group.contains::<GroupMarker>());
                    assert_eq!(
                        group.names().next(),
                        Some(std::any::type_name::<GroupMarker>())
                    );
                });
                middleware.api(|group| {
                    group
                        .append("marker")
                        .append(GroupMarker("x-removed"))
                        .remove::<GroupMarker>();
                    assert!(!group.contains::<GroupMarker>());
                    group
                        .replace(GroupMarker("x-absent"))
                        .append(GroupMarker("x-added"));
                    assert_eq!(
                        group.names().last(),
                        Some(std::any::type_name::<GroupMarker>())
                    );
                });
            })
            .with_route_files(
                Routing::default()
                    .web(|router: &mut Router| {
                        router.get("/probe", || "web");
                        Ok(())
                    })
                    .api(|router: &mut Router| {
                        router.get("/probe", || "api");
                        Ok(())
                    }),
            )
    })
    .unwrap();

    fixture
        .get("/probe")
        .await
        .unwrap()
        .assert_ok()
        .assert_header("x-replaced", "no-session")
        .assert_header_missing("x-old-first")
        .assert_header_missing("x-old-last");
    fixture
        .get("/api/probe")
        .await
        .unwrap()
        .assert_ok()
        .assert_header("x-added", "no-session")
        .assert_header_missing("x-alias")
        .assert_header_missing("x-removed")
        .assert_header_missing("x-absent");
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
