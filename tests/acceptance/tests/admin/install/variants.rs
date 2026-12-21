use super::*;
const MODULES: &[&str] = &["blog", "forum"];
fn variant(mode: Mode, setup: impl FnOnce(&Path)) {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let scratch = Scratch::new("admin-variant");
    let root = scratch.application(&source());
    setup(&root);
    let mut features = vec![if mode.api { "admin-api" } else { "admin" }];
    features.extend_from_slice(mode.modules);
    if mode.fortify {
        features.push("fortify");
    }
    if mode.protected {
        let file = root.join("modules/blog/src/admin/resources/articles.rs");
        let body = fs::read_to_string(&file).unwrap();
        let from = "impl Resource for Articles {";
        assert_eq!(body.matches(from).count(), 1);
        fs::write(file,body.replace(from,"impl Resource for Articles {\n    const PROTECTED_FIELDS: &'static [&'static str] = &[\"summary\"];")).unwrap();
    }
    let bin = build(&root, &features);
    if mode.inbox || mode.fortify {
        let db = root.join("migration.sqlite");
        fs::File::create_new(&db).unwrap();
        let mut cmd = site::command(&bin, &root);
        cmd.env("DB_CONNECTION", "sqlite")
            .env("DB_DATABASE", &db)
            .arg("artisan");
        if mode.inbox {
            cmd.arg("make:notifications-table");
        } else {
            cmd.args(["fortify:install", "--no-interaction"]);
        }
        assert!(run(&mut cmd, 60).success());
        if mode.inbox {
            let migrations = root.join("database/migrations");
            let mut generated = fs::read_dir(&migrations)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .filter(|file| {
                    file.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.ends_with("_create_notifications_table.rs"))
                });
            let host_migration = generated.next().expect("缺少 Artisan 生成的通知迁移");
            assert!(generated.next().is_none());
            // 旧宿主已安装自己的通知表，后台迁移回滚始终晚于宿主迁移。
            let baseline = migrations.join("0001_01_01_000003_create_notifications_table.rs");
            assert!(!baseline.exists());
            fs::rename(host_migration, baseline).unwrap();
        }
        if mode.fortify {
            configure_fortify(&root);
        }
        build(&root, &features);
    }
    if mode.passkey {
        exercise(&bin, mode, true);
    }
    exercise(&bin, mode, false);
}
fn standard(mode: Mode) {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let bin = build(
        &source(),
        if mode.inertia {
            &["admin", "inertia"]
        } else if mode.api {
            &["admin-api"]
        } else {
            &["admin"]
        },
    );
    exercise(&bin, mode, false);
}
#[test]
fn api_only() {
    standard(Mode {
        api: true,
        ..Mode::default()
    });
}
#[test]
fn bundled_ui() {
    standard(Mode::default());
}
#[cfg(unix)]
#[test]
fn create_admin() {
    standard(Mode {
        interactive: true,
        ..Mode::default()
    });
}
#[test]
fn inertia() {
    standard(Mode {
        inertia: true,
        ..Mode::default()
    });
}
#[test]
fn browser_sync() {
    standard(Mode {
        browser: true,
        ..Mode::default()
    });
}
#[test]
fn database_queue() {
    standard(Mode {
        queue: true,
        ..Mode::default()
    });
}
#[test]
fn browser_modules() {
    variant(
        Mode {
            modules: MODULES,
            protected: true,
            queue: true,
            sessions: true,
            browser: true,
            ..Mode::default()
        },
        |_| {},
    );
}
#[test]
fn api_modules() {
    variant(
        Mode {
            modules: MODULES,
            api: true,
            ..Mode::default()
        },
        |_| {},
    );
}
#[test]
fn passkeys() {
    variant(
        Mode {
            fortify: true,
            passkey: true,
            ..Mode::default()
        },
        |_| {},
    );
}
#[test]
fn browser_fortify() {
    variant(
        Mode {
            fortify: true,
            browser: true,
            ..Mode::default()
        },
        |_| {},
    );
}
#[test]
fn notifications() {
    variant(
        Mode {
            api: true,
            inbox: true,
            ..Mode::default()
        },
        |root| {
            let folder = root.join("app/console/commands");
            fs::File::create_new(folder.join("fixture_notify.rs"))
                .unwrap()
                .write_all(include_bytes!("notify.stub"))
                .unwrap();
            writeln!(
                fs::File::options()
                    .append(true)
                    .open(folder.join("mod.rs"))
                    .unwrap(),
                "\nmod fixture_notify;"
            )
            .unwrap();
        },
    );
}
#[test]
fn page_guide() {
    for api in [false, true] {
        variant(
            Mode {
                api,
                page: true,
                ..Mode::default()
            },
            |root| guide::customize(root, false),
        );
    }
}
fn example(section: &str) -> &str {
    section
        .split_once("\x60\x60\x60rust\n")
        .unwrap()
        .1
        .split_once("\x60\x60\x60")
        .unwrap()
        .0
}
#[test]
fn settings_guide() {
    for api in [false, true] {
        variant(
            Mode {
                api,
                settings: true,
                ..Mode::default()
            },
            |root| {
                let docs = root.join("docs/zh-Hans/packages");
                let model = fs::read_to_string(docs.join("settings.md")).unwrap();
                let guide = fs::read_to_string(docs.join("admin.md")).unwrap();
                let page = example(guide.split_once("{#settings}").unwrap().1);
                let app = root.join("app");
                writeln!(
                    fs::File::create_new(app.join("settings.rs")).unwrap(),
                    "{}\n{page}",
                    example(&model)
                )
                .unwrap();
                writeln!(
                    fs::File::options()
                        .append(true)
                        .open(app.join("mod.rs"))
                        .unwrap(),
                    "\npub(crate) mod settings;"
                )
                .unwrap();
                let provider = app.join("providers/app_service_provider.rs");
                let raw = fs::read_to_string(&provider).unwrap();
                let (prefix, _) = raw.split_once("    fn boot(").unwrap();
                fs::write(provider,prefix.to_owned()+r#"    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            openrust_settings::SettingsServiceProvider::register_settings::<crate::app::settings::SiteSettings>(app).await
        })
    }
}
"#).unwrap();
            },
        );
    }
}

pub(super) fn configure_fortify(root: &Path) {
    let config = root.join("config/fortify.rs");
    let raw = fs::read_to_string(&config).unwrap();
    let tail = r#""two-factor-authentication","passkeys"]"#;
    assert_eq!(raw.matches(tail).count(), 1);
    assert_eq!(raw.matches(r#""views":true"#).count(), 1);
    fs::write(
        config,
        raw.replace(r#""views":true"#, r#""views":false"#).replace(
            tail,
            r#""two-factor-authentication","email-verification","passkeys"]"#,
        ),
    )
    .unwrap();
}

#[test]
fn rendering_modes() {
    let _lock = LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let source = source();
    let _routes = acceptance::HostFile::edit(
        source.join("routes/web.rs"),
        &[(
            "pub fn routes(route: &mut Router) {",
            r#"
struct Rendering;
impl openrust_admin::RenderingScope for Rendering {
    const INERTIA_ENTRY: Option<&'static str> = Some("resources/js/app.tsx");
    const JINJA_VIEW: Option<&'static str> = Some("admin-fixture");
}
struct InvalidRendering;
impl openrust_admin::RenderingScope for InvalidRendering {
    const PATH: &'static str = "invalid-rendering-status";
    const JINJA_VIEW: Option<&'static str> = Some("admin-fixture-invalid");
}
openrust_admin::register_page!(openrust_admin::RenderingStatus<Rendering>);
openrust_admin::register_page!(openrust_admin::RenderingStatus<InvalidRendering>);
pub fn routes(route: &mut Router) {
    route.get("/rendering-fixture", async || {
        use openrust::{http::HttpError, support::facades::View, view::ViewData};
        View::make("admin-fixture", ViewData::new())
            .map_err(|_| -> HttpError { openrust::abort(500).into() })
    });"#,
        )],
    );
    let binary = build(&source, &["admin", "standalone"]);
    for inertia in [false, true] {
        let temp = Scratch::new("admin-rendering");
        let host = Host::new(
            &temp,
            &binary,
            Mode {
                inertia,
                ..Mode::default()
            },
        );
        host.install();
        let views = host.root.join("resources/views");
        fs::create_dir_all(&views).unwrap();
        fs::write(
            views.join("admin-fixture.html"),
            "<strong>{{ 18 + 24 }}</strong>",
        )
        .unwrap();
        fs::write(
            views.join("admin-fixture-invalid.html"),
            "{% if %}<strong>incomplete fixture</strong>",
        )
        .unwrap();
        let server = Server::start(&host);
        let mut client = Client::new(&host);
        client.assets();
        assert_eq!(
            client.raw("GET", "/rendering-fixture", &[200], Null, ""),
            b"<strong>42</strong>"
        );
        login::authenticate(&mut client, false).unwrap();
        let rendering = client.get("schemas/rendering-status").to_string();
        for expected in [
            "Inertia",
            "MiniJinja",
            "渲染成功",
            if inertia {
                "可解析构建入口"
            } else {
                "构建入口不可用"
            },
        ] {
            assert!(rendering.contains(expected), "{rendering}");
        }
        let invalid = client.get("schemas/invalid-rendering-status").to_string();
        assert!(invalid.contains("渲染失败"));
        assert!(!invalid.contains("incomplete fixture"));
        let mut browser = Command::new("node");
        browser
            .current_dir(&source)
            .arg("tests/admin/rendering.mjs")
            .arg(&host.base)
            .arg(inertia.to_string());
        assert!(run(&mut browser, 45).success());
        server.shutdown();
    }
}
