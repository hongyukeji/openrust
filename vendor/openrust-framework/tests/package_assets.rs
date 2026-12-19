use std::{fs, path::Path, sync::Arc, time::Duration};

use openrust::{
    contracts::http::Kernel as _,
    embed::Embedded,
    foundation::{Application, configuration::Routing, http::Kernel},
    prelude::*,
    url::vendor_asset,
    view::{Engine, Format, Html, Template, TemplateError},
};
use serde_json::{Value, json};
use tokio::{net::TcpListener, task::JoinHandle};

const BASE: Embedded = openrust::embed!("tests/fixtures/package_assets/base");
const REPLACEMENT: Embedded = openrust::embed!("tests/fixtures/package_assets/replacement");
const REPORTS: Embedded = openrust::embed!("tests/fixtures/view_engines");
const CSS: &str = "body { color: navy; }\n";
const UPDATED_CSS: &str = "body { color: teal; }\n";

struct TextEngine(&'static str);

impl Engine for TextEngine {
    fn render(&self, template: &Template<'_>) -> openrust::Result<Html> {
        if template.block().is_some() {
            return Err(openrust::abort_with(500, "此引擎不支持模板块"));
        }
        let label = template.data()["label"].as_str().unwrap().to_owned();
        let source = template.source()?.replace("{label}", &label);
        Ok(Html::raw(format!(
            "{} {} {}",
            self.0,
            template.extension(),
            source
        )))
    }
}

struct ContextEngine;

struct LateViewService;
struct LateViewProvider;

impl openrust::support::ServiceProvider for LateViewProvider {
    fn is_deferred(&self) -> bool {
        true
    }

    fn provides(&self) -> Vec<openrust::container::ServiceKey> {
        vec![openrust::container::ServiceKey::typed::<LateViewService>()]
    }

    fn register<'a>(
        &'a mut self,
        app: &'a Application,
    ) -> openrust::http::HttpFuture<'a, openrust::support::ProviderResult> {
        use openrust::contracts::{container::Container as _, foundation::Application as _};

        Box::pin(async move {
            app.register_services(|registrar| {
                let views = registrar.views();
                views
                    .namespace("reports", "resources/package")
                    .share("label", "package")
                    .share("late_label", "loaded")
                    .engine("note", TextEngine("package"))
                    .engine("late", TextEngine("late"));
                #[cfg(feature = "minijinja")]
                views.minijinja(|environment| {
                    environment.add_global("winner", "package");
                    environment.add_global("late_global", "loaded");
                });
            })
            .await?;
            app.container().instance(Arc::new(LateViewService))?;
            Ok(())
        })
    }
}

#[tokio::test]
async fn deferred_view_provider_preserves_application_precedence_and_refreshes_jinja() {
    use openrust::{contracts::foundation::Application as _, support::facades::App};

    let mut app = openrust::testing::TestApp::create(|builder| {
        builder
            .with_providers(vec![Box::new(LateViewProvider)])
            .with_views(|views, _| {
                views
                    .namespace("reports", "resources/application")
                    .share("label", "application")
                    .engine("note", TextEngine("application"));
                #[cfg(feature = "minijinja")]
                views.minijinja(|environment| environment.add_global("winner", "application"));
            })
            .with_route_files(Routing::default().routes(|router: &mut Router| {
                router.get("/report", || view("reports::report", ()));
                router.get("/late", || async {
                    App::get_instance()?.make::<LateViewService>().await?;
                    Ok::<_, HttpError>(view("reports::report", ()))
                });
                router.get("/explicit-late", || view("reports::report.late", ()));
                router.get("/jinja-cache", || view("cache", ()));
                Ok(())
            }))
    })
    .unwrap();
    let root = app.app().base_path();
    for (path, contents) in [
        ("resources/application/report.note", "overrides {label}"),
        ("resources/application/report.late", "new {label}"),
        ("resources/package/report.note", "package {label}"),
        (
            "resources/views/cache.html",
            r#"{{ winner }}|{{ late_global|default("-") }}|{{ late_label|default("-") }}"#,
        ),
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
    app.get("/report")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("application note overrides application");
    if cfg!(feature = "minijinja") {
        app.get("/jinja-cache")
            .await
            .unwrap()
            .assert_ok()
            .assert_content("application|-|-");
    }
    app.get("/late")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("application note overrides application");
    app.get("/explicit-late")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("late late new application");
    if cfg!(feature = "minijinja") {
        app.get("/jinja-cache")
            .await
            .unwrap()
            .assert_ok()
            .assert_content("application|loaded|loaded");
    }
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn minijinja_caches_templates_per_application_and_keeps_request_data_scoped() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use openrust::{
        contracts::{foundation::Application as _, session::Session as _},
        support::facades::Route,
        view::MiniJinja,
    };

    let engine = Arc::new(MiniJinja::new());
    for (debug, label) in [(false, "first"), (false, "second"), (true, "debug")] {
        let configured = Arc::new(AtomicUsize::new(0));
        let mut app =
            openrust::testing::TestApp::create(|builder| {
                let configured = Arc::clone(&configured);
                let engine = Arc::clone(&engine);
                builder
                    .registered(move |app| {
                        let config = app.config()?;
                        config.set("app.debug", debug.into())?;
                        config.set("app.key", "c".repeat(32).into())?;
                        config.set("session.driver", "array".into())?;
                        Ok(())
                    })
                    .with_views(move |views, _| {
                        views.engine("page", engine).minijinja(move |environment| {
                            configured.fetch_add(1, Ordering::SeqCst);
                            environment.add_global("application_label", label);
                        });
                    })
                    .with_route_files(Routing::default().web(|| {
                        Route::get("/cached/{value}", |mut request: Request| async move {
                            let value = request.route("value").unwrap().to_owned();
                            request.session_mut()?.put("value", json!(value))?;
                            Ok::<_, HttpError>(view("cache", ()).with_input_map(
                                [("value".into(), json!(value))].into_iter().collect(),
                            ))
                        })?;
                        Ok(())
                    }))
            })
            .unwrap();
        let directory = app.app().base_path().join("resources/views");
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("cache.page"), r#"{{ application_label }}|{% include "partial" %}|{{ session("value") }}|{{ old("value") }}"#).unwrap();
        let partial = directory.join("partial.page");
        fs::write(&partial, "original").unwrap();
        app.get("/cached/alpha")
            .await
            .unwrap()
            .assert_ok()
            .assert_content(format!("{label}|original|alpha|alpha"));
        fs::write(&partial, "updated").unwrap();
        let expected = if debug { "updated" } else { "original" };
        app.get("/cached/beta")
            .await
            .unwrap()
            .assert_ok()
            .assert_content(format!("{label}|{expected}|beta|beta"));
        assert_eq!(configured.load(Ordering::SeqCst), if debug { 2 } else { 1 });
    }
}

#[test]
fn native_attributes_and_javascript_are_safe_in_quoted_markup() {
    use openrust::view::{Attributes, js};
    let mut attributes = Attributes::new();
    attributes.insert("hidden", true).unwrap();
    attributes.insert("data-label", "a<&\"").unwrap();
    assert!(attributes.insert("x other", "invalid").is_err());
    assert_eq!(
        attributes.to_string(),
        r#"hidden data-label="a&lt;&amp;&quot;""#
    );
    let script = js(["</script>", "\"", "${value}", "`"]).unwrap();
    assert_eq!(
        script.as_str(),
        r#"JSON.parse(`[\u0022\u003C/script\u003E\u0022,\u0022\\\u0022\u0022,\u0022\u0024{value}\u0022,\u0022\u0060\u0022]`)"#
    );
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn minijinja_date_javascript_and_attribute_helpers_render_over_http() {
    use openrust::contracts::foundation::Application as _;

    let mut app = openrust::testing::TestApp::create(|builder| {
        builder.with_route_files(Routing::default().routes(|router: &mut Router| {
            router.get("/formatted", || {
                view("formatted", ())
                    .with("unsafe_text", "a\" b<&")
                    .with("script_data", "</script>")
            });
            router.get("/bad-timezone", || view("bad-timezone", ()));
            router.get("/bad-attribute", || view("bad-attribute", ()));
            Ok(())
        }))
    })
    .unwrap();
    let path = app.app().base_path().join("resources/views");
    fs::create_dir_all(&path).unwrap();
    for (name, contents) in [
        (
            "formatted.html",
            concat!(
                r#"{{ "2026-10-05T14:30:00Z"|date("%H:%M", tz="America/Chicago") }}|"#,
                r#"{{ 0|date }}|{{ none|date }}|{{ "2026-10-05"|for_humans }}|{{ "2026-10-05T14:26:00Z"|compact_for_humans }}|"#,
                r#"{% set attrs = attributes({"id": "owned", "class": "btn small", "hidden": true}) %}"#,
                r#"<a {{ attrs.merge(id="fallback", class=["btn", {"primary": true, "unused": false}]).except("hidden")|e }}>|"#,
                r#"{{ attrs.only(["id"]) }}|{{ attrs.get("id") }}|{{ attrs.has("hidden") }}|"#,
                r#"{{ attributes({"data-label": unsafe_text, "data-safe": unsafe_text|safe}) }}|{{ unsafe_text|e }}|"#,
                r#"<script>{{ script_data|js }}</script>"#,
            ),
        ),
        ("bad-timezone.html", r#"{{ 0|date(tz="bogus/nope") }}"#),
        (
            "bad-attribute.html",
            r#"{{ attributes({"x other": true}) }}"#,
        ),
    ] {
        fs::write(path.join(name), contents).unwrap();
    }
    app.boot().await.unwrap();
    app.travel_to(openrust::support::Date::from_utc(
        "2026-10-05T14:30:00Z".parse().unwrap(),
        openrust::support::DateTimezone::UTC,
    ));
    let html = app.get("/formatted").await.unwrap().assert_ok().text();
    for expected in [
        "09:30|January 1, 1970||today|4m ago|",
        r#"<a id="owned" class="btn primary small">|id="owned"|owned|true|"#,
        r#"data-label="a&quot; b&lt;&amp;" data-safe="a&quot; b<&"|a&quot; b&lt;&amp;|"#,
        r#"<script>JSON.parse(`\u0022\u003C/script\u003E\u0022`)</script>"#,
    ] {
        assert!(html.contains(expected), "{expected}: {html}");
    }
    for path in ["/bad-timezone", "/bad-attribute"] {
        app.get(path)
            .await
            .unwrap()
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    }
}

#[cfg(feature = "minijinja")]
#[tokio::test]
async fn minijinja_helpers_use_the_http_and_mail_template_contexts() {
    use openrust::{
        contracts::{foundation::Application as _, session::Session as _},
        mail::Mailable as _,
        support::facades::{Route, Vite},
        testing::MakesHttpRequests,
    };

    let mut app = openrust::testing::TestApp::create(|builder| {
        builder
            .registered(|app| {
                let config = app.config()?;
                config.set("app.key", "j".repeat(32).into())?;
                config.set("app.debug", true.into())?;
                config.set("app.name", "Context sample".into())?;
                config.set("session.driver", "array".into())?;
                Ok(())
            })
            .with_route_files(
                Routing::default()
                    .assets("theme", BASE)
                    .web(|| {
                        Route::get("/jinja-form", |mut request: Request| async move {
                            let session = request.session_mut()?;
                            session.put("notice", json!("<session>"))?;
                            session.flash_input(json!({
                                "profile": {"town": "flash"},
                                "profile.town": "flat",
                                "name": "flash name"
                            }))?;
                            Ok::<_, HttpError>(
                                view("form", ())
                                    .with_html("banner", Html::raw("<b>trusted</b>"))
                                    .with_input_map(
                                        [
                                            ("name".into(), json!("explicit name")),
                                            ("profile.town".into(), json!("flat override")),
                                            ("items".into(), json!([{"code": "nested"}])),
                                        ]
                                        .into_iter()
                                        .collect(),
                                    ),
                            )
                        })?;
                        Ok(())
                    })
                    .routes(|router: &mut Router| {
                        router.get("/jinja-no-session", || view("form", ()));
                        router.get("/jinja-errors", || view("errors-empty", ()));
                        router.get("/jinja-block", || view("blocks", ()).fragment("summary"));
                        router.get("/jinja-mail-text", || async {
                            ContextMail::Plain.to_response().await
                        });
                        router.get("/jinja-mail-html", || async {
                            ContextMail::Html.to_response().await
                        });
                        router.get("/jinja-assets", || {
                            Vite::use_csp_nonce(Some("template-nonce")).unwrap();
                            view("assets", ())
                        });
                        Ok(())
                    }),
            )
    })
    .unwrap();

    let root = app.app().base_path();
    let directory = root.join("resources/views");
    fs::create_dir_all(&directory).unwrap();
    fs::create_dir_all(root.join("public")).unwrap();
    fs::write(root.join("public/hot"), "http://localhost:5173").unwrap();
    for (name, source) in [
        (
            "errors-empty.html",
            r#"{% for message in form_errors.login.email %}unexpected{% endfor %}{% if errors or form_errors.login %}unexpected{% endif %}{{ errors.email|length }}:{{ form_errors|length }}"#,
        ),
        (
            "form.html",
            r#"{{ csrf_field() }}{{ csrf_token() }}|{{ session("notice") }}|{{ old("name") }}|{{ old("profile.town") }}|{{ old("items.0.code") }}|{{ old("missing", "fallback") }}|{{ error("email") }}|{{ error("name", form="login") }}|{{ banner }}|{{ form_errors.login.missing|length }}:{{ form_errors.login|length }}:{% for field in errors %}{{ field }}{% endfor %}"#,
        ),
        (
            "blocks.html",
            r#"before{% block summary %}only this{% endblock %}after"#,
        ),
        ("probe.html", r#"{{ "<mail>" }}"#),
        (
            "assets.html",
            r#"{{ app_name }}|{{ url("/there") }}|{{ vendor_asset("theme", "css/site.css") }}|{{ vite(["resources/js/app.js"]) }}|{{ vite_react_refresh() }}|{{ csp_nonce() }}|{{ head() }}"#,
        ),
    ] {
        fs::write(directory.join(name), source).unwrap();
    }
    let mut errors = openrust::support::ViewErrorBag::new();
    let mut primary = openrust::support::MessageBag::default();
    primary.add("email", "<invalid email>");
    let mut login = openrust::support::MessageBag::default();
    login.add("name", "login error");
    errors.put("default", primary).put("login", login);
    app.boot().await.unwrap();
    let body = MakesHttpRequests::get(app.app(), "/jinja-form")
        .with_session(json!({"errors": errors}))
        .await
        .assert_ok()
        .text();
    let (field, values) = body.split_once('>').unwrap();
    let (token, messages) = values.split_once('|').unwrap();
    assert!(!token.is_empty());
    assert!(field.contains(&format!("name=\"_token\" value=\"{token}\"")));
    assert_eq!(
        messages,
        "&lt;session&gt;|explicit name|flash|nested|fallback|&lt;invalid email&gt;|login error|<b>trusted</b>|0:1:email"
    );
    app.get("/jinja-errors")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("0:0");
    app.get("/jinja-no-session")
        .await
        .unwrap()
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    app.get("/jinja-block")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("only this");
    app.get("/jinja-mail-text")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("<mail>");
    app.get("/jinja-mail-html")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("&lt;mail&gt;");
    let assets = app.get("/jinja-assets").await.unwrap().assert_ok().text();
    for expected in [
        "Context sample",
        "/there",
        "/vendor/theme/css/site.css",
        "http://localhost:5173/resources/js/app.js",
        "@react-refresh",
        "template-nonce",
    ] {
        assert!(assets.contains(expected), "{expected}: {assets}");
    }
}

impl Engine for ContextEngine {
    fn render(&self, template: &Template<'_>) -> openrust::Result<Html> {
        let data = template.data();
        if data.contains_key("broken") {
            return Err(TemplateError::new("模板引擎的诊断", "embedded/probe.ctx")
                .line(2)
                .contents("first line\n<problem>")
                .into());
        }
        match template.format() {
            Format::PlainText => {
                assert!(template.is_plain_text());
                assert!(template.session().is_none());
                return Ok(Html::raw("plain mail body"));
            }
            Format::TextVersion => {
                assert!(!template.is_plain_text());
                return Ok(Html::raw("generated markdown text"));
            }
            Format::Html => {}
        }
        if data.contains_key("mail") {
            assert!(template.session().is_none());
            return Ok(Html::raw("<b>HTML mail body</b>"));
        }
        assert_eq!(template.config().get("app.locale"), Some(json!("en")));
        let layers = template.data_layers();
        assert_eq!(layers.shared["label"], "global");
        if let Some(session) = template.session() {
            assert_eq!(session.get("status"), Some(&json!("Saved")));
            assert_eq!(layers.request["errors"]["email"], json!(["Invalid"]));
            assert_eq!(
                layers.request["form_errors"]["login"]["name"],
                json!(["Required"])
            );
            assert_eq!(layers.request["label"], "request");
            assert_eq!(layers.view["label"], "view");
            assert_eq!(data["label"], "view");
            assert_eq!(layers.markup[0].0, "mark");
            assert_eq!(data["mark"], "<b>safe</b>");
            assert_eq!(template.old_input().unwrap()["name"], "prior");
            return Ok(Html::raw("request layers and session"));
        }
        assert!(!layers.request.contains_key("label"));
        assert!(template.old_input().is_none());
        Ok(Html::raw("sessionless and isolated"))
    }
}

enum ContextMail {
    Plain,
    Html,
    Markdown,
}

impl openrust::mail::Mailable for ContextMail {
    fn envelope(&self) -> openrust::mail::MailResult<openrust::mail::mailables::Envelope> {
        unreachable!("预览不发送邮件")
    }

    fn content(&self) -> openrust::mail::MailResult<openrust::mail::mailables::Content> {
        let mut content = openrust::mail::mailables::Content::default();
        match self {
            Self::Plain => content.text_view = Some("probe".into()),
            Self::Html => content.view = Some("probe".into()),
            Self::Markdown => content.markdown = Some("probe".into()),
        }
        content.with.insert("mail".into(), true.into());
        Ok(content)
    }
}

#[tokio::test]
async fn old_input_paths_follow_the_session_api_used_by_each_template() {
    use openrust::{
        contracts::foundation::Application as _,
        session::Session,
        support::facades::Session as SessionFacade,
        testing::{MakesHttpRequests, TestApp},
    };
    let mut fixture = TestApp::create(|builder| {
        builder
            .registered(|app| {
                app.config()?.set("app.key", "x".repeat(32).into())?;
                app.config()?.set("session.driver", "array".into())?;
                Ok(())
            })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                router.post("/submit", || async {
                    SessionFacade::flash_input(json!({
                        "profile":{"town":"nested"}, "profile.town":"flat",
                        "items":[{"code":"first"},{"code":"second"}], "only.flat":"literal"
                    }))?;
                    Ok::<_, HttpError>("saved")
                });
                for name in ["old-blade", "old-jinja"] {
                    router.get(&format!("/{name}"), move |session: Session| async move {
                        assert_eq!(
                            session.old::<String>("profile.town").as_deref(),
                            Some("nested")
                        );
                        assert_eq!(
                            session
                                .try_old::<String>("items.1.code")
                                .unwrap()
                                .as_deref(),
                            Some("second")
                        );
                        assert!(session.old::<String>("only.flat").is_none());
                        assert!(session.old::<String>("items.2.code").is_none());
                        assert_eq!(
                            SessionFacade::get_old_input(Some("profile.town")).unwrap(),
                            Some(json!("flat"))
                        );
                        view(name, ())
                    });
                }
                Ok(())
            }))
    })
    .unwrap();
    let directory = fixture.root().join("resources/views");
    fs::create_dir_all(&directory).unwrap();
    let source =
        r#"{{ old("profile.town") }}|{{ old("items.1.code") }}|{{ old("only.flat", "missing") }}"#;
    fs::write(directory.join("old-blade.blade.html"), source).unwrap();
    fs::write(directory.join("old-jinja.html"), source).unwrap();
    fixture.boot().await.unwrap();
    let app = fixture.app();
    for (path, expected) in [
        ("/old-blade", "flat|second|literal"),
        #[cfg(feature = "minijinja")]
        ("/old-jinja", "nested|second|missing"),
    ] {
        let saved = MakesHttpRequests::post(app, "/submit").await;
        saved.assert_ok();
        MakesHttpRequests::get(app, path)
            .with_cookies_from(&saved)
            .await
            .assert_ok()
            .assert_content(expected);
    }
}

#[tokio::test]
async fn csrf_helpers_and_templates_use_only_the_current_session() {
    use openrust::session::{Session, csrf_field, csrf_token};
    use openrust::support::facades::{App, Facade as _};
    const EXPECTED: &str = r#"<input type="hidden" name="_token" value="&quot;&lt;&amp;&gt;&#039;" autocomplete="off">"#;
    let mut app = openrust::testing::TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"key":"t".repeat(32),"locale":"en"})),
                    ("session".into(), json!({"driver":"array"})),
                ]
                .into())
            })
            .with_route_files(
                Routing::default()
                    .web(|router: &mut Router| {
                        for template in ["blade-token", "jinja-token"] {
                            router.get(
                                &format!("/{template}"),
                                move |session: Session| async move {
                                    session.put("_token", "\"<&>'");
                                    assert_eq!(csrf_token().unwrap(), "\"<&>'");
                                    let other =
                                        openrust::testing::TestApp::create(|builder| builder)
                                            .unwrap();
                                    App::set_facade_application(Some(other.app()), async {
                                        assert!(csrf_token().is_err());
                                        assert!(csrf_field().is_err());
                                    })
                                    .await;
                                    assert_eq!(csrf_field().unwrap().as_str(), EXPECTED);
                                    view(template, ())
                                },
                            );
                        }
                        Ok(())
                    })
                    .api(|router: &mut Router| {
                        router.get("/no-session", || {
                            assert!(csrf_token().is_err());
                            assert!(csrf_field().is_err());
                            "unavailable"
                        });
                        Ok(())
                    }),
            )
    })
    .unwrap();
    let directory = app.root().join("resources/views");
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("blade-token.blade.html"), "@csrf").unwrap();
    fs::write(directory.join("jinja-token.html"), "{{ csrf_field() }}").unwrap();
    app.get("/blade-token")
        .await
        .unwrap()
        .assert_ok()
        .assert_content(EXPECTED);
    #[cfg(feature = "minijinja")]
    app.get("/jinja-token")
        .await
        .unwrap()
        .assert_ok()
        .assert_content(EXPECTED);
    app.get("/api/no-session")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("unavailable");
    assert!(csrf_token().is_err());
}

#[tokio::test]
async fn view_input_is_filtered_at_capture_time_without_consuming_the_body() {
    struct Snapshot;
    impl Engine for Snapshot {
        fn render(&self, template: &Template<'_>) -> openrust::Result<Html> {
            let input = template.old_input().unwrap();
            if template.data()["loaded"] == true {
                assert_eq!(
                    json!(input),
                    json!({"name":"body","users":[{"id":1}],"page":"2"})
                );
            } else {
                assert!(input.is_empty(), "{input:?}");
            }
            Ok(Html::raw("verified"))
        }
    }
    fn submission() -> http::Request<Body> {
        http::Request::post("/after?page=2&name=query&password=query")
            .header("content-type", "application/json")
            .body(Body::from(json!({"name":"body","password":"hidden","users":[{"id":1,"pin":"secret","password":"nested"}]}).to_string())).unwrap()
    }
    let mut app = openrust::testing::TestApp::create(|builder| {
        builder
            .with_exceptions(|exceptions| {
                exceptions.dont_flash(["users.*.pin"]);
            })
            .with_views(|views, _| {
                views.engine("snapshot", Snapshot);
            })
            .with_route_files(Routing::default().routes(|router: &mut Router| {
                router.get("/before", || async {
                    let mut request: Request = submission().into();
                    let probe = view("probe", ()).with("loaded", false).with_input(&request);
                    request.load_input().await?;
                    assert_eq!(
                        request.input(Some("password")).await?,
                        Some(json!("hidden"))
                    );
                    Ok::<_, HttpError>(probe)
                });
                router.post("/after", |mut request: Request| async move {
                    request.load_input().await?;
                    Ok::<_, HttpError>(view("probe", ()).with("loaded", true).with_input(&request))
                });
                Ok(())
            }))
    })
    .unwrap();
    let directory = app.root().join("resources/views");
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("probe.snapshot"), "fixture").unwrap();
    app.get("/before")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("verified");
    app.call(submission())
        .await
        .unwrap()
        .assert_ok()
        .assert_content("verified");
}

#[tokio::test]
async fn template_context_is_preserved_by_http_and_mail_consumers() {
    use openrust::{
        contracts::{foundation::Application as _, session::Session as _},
        mail::Mailable as _,
        support::facades::{Route, View as ViewFacade},
    };

    for debug in [true, false] {
        let mut app = openrust::testing::TestApp::create(|builder| {
            builder
                .registered(move |app| {
                    let config = app.config()?;
                    config.set("app.debug", debug.into())?;
                    config.set("app.key", "t".repeat(32).into())?;
                    config.set("session.driver", "array".into())?;
                    Ok(())
                })
                .with_views(|views, _| {
                    views.engine("ctx", ContextEngine).share("label", "global");
                })
                .with_route_files(
                    Routing::default()
                        .web(|| {
                            Route::get("/context", |mut request: Request| async move {
                                request.session_mut()?.put("status", json!("Saved"))?;
                                request.session_mut()?.put(
                                    "errors",
                                    json!({
                                        "default": {"email": ["Invalid"]},
                                        "login": {"name": ["Required"]}
                                    }),
                                )?;
                                ViewFacade::share("label", "request")?;
                                Ok::<_, HttpError>(
                                    view("probe", ())
                                        .with("label", "view")
                                        .with_html("mark", Html::raw("<b>safe</b>"))
                                        .with_input_map(
                                            [("name".into(), json!("prior"))].into_iter().collect(),
                                        ),
                                )
                            })?;
                            Ok(())
                        })
                        .routes(|router: &mut Router| {
                            router.get("/sessionless", || view("probe", ()));
                            router.get("/mail-text", || async {
                                ContextMail::Plain.to_response().await
                            });
                            router.get("/mail-html", || async {
                                ContextMail::Html.to_response().await
                            });
                            router.get("/mail-markdown", || async {
                                ContextMail::Markdown
                                    .assert_see_in_text("generated markdown text")
                                    .await;
                                "generated mail body checked"
                            });
                            router.get("/broken", || view("probe", ()).with("broken", true));
                            Ok(())
                        }),
                )
        })
        .unwrap();
        let directory = app.app().base_path().join("resources/views");
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("probe.ctx"), "fixture").unwrap();
        for (uri, expected) in [
            ("/context", "request layers and session"),
            ("/sessionless", "sessionless and isolated"),
            ("/mail-text", "plain mail body"),
            ("/mail-html", "<b>HTML mail body</b>"),
            ("/mail-markdown", "generated mail body checked"),
        ] {
            app.get(uri)
                .await
                .unwrap()
                .assert_ok()
                .assert_content(expected);
        }
        let failure = app.get("/broken").await.unwrap();
        failure.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
        let body = failure.text();
        assert_eq!(body.contains("embedded/probe.ctx:2"), debug, "{body}");
        assert_eq!(body.contains("&lt;problem&gt;"), debug, "{body}");
    }
}

#[tokio::test]
async fn embedded_namespaces_and_custom_engines_render_over_real_http() {
    let root = tempfile::tempdir().unwrap();
    let overrides = root.path().join("resources/views/vendor/reports");
    fs::create_dir_all(&overrides).unwrap();
    fs::write(
        overrides.join("welcome.blade.html"),
        "<em>{{ $label }}</em>",
    )
    .unwrap();
    let app = Application::configure_at(root.path().to_owned())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                json!({"debug": false, "env": "testing", "locale": "en"}),
            )]
            .into())
        })
        .with_services(|registrar| {
            registrar.views().engine("note", TextEngine("provider"));
        })
        .with_views(|views, _| {
            views
                .namespace("reports", REPORTS)
                .share("label", "global")
                .engine("txt", TextEngine("standard"))
                .engine(".note", TextEngine("application"));
        })
        .with_route_files(Routing::default().routes(|router: &mut Router| {
            router.get("/preferred", || view("reports::nested.summary", ()));
            router.get("/explicit", || {
                view("reports::nested/summary.txt", ()).with("label", "local")
            });
            router.get("/override", || view("reports::welcome", ()));
            router.get("/jinja", || view("reports::jinja", ()));
            router.get("/fragment", || {
                view("reports::nested.summary", ()).fragment("unsupported")
            });
            Ok(())
        }))
        .create();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server =
        tokio::spawn(async move { axum::serve(listener, app.into_router()).await.unwrap() });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()
        .unwrap();
    for (path, expected) in [
        ("/preferred", "application note compiled global"),
        ("/explicit", "standard txt plain local"),
        ("/override", "<em>global</em>"),
        (
            "/jinja",
            if cfg!(feature = "minijinja") {
                "embedded-part"
            } else {
                "{% include"
            },
        ),
    ] {
        let response = client
            .get(format!("http://{address}{path}"))
            .send()
            .await
            .unwrap();
        let status = response.status();
        let rendered = response.text().await.unwrap();
        assert_eq!(status, StatusCode::OK, "{path}: {rendered}");
        assert!(rendered.contains(expected), "{path}: {rendered}");
    }
    let response = client
        .get(format!("http://{address}/fragment"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn debug_namespace_uses_live_files_until_its_source_directory_disappears() {
    let source = tempfile::tempdir().unwrap();
    let directory = source.path().join("package");
    fs::create_dir(&directory).unwrap();
    let template = directory.join("status.blade.html");
    fs::write(&template, "on disk").unwrap();
    let pathname = directory.to_str().unwrap().to_owned().leak();
    let embedded = Embedded::__new(pathname, &[("status.blade.html", b"embedded")]);
    let mut app = openrust::testing::TestApp::create(|builder| {
        builder
            .registered(|app| {
                use openrust::contracts::foundation::Application as _;
                app.config()?.set("app.debug", true.into())?;
                Ok(())
            })
            .with_views(move |views, _| {
                views.namespace("reports", embedded);
            })
            .with_route_files(Routing::default().routes(|router: &mut Router| {
                router.get("/status", || view("reports::status", ()));
                Ok(())
            }))
    })
    .unwrap();
    app.get("/status")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("on disk");
    fs::write(&template, "edited").unwrap();
    app.get("/status")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("edited");
    fs::rename(directory, source.path().join("offline")).unwrap();
    app.get("/status")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("embedded");
}

async fn start(root: &Path, routing: Routing) -> (reqwest::Client, String, JoinHandle<()>) {
    let app = Application::configure_at(root.to_path_buf())
        .with_config(|root, _| {
            Ok([(
                "app".into(),
                json!({
                    "env": "testing", "locale": "en", "url": "http://localhost",
                    "debug": root.join("debug.flag").is_file()
                }),
            )]
            .into())
        })
        .with_route_files(routing)
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()
        .unwrap();
    (client, format!("http://{address}"), server)
}

#[tokio::test]
async fn embedded_package_assets_follow_the_live_router_and_template_contract() {
    assert_eq!(BASE.get("css/site.css"), Some(CSS.as_bytes()));
    assert!(BASE.get(".hidden").is_none());
    let files: Vec<_> = BASE.files().map(|(name, _)| name).collect();
    assert_eq!(files, ["css/site.css", "legacy.txt"]);
    for (name, bytes) in BASE.files() {
        assert_eq!(Some(bytes), BASE.get(name));
    }
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("public/vendor/override/css")).unwrap();
    fs::write(
        root.path().join("public/vendor/override/css/site.css"),
        "local override",
    )
    .unwrap();
    fs::create_dir_all(root.path().join("resources/views")).unwrap();
    fs::write(
        root.path().join("resources/views/asset-page.blade.html"),
        r#"<link rel="stylesheet" href="{{ vendor_asset('theme', 'css/site.css') }}">"#,
    )
    .unwrap();
    let routing = Routing::default()
        .assets("theme", BASE)
        .assets("explicit", BASE)
        .assets("override", BASE)
        .assets("replacement", BASE)
        .assets("replacement", REPLACEMENT)
        .routes(|router: &mut Router| {
            router.get("/asset-links", || {
                Json(json!({
                    "site": vendor_asset("theme", "/css/site.css"),
                    "unknown": vendor_asset("unknown", "app.css")
                }))
            });
            router.get("/asset-page", || view("asset-page", ()));
            router.get("/vendor/explicit/css/site.css", || "application route");
            router.get("/vendor/theme/fallback.txt", || "application fallback");
            router.fallback(|| async { openrust::abort(404) });
            Ok(())
        });
    let (client, base, server) = start(root.path(), routing).await;

    let links = client
        .get(format!("{base}/asset-links"))
        .send()
        .await
        .unwrap();
    assert_eq!(links.status(), StatusCode::OK);
    let links: Value = links.json().await.unwrap();
    let asset_url = links["site"].as_str().unwrap();
    let (path, version) = asset_url.split_once("?id=").unwrap();
    assert_eq!(path, format!("{base}/vendor/theme/css/site.css"));
    assert_eq!(version, "b697f4074f38744e");
    assert_eq!(links["unknown"], format!("{base}/vendor/unknown/app.css"));
    let page = client
        .get(format!("{base}/asset-page"))
        .send()
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    assert!(page.text().await.unwrap().contains(asset_url));

    let response = client.get(path).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "text/css");
    assert_eq!(response.headers()["cache-control"], "no-cache");
    let etag = response.headers()["etag"].to_str().unwrap().to_owned();
    assert_eq!(etag, format!("\"{version}\""));
    assert_eq!(response.text().await.unwrap(), CSS);

    let response = client.get(asset_url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()["cache-control"],
        "public, max-age=31536000, immutable"
    );
    assert_eq!(response.text().await.unwrap(), CSS);
    let response = client.get(format!("{path}?id=stale")).send().await.unwrap();
    assert_eq!(response.headers()["cache-control"], "no-cache");

    let response = client.head(asset_url).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-length"], CSS.len().to_string());
    assert!(response.bytes().await.unwrap().is_empty());
    let response = client
        .get(asset_url)
        .header("if-none-match", format!("\"previous\", W/{etag}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(response.headers()["etag"], etag);
    assert!(response.bytes().await.unwrap().is_empty());

    for (path, expected) in [
        ("/vendor/theme/fallback.txt", "application fallback"),
        ("/vendor/explicit/css/site.css", "application route"),
        ("/vendor/override/css/site.css", "local override"),
        ("/vendor/replacement/css/site.css", UPDATED_CSS),
    ] {
        let response = client.get(format!("{base}{path}")).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.text().await.unwrap(), expected);
    }
    for path in [
        "/vendor/theme/.hidden",
        "/vendor/replacement/legacy.txt",
        "/vendor/replacement/css/site.css/",
    ] {
        let response = client.get(format!("{base}{path}")).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
    let response = client
        .post(format!("{base}/vendor/replacement/css/site.css"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn debug_package_assets_observe_edits_and_fall_back_when_the_directory_is_gone() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("debug.flag"), "").unwrap();
    let directory = root.path().join("package");
    fs::create_dir(&directory).unwrap();
    let source = directory.join("site.css");
    fs::write(&source, CSS).unwrap();
    let source_path = Box::leak(directory.to_str().unwrap().to_owned().into_boxed_str());
    let files = Embedded::__new(source_path, &[("site.css", b"embedded version")]);
    let (client, base, server) =
        start(root.path(), Routing::default().assets("theme", files)).await;
    let address = format!("{base}/vendor/theme/site.css");
    let original = client.get(&address).send().await.unwrap();
    assert_eq!(original.status(), StatusCode::OK);
    let original_tag = original.headers()["etag"].clone();
    assert_eq!(original.text().await.unwrap(), CSS);

    fs::write(&source, UPDATED_CSS).unwrap();
    let edited = client.get(&address).send().await.unwrap();
    assert_eq!(edited.status(), StatusCode::OK);
    assert_ne!(edited.headers()["etag"], original_tag);
    assert_eq!(edited.text().await.unwrap(), UPDATED_CSS);

    fs::remove_file(source).unwrap();
    let missing = client.get(&address).send().await.unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    fs::remove_dir(directory).unwrap();
    let embedded = client.get(&address).send().await.unwrap();
    assert_eq!(embedded.status(), StatusCode::OK);
    assert_eq!(embedded.text().await.unwrap(), "embedded version");
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}
