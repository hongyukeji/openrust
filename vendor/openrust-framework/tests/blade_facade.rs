use openrust::{
    contracts::foundation::Application as _,
    support::facades::{App, Blade, Facade, View},
    testing::TestApp,
    view::{
        ViewData, ViewValue,
        compilers::{BladeCompiler, DirectiveOutput},
    },
};
use std::{fs, sync::Arc};

#[tokio::test]
async fn serialized_view_data_is_bound_and_errors_are_deferred_until_render() {
    use openrust::{foundation::configuration::Routing, prelude::*};
    use serde::{Serialize, Serializer};

    #[derive(Serialize)]
    struct Page {
        title: String,
        users: Vec<String>,
    }
    struct Unserializable;
    impl Serialize for Unserializable {
        fn serialize<S: Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("fixture serialization failure"))
        }
    }

    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().web(|| {
            Route::get("/good", || {
                view("serialized").with_serialized_data(Page {
                    title: "Members".into(),
                    users: vec!["Ada".into()],
                })
            })?;
            Route::get("/bad", || {
                let page = view("serialized").with_serialized_data(Unserializable);
                page
            })?;
            Route::get("/shape", || view("serialized").with_serialized_data(42))?;
            Ok(())
        }))
    })
    .unwrap();
    let views = app.root().join("resources/views");
    fs::create_dir_all(&views).unwrap();
    fs::write(views.join("serialized.blade.html"), "{{ $title }}").unwrap();
    let response = app.get("/good").await.unwrap();
    response
        .assert_ok()
        .assert_content("Members")
        .assert_view_equals("users", ["Ada"]);
    app.get("/bad").await.unwrap().assert_status(500);
    app.get("/shape").await.unwrap().assert_status(500);
    app.app()
        .scope(async {
            let page = view("serialized")
                .with("title", "Empty")
                .with_serialized_data(());
            assert!(page.render().is_ok());
            let page = view("serialized").with_serialized_data(Unserializable);
            assert!(matches!(
                page.render(),
                Err(openrust::view::ViewError::RenderFailed(_))
            ));
        })
        .await;
}

#[tokio::test]
async fn prelude_data_macro_binds_native_values_in_an_http_view() {
    use openrust::{foundation::configuration::Routing, prelude::*};
    #[derive(serde::Serialize)]
    struct Profile {
        name: String,
    }
    struct Invalid;
    impl serde::Serialize for Invalid {
        fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("invalid fixture"))
        }
    }
    let mut app = TestApp::create(|builder| builder.with_routing(Routing::default().web(|| {
        Route::get("/", || {
            let users = vec!["Ada".to_owned(), "Grace".to_owned()];
            let r#type = "profile";
            let profile = Profile { name: "Ada".into() };
            let bindings = data! { users, r#type, title => "Members", "page-title" => "Page", nested => data!{ count => 2, profile => profile }, profiles => [Profile { name: "Grace".into() }], };
            assert_eq!(users.len(), 2);
            assert_eq!(profile.name, "Ada");
            assert!(data!{}.is_empty());
            view("prelude").with("title", "Previous").with_data(bindings)
        })?;
        Route::get("/bad-data", || view("prelude").with_data(data! { nested => data! { invalid => Invalid } }))?;
        Ok(())
    }))).unwrap();
    let views = app.root().join("resources/views");
    fs::create_dir_all(&views).unwrap();
    fs::write(
        views.join("prelude.blade.html"),
        "{{ $title }} {{ $type }} {{ $nested['count'] }}",
    )
    .unwrap();
    let response = app.get("/").await.unwrap();
    response.assert_ok().assert_content("Members profile 2");
    response
        .assert_view_equals("page-title", "Page")
        .assert_view_equals("users", ["Ada", "Grace"])
        .assert_view_equals(
            "nested",
            serde_json::json!({"count": 2, "profile": {"name": "Ada"}}),
        )
        .assert_view_equals("profiles", serde_json::json!([{"name": "Grace"}]));
    app.get("/bad-data").await.unwrap().assert_status(500);
    app.app()
        .scope(async {
            let bindings = data! { number => ViewValue::from(f64::NAN) };
            assert!(matches!(bindings.get("number"), Some(ViewValue::Number(_))));
            let page = view("prelude").with_data(data! { invalid => Invalid });
            assert!(matches!(
                page.render(),
                Err(openrust::view::ViewError::RenderFailed(_))
            ));
        })
        .await;
}

async fn fixture() -> TestApp {
    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    app
}
#[tokio::test]
async fn compiler_binding_and_facade_share_extensions_with_real_view_rendering() {
    let app = fixture().await;
    let views = app.app().base_path().join("resources/views");
    fs::create_dir_all(&views).unwrap();
    fs::write(
        views.join("demo.blade.html"),
        "@hello('world') @allowed(true)<b>yes</b>@endallowed",
    )
    .unwrap();
    App::set_facade_application(Some(app.app()), async {
        Blade::directive("hello", |values| {
            Ok(DirectiveOutput::Text(format!(
                "<{}>",
                values[0].as_str().unwrap()
            )))
        })
        .unwrap();
        Blade::r#if("allowed", |values| Ok(values[0] == ViewValue::Bool(true))).unwrap();
        assert!(Blade::check("allowed", &[true.into()]).unwrap());
        assert_eq!(
            View::render("demo", &ViewData::new()).unwrap(),
            "&lt;world&gt; <b>yes</b>"
        );
        assert_eq!(
            Blade::render("@hello('inline')", &ViewData::new()).unwrap(),
            "&lt;inline&gt;"
        );
        assert_eq!(
            Blade::get_custom_directives()
                .unwrap()
                .keys()
                .cloned()
                .collect::<Vec<_>>(),
            ["hello"]
        );
        assert!(Arc::ptr_eq(
            &App::make::<BladeCompiler>().await.unwrap(),
            &Blade::get_facade_root().unwrap()
        ));
        assert!(
            Blade::directive("invalid-name", |_| Ok(DirectiveOutput::Html("bad".into()))).is_err()
        );
        assert!(Blade::check("missing", &[]).is_err());
    })
    .await;
    assert!(Blade::compile_string("hello").is_err());
}
#[tokio::test]
async fn compiled_strings_reuse_native_instructions_and_capture_extension_snapshots() {
    let app = fixture().await;
    App::set_facade_application(Some(app.app()), async {
        let data: ViewData = [("name".into(), "&amp;<x>".into())].into();
        let double = Blade::compile_string("{{ $name }}").unwrap();
        assert_eq!(double.render(&data).unwrap(), "&amp;amp;&lt;x&gt;");
        Blade::without_double_encoding().unwrap();
        assert_eq!(
            Blade::render("{{ $name }}", &data).unwrap(),
            "&amp;&lt;x&gt;"
        );
        assert_eq!(double.render(&data).unwrap(), "&amp;amp;&lt;x&gt;");
        Blade::with_double_encoding().unwrap();
        assert_eq!(
            View::render_inline("{{ $name }}", &data).unwrap(),
            "&amp;amp;&lt;x&gt;"
        );
        struct Label(String);
        Blade::stringable(|value: &Label| Ok(value.0.clone())).unwrap();
        assert_eq!(
            Blade::apply_echo_handler(&Label("native".into())).unwrap(),
            "native"
        );
        assert!(Blade::apply_echo_handler(&17_i32).is_err());
        assert_eq!(Blade::strip_parentheses("(a + (b))"), b"a + (b)");
        assert_eq!(Blade::strip_parentheses("a"), b"a");
    })
    .await;
}
#[tokio::test]
async fn compile_uses_selected_path_and_publishes_artifacts_consumed_by_the_factory() {
    let app = fixture().await;
    let views = app.app().base_path().join("resources/views");
    fs::create_dir_all(&views).unwrap();
    let path = views.join("demo.blade.html");
    fs::write(&path, "one {{ $name }}").unwrap();
    App::set_facade_application(Some(app.app()), async {
        assert!(Blade::get_path().unwrap().is_none());
        assert!(Blade::compile(None).is_err());
        assert!(Blade::is_expired(&path).unwrap());
        Blade::set_path(&path).unwrap();
        Blade::compile(None).unwrap();
        assert_eq!(Blade::get_path().unwrap().as_deref(), Some(path.as_path()));
        assert!(!Blade::is_expired(&path).unwrap());
        assert!(Blade::get_compiled_path(&path).unwrap().is_file());
        let data: ViewData = [("name".into(), "A".into())].into();
        assert_eq!(View::render("demo", &data).unwrap(), "one A");
        fs::write(&path, "two {{ $name }}").unwrap();
        assert!(Blade::is_expired(&path).unwrap());
        Blade::compile(Some(&path)).unwrap();
        assert_eq!(View::render("demo", &data).unwrap(), "two A");
        assert!(Blade::compile(Some(&views.join("missing"))).is_err());
    })
    .await;
}
#[tokio::test]
async fn compiler_directives_do_not_leak_between_applications() {
    let first = fixture().await;
    let second = fixture().await;
    App::set_facade_application(Some(first.app()), async {
        Blade::directive("owner", |_| Ok(DirectiveOutput::Html("first".into()))).unwrap();
        App::set_facade_application(Some(second.app()), async {
            assert!(Blade::get_custom_directives().unwrap().is_empty());
            Blade::directive("owner", |_| Ok(DirectiveOutput::Html("second".into()))).unwrap();
            assert_eq!(
                View::render_inline("@owner", &ViewData::new()).unwrap(),
                "second"
            );
        })
        .await;
        assert_eq!(Blade::render("@owner", &ViewData::new()).unwrap(), "first");
    })
    .await;
}

#[test]
fn strip_parentheses_keeps_the_pinned_byte_contract_for_malformed_input() {
    assert_eq!(Blade::strip_parentheses("(abc"), b"ab");
    assert_eq!(Blade::strip_parentheses("("), b"");
    assert_eq!(Blade::strip_parentheses("(中"), vec![0xe4, 0xb8]);
}
