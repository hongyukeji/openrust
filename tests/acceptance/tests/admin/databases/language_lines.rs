//! 宿主声明可编辑词条，两个独立 HTTP 进程共享数据库，译文预览调用本地驱动。
use super::*;
use acceptance::run;
use host::HostFile;

const LINES: &str = "schemas/language-lines";
const EDIT: &str = "pages/language-lines/submit";
const PREVIEW: &str = "schemas/translation-preview";
const TRANSLATE: &str = "pages/translation-preview/submit";

#[test]
fn publish_and_preview() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let src = source();
    let _boot = HostFile::edit(
        src.join("app/providers/app_service_provider.rs"),
        &[(
            "fn boot(&mut self, _app: &Application) -> HttpFuture<'_, ProviderResult> {\n        Box::pin(async {",
            r#"fn boot(&mut self, _app: &Application) -> HttpFuture<'_, ProviderResult> {
            Box::pin(async {
                use openrust::support::facades::Config;
                use openrust_translate::{Translate, Translation, TranslationFuture, TranslationRequest, Translator};
                struct Fixture;
                impl Translator for Fixture {
                    fn translate(&self, request: TranslationRequest) -> TranslationFuture<'_> {
                        Box::pin(async move {
                            Ok(Translation::new(format!("{}: {}", request.target(), request.text())))
                        })
                    }
                }
                Translate::manager()?.extend("fixture", |_| Ok(std::sync::Arc::new(Fixture)));
                if std::env::var_os("ADMIN_TRANSLATION_FIXTURE").is_some() {
                    Config::set("translate.drivers.fixture", serde_json::json!({"driver":"fixture"}))?;
                }
            "#,
        )],
    );
    let _web = HostFile::edit(
        src.join("routes/web.rs"),
        &[(
            "pub fn routes(route: &mut Router) {",
            r#"use openrust::{http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode}, localization::Lang};
            use openrust_admin::{EditableMessages, LanguageLines, TranslationPreview};

            struct Messages;
            impl EditableMessages for Messages {
                const GROUP: &'static str = "headline";
                const KEYS: &'static [(&'static str, &'static str)] = &[("title", "站点标题")];
                const LOCALES: &'static [(&'static str, &'static str)] =
                    &[("en-US", "English"), ("fr", "Français"), ("es", "Español")];
            }
            openrust_admin::register_page!(LanguageLines<Messages>);
            openrust_admin::register_page!(TranslationPreview);

            fn headline(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
                Box::pin(async {
                    let locale = Lang::get_locale().map_err(|_| openrust::abort(503))?;
                    let localizer = LanguageLines::<Messages>::load(&locale).await?;
                    let text = localizer.string("headline.title", &Default::default(), None)
                        .map_err(|_| openrust::abort(503))?;
                    Response::json(StatusCode::OK, ApiResult::success(text))
                })
            }

            pub fn routes(route: &mut Router) {
                route.get("/headline", headline);
            "#,
        )],
    );
    let migration = std::fs::read(
        src.join("vendor/openrust-localization-database/stubs/create_language_lines_table.stub"),
    )
    .unwrap();
    let _migration = HostFile::create(
        src.join("database/migrations/2026_11_25_000000_create_language_lines_table.rs"),
        &migration,
    );
    let bin = build(&src, &["admin"]);
    let tmp = Scratch::new("translate-admin");
    let driver = match (
        env::var_os("REQUIRE_POSTGRES"),
        env::var_os("REQUIRE_MYSQL"),
    ) {
        (Some(_), None) => "pgsql",
        (None, Some(_)) => "mysql",
        (None, None) => "sqlite",
        _ => panic!("一次只使用一个隔离数据库"),
    };
    let site = Site {
        host: modes::Host::new(tmp.path().join("app"), driver),
        bin,
    };
    for (locale, text) in [("en-US", "File title"), ("fr", "Titre original")] {
        let dir = site.root.join("lang").join(locale);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("headline.json"), json!({"title":text}).to_string()).unwrap();
    }
    let command = || {
        let mut cmd = site.command();
        cmd.envs([
            ("APP_FALLBACK_LOCALE", "en-US"),
            ("APP_SUPPORTED_LOCALES", "en-US,fr,es"),
            ("TRANSLATE_DRIVER", ""),
        ]);
        cmd
    };
    assert!(run(command().args(["artisan", "migrate", "--force"]), 60).success());
    site.db.fixture_write(site::ACCOUNT);
    assert!(run(command().args(["artisan", "admin:user", "1"]), 30).success());
    let group = if driver == "mysql" {
        "`group`"
    } else {
        "\"group\""
    };
    let key = if driver == "mysql" {
        "`key`"
    } else {
        "\"key\""
    };
    site.db.fixture_write(&format!(
        "INSERT INTO language_lines({group},{key},text) VALUES('headline','title','{{}}')"
    ));
    let a = http::Server::launch(
        command()
            .env("ADMIN_TRANSLATION_FIXTURE", "1")
            .env("TRANSLATE_DRIVER", "fixture"),
    );
    let b = http::Server::launch(&mut command());
    let mut actor = Session::login(&a, "admin");
    let mut peer = on(&actor, &b);
    let read = |server: &http::Server, locale: &str, expected: &str| {
        let response = server.send(
            "GET",
            "/headline",
            "application/json",
            Some(("Accept-Language", locale)),
        );
        assert_eq!(response.status(), 200, "{}", response.body);
        assert_eq!(
            serde_json::from_str::<Value>(&response.body).unwrap()["data"],
            expected
        );
    };
    read(&a, "fr", "Titre original");
    read(&b, "es", "File title");
    let schema = get(&mut actor, LINES);
    assert!(schema.to_string().contains("缺失，使用回退"));
    assert!(!schema.to_string().contains("fixture"));
    let input = json!({"text":"Public text", "target":"fr"});
    actor.call(
        "POST",
        TRANSLATE,
        json!({"text":"Public text","target":"zh_Hans"}),
        422,
    );
    peer.call("POST", TRANSLATE, input.clone(), 503);
    let preview = actor.call("POST", TRANSLATE, input.clone(), 200);
    assert_eq!(preview[0]["body"], "fr: Public text");
    read(&b, "fr", "Titre original");
    let edit = |locale, op, previous, text| {
        json!({
            "key":"title","locale":locale,"operation":op,"previous":previous,"text":text
        })
    };
    actor.call("POST", EDIT, edit("de", "publish", "", "hidden"), 422);
    actor.call(
        "POST",
        EDIT,
        edit("fr", "publish", "", "fr: Public text"),
        200,
    );
    peer.call("POST", EDIT, edit("fr", "publish", "", "stale"), 409);
    peer.call("POST", EDIT, edit("en-US", "publish", "", "Published"), 200);
    read(&b, "fr", "fr: Public text");
    read(&a, "es", "Published");

    let role = one(
        &site.db,
        "SELECT id FROM admin_roles WHERE name='administrator'",
    );
    for (page, path, body) in [
        (
            "language-lines",
            EDIT,
            edit("fr", "restore", "fr: Public text", ""),
        ),
        ("translation-preview", TRANSLATE, input),
    ] {
        let ability = format!("admin.pages.{page}.submit");
        site.db.fixture_write(&format!(
            "DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{ability}'"
        ));
        actor.call("POST", path, body, 403);
        let shell = if page == "language-lines" {
            LINES
        } else {
            PREVIEW
        };
        assert!(get(&mut actor, shell).get("tool").is_none());
        site.db.fixture_write(&format!(
            "INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{ability}')"
        ));
    }
    read(&b, "fr", "fr: Public text");
    peer.call(
        "POST",
        EDIT,
        edit("fr", "restore", "fr: Public text", ""),
        200,
    );
    read(&a, "fr", "Titre original");
    assert_eq!(one(&site.db, "SELECT COUNT(*) FROM language_lines"), "1");
    let mut browser = Command::new("node");
    browser
        .current_dir(&src)
        .arg("tests/admin/language_lines.mjs")
        .arg(format!("http://{}", a.address));
    assert!(run(&mut browser, 60).success());
    read(&b, "fr", "Titre original");
}
