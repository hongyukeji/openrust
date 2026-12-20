//! 在空宿主里发布 Admin 文件，核对应用覆盖、配置缓存及纯 API 的资源边界。
#[path = "admin/host.rs"]
mod host;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "admin/site.rs"]
pub mod site;
use acceptance::{Scratch, build, source};
use std::{
    collections::BTreeMap,
    fs,
    net::TcpListener,
    path::{Path, PathBuf},
};

fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn visit(root: &Path, path: &Path, output: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in fs::read_dir(path).unwrap() {
            let file = e.unwrap().path();
            if file.is_dir() {
                visit(root, &file, output);
            } else {
                output.insert(
                    file.strip_prefix(root).unwrap().to_owned(),
                    fs::read(file).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(root, root, &mut out);
    out
}
fn edit(file: &Path, changes: &[(&str, &str)]) {
    let mut s = fs::read_to_string(file).unwrap();
    for &(before, after) in changes {
        assert_eq!(s.matches(before).count(), 1, "{file:?}: {before}");
        s = s.replace(before, after);
    }
    fs::write(file, s).unwrap()
}
fn check(binary: &Path, ui: bool, customized: bool) {
    let tmp = Scratch::new("publish-admin");
    let root = tmp.path();
    let package = source().join("vendor/openrust-admin");
    let db = root.join("app.sqlite");
    let sqlite = rusqlite::Connection::open(&db).unwrap();
    assert_eq!(
        sqlite
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
    drop(sqlite);
    let port = TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
        .to_string();
    let app = || {
        let mut cmd = site::command(binary, root);
        cmd.envs([
            ("APP_LOCALE", "en"),
            ("APP_PUBLIC_PATH", "frontend/dist"),
            ("DB_CONNECTION", "sqlite"),
            ("APP_HOST", "127.0.0.1"),
            ("APP_PORT", &port),
        ])
        .env("APP_URL", format!("http://127.0.0.1:{port}"))
        .env("DB_DATABASE", &db);
        cmd
    };
    let artisan = |args: &[&str]| {
        let out = app().arg("artisan").args(args).output().unwrap();
        assert!(
            out.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    artisan(&["migrate", "--force"]);
    let config = root.join("config/admin.rs");
    let translations = root.join("lang/vendor/admin");
    let view = root.join("resources/views/vendor/admin/app.blade.html");
    let assets = root.join("frontend/dist/vendor/admin");
    for file in [&config, &view, &assets, &translations] {
        assert!(!file.exists())
    }
    let publish = |tag: &str| artisan(&["vendor:publish", &format!("--tag=admin-{tag}")]);
    let tags = ["config", "lang", "views", "assets"];
    for tag in tags {
        let msg = publish(tag);
        let expected = if !ui && matches!(tag, "views" | "assets") {
            "No publishable resources"
        } else {
            "Copying"
        };
        assert!(msg.contains(expected), "{tag} {msg}");
    }
    assert_eq!(
        fs::read(&config).unwrap(),
        fs::read(package.join("config/admin.rs")).unwrap()
    );
    assert!(files(&translations) == files(&package.join("lang")));
    assert!(!root.join("public/vendor/admin").exists());
    assert_eq!(view.is_file(), ui);
    assert_eq!(assets.is_dir(), ui);
    let language = translations.join("en/categories.json");
    fs::write(&language, r#"{"label":"Host category"}"#).unwrap();
    fs::write(
        &config,
        fs::read_to_string(&config).unwrap() + "\n// 保留应用定制\n",
    )
    .unwrap();
    let mut overrides = vec![language, config];
    let style = assets.join("app.css");
    if ui {
        assert_eq!(
            fs::read(&view).unwrap(),
            fs::read(package.join("resources/views/app.blade.html")).unwrap()
        );
        assert!(files(&assets) == files(&package.join("resources/assets")));
        fs::write(
            &style,
            fs::read_to_string(&style).unwrap() + "\n/* local style */",
        )
        .unwrap();
        edit(
            &view,
            &[(
                "</head>",
                r#"<meta name="test" content="{{ __('admin::categories.label') }}"></head>"#,
            )],
        );
        overrides.extend([style.clone(), view]);
    }
    let snapshot = || {
        overrides
            .iter()
            .map(|p| fs::read(p).unwrap())
            .collect::<Vec<_>>()
    };
    let before = snapshot();
    for tag in tags {
        publish(tag);
    }
    assert_eq!(before, snapshot());
    if customized {
        artisan(&["config:cache"]);
    }
    let server = http::Server::launch(&mut app());
    let session = server.send("GET", "/api/admin/v1/session", "application/json", None);
    assert_eq!(session.status(), 200);
    assert!(
        serde_json::from_str::<serde_json::Value>(&session.body).unwrap()["data"]
            .get("csrf_token")
            .is_some()
    );
    let html = server.send("GET", "/admin?locale=en", "text/html", None);
    let css = server.send("GET", "/vendor/admin/app.css", "text/css", None);
    for resp in [&html, &css] {
        assert_eq!(resp.status(), if ui { 200 } else { 404 });
    }
    if ui {
        assert!(
            html.body.contains("content=\"Host category\"")
                && html.body.contains("id=\"admin\"")
                && !html.body.contains("{{")
        );
        assert_eq!(css.body.as_bytes(), fs::read(style).unwrap());
        if customized {
            let title = html
                .body
                .split_once("<title>")
                .unwrap()
                .1
                .split_once("</title>")
                .unwrap()
                .0;
            assert_eq!(title, "QA &lt;Admin&gt; &amp; Team");
            assert!(
                html.body.contains("data-layout=\"top\"")
                    && html.body.contains("data-watermark=\"true\"")
            );
        } else {
            assert!(html.body.contains("<title>OpenRust Admin</title>"));
        }
    }
    drop(server);
    if customized {
        artisan(&["config:clear"]);
    }
}
#[test]
fn publish() {
    let src = source();
    for (mode, ui) in [("admin-api", false), ("admin", true)] {
        check(&build(&src, &[mode]), ui, false);
    }
    let tmp = Scratch::new("admin-host");
    let host = tmp.path();
    let bin = acceptance::target_dir()
        .join("debug")
        .join(format!("main{}", std::env::consts::EXE_SUFFIX));
    let out = site::command(&bin, host)
        .args(["artisan", "vendor:publish", "--tag=admin-config"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // 只重编独占快照的应用入口，让依赖和框架继续命中当前工作流的缓存。
    let published = host.join("config/admin.rs");
    let _entry = host::HostFile::edit(
        src.join("config/mod.rs"),
        &[
            (
                "pub(crate) fn load(",
                &format!("#[path = {published:?}]\nmod admin;\npub(crate) fn load("),
            ),
            (
                "    Ok(values)",
                "    values.insert(\"admin\".into(), admin::load(env)?);\n    Ok(values)",
            ),
        ],
    );
    edit(
        &published,
        &[
            ("OpenRust Admin", "QA <Admin> & Team"),
            ("\"side\"", "\"top\""),
            ("\"brand_watermark\": false", "\"brand_watermark\": true"),
        ],
    );
    check(&build(&src, &["admin"]), true, true);
}
