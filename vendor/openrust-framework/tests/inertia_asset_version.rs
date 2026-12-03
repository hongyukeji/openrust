#![cfg(feature = "inertia")]

use std::{
    fs,
    path::Path,
    time::{Duration, UNIX_EPOCH},
};

use openrust::{
    foundation::configuration::Routing,
    http::HttpError,
    inertia::{self, Page, RootPage},
    routing::Router,
    support::{
        HtmlString,
        facades::{Facade as _, View},
    },
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;

struct Pages;
impl inertia::Middleware for Pages {}

struct Alternate;
impl inertia::Middleware for Alternate {
    fn root_view(&self, root: &RootPage<'_>) -> Result<HtmlString, HttpError> {
        assert_eq!(root.page().component, "Pages/Alternate");
        assert!(!root.ssr());
        assert_eq!(root.view_data()["theme"], "contrast");
        Ok(HtmlString::new(
            View::get_facade_root()?.render_view(
                root.view("layouts.alternate")
                    .with("mount", root.body().to_string())
                    .with("header", root.head().to_string()),
            )?,
        ))
    }
}

fn page() -> Page {
    inertia::render("Pages/Assets", ())
}

fn fixture<const DEBUG: bool>() -> TestApp {
    let fixture = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"debug":DEBUG,"locale":"en","key":"a".repeat(32)}),
                    ),
                    ("session".into(), json!({"driver":"array"})),
                ]
                .into())
            })
            .with_routing(Routing::default().web(|router: &mut Router| {
                router
                    .get("/assets", page)?
                    .middleware(inertia::middleware(Pages));
                router
                    .get("/alternate", || {
                        inertia::render("Pages/Alternate", ()).with_view_data("theme", "contrast")
                    })?
                    .middleware(inertia::middleware(Alternate));
                Ok(())
            }))
    })
    .unwrap();
    let root = fixture.root().join("resources/views");
    fs::create_dir_all(&root).unwrap();
    fs::write(
        root.join("app.blade.html"),
        "<html><head>@vite('src/main.js')</head><body>{!! $inertia !!}</body></html>",
    )
    .unwrap();
    let layouts = root.join("layouts");
    fs::create_dir_all(&layouts).unwrap();
    fs::write(
        layouts.join("alternate.blade.html"),
        "<html><head>{!! $header !!}</head><body><main>{{ $theme }}</main>{!! $mount !!}</body></html>",
    )
    .unwrap();
    fixture
}

#[tokio::test]
async fn custom_root_can_consume_page_data_without_exposing_it_as_props() {
    let fixture = fixture::<false>();
    let initial = MakesHttpRequests::get(fixture.app(), "/alternate").await;
    initial.assert_ok().assert_see_html("<main>contrast</main>");
    initial
        .assert_inertia()
        .component("Pages/Alternate")
        .missing("theme");
    MakesHttpRequests::get(fixture.app(), "/alternate")
        .header("x-inertia", "true")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Pages/Alternate")
        .missing("theme");
}

fn write_manifest(path: &Path, asset: &str, timestamp: u64) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        path,
        json!({"src/main.js":{"file":asset,"isEntry":true}}).to_string(),
    )
    .unwrap();
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(timestamp))
        .unwrap();
}

#[tokio::test]
async fn production_keeps_manifest_version_with_the_rendered_tags() {
    let fixture = fixture::<false>();
    let path = fixture.root().join("public/build/manifest.json");
    write_manifest(&path, "first.js", 10);
    let first = MakesHttpRequests::get(fixture.app(), "/assets").await;
    first.assert_ok().assert_see_html("/build/first.js");
    let version = first.assert_inertia().page().version.clone();
    assert!(!version.is_empty());

    write_manifest(&path, "second.js", 20);
    MakesHttpRequests::get(fixture.app(), "/assets")
        .header("x-inertia", "true")
        .header("x-inertia-version", &version)
        .await
        .assert_ok()
        .assert_inertia()
        .version(&version);
    MakesHttpRequests::get(fixture.app(), "/assets")
        .await
        .assert_ok()
        .assert_see_html("/build/first.js")
        .assert_inertia()
        .version(&version);
}

#[tokio::test]
async fn debug_reloads_the_native_manifest_and_invalidates_the_old_asset_version() {
    let fixture = fixture::<true>();
    let root = fixture.root().join("public/build");
    write_manifest(&root.join("manifest.json"), "plugin.js", 10);
    let native = root.join(".vite/manifest.json");
    write_manifest(&native, "first.js", 10);
    let first = MakesHttpRequests::get(fixture.app(), "/assets").await;
    first.assert_ok().assert_see_html("/build/first.js");
    let version = first.assert_inertia().page().version.clone();
    assert!(!version.is_empty());

    write_manifest(&native, "second.js", 20);
    MakesHttpRequests::get(fixture.app(), "/assets")
        .header("x-inertia", "true")
        .header("x-inertia-version", &version)
        .await
        .assert_status(409)
        .assert_header_present("x-inertia-location");

    let next = MakesHttpRequests::get(fixture.app(), "/assets").await;
    next.assert_ok().assert_see_html("/build/second.js");
    assert_ne!(next.assert_inertia().page().version, version);
}
