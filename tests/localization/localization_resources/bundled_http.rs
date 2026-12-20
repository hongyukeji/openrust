//! 从独立应用目录启动真实二进制，验证语言发现、局部覆盖和关闭协商。
use super::{live_http::Server, root};
use openrust::testing::TestApp;
use std::{fs, path::Path, process::Command};

fn copy_directory(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let path = destination.join(entry.file_name());
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            copy_directory(&entry.path(), &path);
        } else if kind.is_file() {
            fs::copy(entry.path(), path).unwrap();
        }
    }
}

#[test]
fn welcome_negotiates_bundled_and_application_languages_over_http() {
    let app = TestApp::create(|app| app).unwrap();
    let stage = app.root();
    for name in ["resources", "public"] {
        copy_directory(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join(name),
            &stage.join(name),
        );
    }
    for (locale, heading) in [
        ("fr", "Application French heading"),
        ("sv", "Application Swedish heading"),
    ] {
        let dir = stage.join("lang").join(locale);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("welcome.json"),
            serde_json::json!({"heading":heading}).to_string(),
        )
        .unwrap();
    }
    let french: serde_json::Value =
        serde_json::from_slice(&fs::read(root().join("fr/welcome.json")).unwrap()).unwrap();
    for configured in [None, Some("*"), Some("en,fr"), Some("")] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_main"));
        command
            .current_dir(stage)
            .env("APP_BASE_PATH", stage)
            .env("TMPDIR", stage)
            .env("APP_ENV", "production")
            .env("APP_DEBUG", "false")
            .env(
                "APP_KEY",
                "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            )
            .env("SESSION_DRIVER", "array")
            .env("CACHE_STORE", "array")
            .env("APP_DISABLED_RUNNERS", "queue,schedule,reverb,grpc")
            .env("APP_LOCALE", "en")
            .env_remove("APP_SUPPORTED_LOCALES");
        if let Some(value) = configured {
            command.env("APP_SUPPORTED_LOCALES", value);
        }
        let server = Server::launch(&mut command);
        assert_eq!(
            server.send("GET", "/up", "application/json", None).status(),
            200
        );
        for locale in ["fr", "sv", "ja"] {
            let selected = match configured {
                None | Some("*") => locale,
                Some("en,fr") if locale == "fr" => "fr",
                _ => "en",
            };
            let reply = server.send("GET", "/", "text/html", Some(("Accept-Language", locale)));
            assert_eq!(reply.status(), 200, "{configured:?} {locale}");
            assert_eq!(
                reply.header("Content-Language"),
                Some(selected),
                "{configured:?} {locale}"
            );
            let body = reply.body;
            assert!(
                body.contains(&format!("lang=\"{selected}\"")),
                "{configured:?} {locale}"
            );
            if configured == Some("") {
                assert!(!body.contains("class=\"language-switcher\""));
            }
            if selected == "fr" {
                assert!(body.contains("Application French heading"));
                assert!(body.contains(french["documentation"].as_str().unwrap()));
            }
            if selected == "sv" {
                assert!(body.contains("Application Swedish heading"));
            }
            assert!(body.contains("/docs/en/README.md"));
        }
    }
}
