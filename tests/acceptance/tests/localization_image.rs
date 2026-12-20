//! 用应用运行镜像验证发布物内的语言目录，应用启动前不挂载外部 lang。
#[path = "../../support/copy_directory.rs"]
mod dirs;
#[path = "../../support/locales.rs"]
mod locales;
#[path = "../../support/docker_service.rs"]
pub mod service;

use acceptance::{Scratch, run, source};
use serde_json::{Value, json};
use service::Service;
use std::{
    collections::BTreeSet,
    env, fs,
    process::Command,
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

fn image_id(tag: &str) -> String {
    let out = Command::new("docker")
        .args(["image", "inspect", "--format", "{{.Id}}", tag])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "请先用 docker/Dockerfile 构建本地镜像 {tag}"
    );
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    assert!(id.starts_with("sha256:"));
    id
}
struct Image(String);
impl Drop for Image {
    fn drop(&mut self) {
        let result = Command::new("docker")
            .args(["image", "rm", &self.0])
            .status();
        if !std::thread::panicking() {
            assert!(result.unwrap().success());
        }
    }
}

#[test]
fn linux_runtime_and_language_publication() {
    let root = source();
    let stage = Scratch::new("locale-image");
    let context = stage.path();
    let base =
        env::var("LOCALE_DOCKER_BASE").unwrap_or_else(|_| "openrust:localization-18-final".into());
    assert!(
        !base.starts_with('-')
            && base
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-_/@:".contains(&b))
    );
    let id = image_id(&base);
    for name in ["resources", "public"] {
        dirs::copy_directory(&root.join(name), &context.join(name));
    }
    for name in ["LICENSE", "THIRD_PARTY_NOTICES.md"] {
        fs::copy(root.join(name), context.join(name)).unwrap();
    }
    fs::write(context.join("Dockerfile"),format!("FROM {base}\nCOPY resources/ /app/resources/\nCOPY public/ /app/public/\nCOPY LICENSE THIRD_PARTY_NOTICES.md /app/\n")).unwrap();
    let tag = format!("openrust:locales-{}", Uuid::new_v4().simple());
    assert!(
        run(
            Command::new("docker")
                .args(["build", "--pull=false", "-t", &tag])
                .arg(context),
            300
        )
        .success()
    );
    let image = Image(tag);
    assert_eq!(image_id(&base), id);
    let ids = json!({"base_image":id,"resource_image":image_id(&image.0)});
    println!("{ids}");
    let server = Service::configured(
        &image.0,
        &[8000],
        &[
            ("APP_BASE_PATH", "/app"),
            ("APP_DISABLED_RUNNERS", "queue,schedule,reverb,grpc"),
            ("APP_URL", "http://127.0.0.1"),
            (
                "APP_KEY",
                "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            ),
            ("SESSION_DRIVER", "array"),
            ("CACHE_STORE", "array"),
            ("LOG_CHANNEL", "stderr"),
        ],
    );
    let addr = server.address(8000);
    let mut curl = Command::new("curl");
    curl.args([
        "--silent",
        "--fail",
        "--noproxy",
        "*",
        "--max-time",
        "2",
        &format!("http://{addr}/up"),
    ]);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !curl.output().unwrap().status.success() {
        assert!(Instant::now() < deadline, "容器 HTTP 启动超时");
        thread::sleep(Duration::from_millis(100));
    }
    server.exec(&["test", "!", "-e", "/app/lang"]);
    let manifest: Value = serde_json::from_slice(
        &fs::read(root.join(".agents/project/audits/03-07/localization-18-source.json")).unwrap(),
    )
    .unwrap();
    let names = manifest["standard_source"]["locales"].as_object().unwrap();
    assert_eq!(names.len(), 18);
    let bundled = root.join("vendor/openrust-framework/src/localization");
    let mut published = BTreeSet::from(["NOTICE".to_owned()]);
    for &locale in locales::LOCALES {
        assert!(names.contains_key(locale));
        let headers = context.join("headers");
        let out = Command::new("curl")
            .args([
                "--silent",
                "--fail",
                "--noproxy",
                "*",
                "--max-time",
                "10",
                "-D",
            ])
            .arg(&headers)
            .args([
                "-H",
                &format!("Accept-Language: {locale}"),
                &format!("http://{addr}/"),
            ])
            .output()
            .unwrap();
        assert!(out.status.success(), "{locale}");
        let html = String::from_utf8(out.stdout).unwrap();
        let fields = fs::read_to_string(headers).unwrap();
        assert!(
            fields
                .lines()
                .any(|line| line.split_once(':').is_some_and(|(k, v)| k
                    .eq_ignore_ascii_case("content-language")
                    && v.trim() == locale)),
            "{fields}"
        );
        let welcome: Value = serde_json::from_slice(
            &fs::read(bundled.join(format!("lang/{locale}/welcome.json"))).unwrap(),
        )
        .unwrap();
        assert!(
            html.contains(welcome["heading"].as_str().unwrap()),
            "{locale}"
        );
        let docs = match locale {
            "zh-Hans" | "zh-Hant" => locale,
            _ => "en",
        };
        assert!(
            html.contains(&format!("/docs/{docs}/README.md")),
            "{locale}"
        );
        for group in [
            "auth",
            "passwords",
            "pagination",
            "validation",
            "welcome",
            "languages",
            "console",
            "schema",
            "response",
        ] {
            published.insert(format!("{locale}/{group}.json"));
        }
        published.insert(format!("{locale}.json"));
    }
    assert_eq!(published.len(), 181);
    let app = "/app/storage/language-publish";
    server.exec(&["mkdir", "-p", app]);
    server.exec(&[
        "env",
        &format!("APP_BASE_PATH={app}"),
        "/app/main",
        "artisan",
        "lang:publish",
    ]);
    let list = server.exec(&[
        "find",
        &format!("{app}/lang"),
        "-type",
        "f",
        "-printf",
        "%P\\n",
    ]);
    assert_eq!(
        list.lines().collect::<BTreeSet<_>>(),
        published.iter().map(String::as_str).collect()
    );
    let lang = context.join("published");
    assert!(
        run(
            Command::new("docker")
                .args(["cp", &format!("{}:{app}/lang", server.id())])
                .arg(&lang),
            60
        )
        .success()
    );
    for name in published {
        let original = if name == "NOTICE" {
            bundled.join("stubs/NOTICE")
        } else {
            bundled.join("lang").join(&name)
        };
        assert!(
            fs::read(lang.join(&name)).unwrap() == fs::read(original).unwrap(),
            "{name}"
        );
    }
    server.stop();
    let evidence = root.join("target/tmp/localization-18-locales/docker");
    fs::create_dir_all(&evidence).unwrap();
    fs::write(
        evidence.join("images.json"),
        serde_json::to_vec_pretty(&ids).unwrap(),
    )
    .unwrap();
}
