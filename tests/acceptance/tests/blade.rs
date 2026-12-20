//! 独立消费者在自己的部署目录运行，不接触开发应用或模板缓存。
#[path = "../../support/child.rs"]
mod child;
#[path = "../../support/copy_directory.rs"]
mod directory;
#[path = "../../support/live_http.rs"]
mod live_http;

use directory::copy_directory;
use openrust_acceptance::{Scratch, source, target_dir, verify};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
};

#[test]
fn arithmetic() {
    verify(
        &source(),
        "openrust",
        &[],
        &[(
            "blade_arithmetic",
            include_str!("../../frontend/blade_arithmetic_http.rs").to_owned(),
        )],
    );
}

struct Deployment {
    consumer: PathBuf,
    deploy: PathBuf,
    marker: PathBuf,
    logs: PathBuf,
    main: PathBuf,
}

fn path_string(path: &Path) -> String {
    path.to_str()
        .unwrap()
        .strip_prefix(r"\\?\")
        .unwrap_or(path.to_str().unwrap())
        .replace('\\', "/")
}
impl Deployment {
    fn stage(source: &Path, work: &Path) -> Self {
        let consumer = work.join("consumer");
        copy_directory(&source.join("tests/fixtures/blade-native"), &consumer);
        let vendor = path_string(&source.join("vendor"));
        for name in ["Cargo.toml", "package/Cargo.toml"] {
            let file = consumer.join(name);
            let mut text = fs::read_to_string(&file).unwrap();
            for prefix in ["../../../../", "../../../"] {
                text = text.replace(
                    &format!(r#""{prefix}vendor/openrust-"#),
                    &format!(r#""{vendor}/openrust-"#),
                );
            }
            if name == "Cargo.toml" {
                let manifest = fs::read_to_string(source.join("Cargo.toml"))
                    .unwrap()
                    .replace("\r\n", "\n");
                let patches = manifest
                    .split_once("[patch.crates-io]\n")
                    .unwrap()
                    .1
                    .split("\n[")
                    .next()
                    .unwrap()
                    .replace("path = \"vendor/", &format!("path = \"{vendor}/"));
                text.push_str(&format!("\n[patch.crates-io]\n{patches}\n"));
            }
            fs::write(&file, text).unwrap();
        }
        fs::copy(source.join("Cargo.lock"), consumer.join("Cargo.lock")).unwrap();
        let temp = source.join("target/tmp");
        fs::create_dir_all(&temp).unwrap();
        assert_eq!(temp.canonicalize().unwrap(), temp);
        let logs = temp.join(format!("blade-native-{}", std::process::id()));
        fs::create_dir(&logs).unwrap();
        let deploy = work.join("deploy");
        fs::create_dir(&deploy).unwrap();
        let main = deploy.join(format!("main{}", env::consts::EXE_SUFFIX));
        Self {
            consumer,
            deploy,
            main,
            logs,
            marker: work.join("business-effects"),
        }
    }

    fn run(&self, name: &str, cmd: &mut Command, expected: bool) -> String {
        let out = cmd
            .env("NATIVE_SIDE_EFFECT", &self.marker)
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        fs::write(self.logs.join(format!("{name}.log")), &text).unwrap();
        assert_eq!(out.status.success(), expected, "{name} {:?}", self.logs);
        text
    }

    fn cargo(&self) -> Command {
        let mut command = Command::new("cargo");
        command.arg("+1.99.0").current_dir(&self.consumer);
        command
    }
    fn build(&self, name: &str, expected: bool) -> String {
        self.run(
            name,
            self.cargo()
                .args(["build", "--offline", "--locked", "--features", "standalone"]),
            expected,
        )
    }
    fn resources(&self) {
        for (from, to) in [
            ("resources", "resources"),
            ("templates", "templates"),
            ("package/resources/views", "packages/native/views"),
        ] {
            copy_directory(&self.consumer.join(from), &self.deploy.join(to));
        }
    }
    fn publish(&self) {
        fs::copy(
            target_dir()
                .join("debug")
                .join(format!("blade-native-consumer{}", env::consts::EXE_SUFFIX)),
            &self.main,
        )
        .unwrap();
    }
    fn runtime(&self, binary: &Path) -> Command {
        let mut cmd = Command::new(binary);
        cmd.current_dir(&self.deploy)
            .env_remove("APP_BASE_PATH")
            .env("PATH", "/unavailable-build-tools")
            .env("NATIVE_SIDE_EFFECT", &self.marker);
        cmd
    }
    fn cache(&self, name: &str, expected: bool) -> String {
        self.run(
            name,
            self.runtime(&self.main).args(["artisan", "view:cache"]),
            expected,
        )
    }

    fn verify_runtime(&self) {
        self.run(
            "lock",
            self.cargo()
                .args(["metadata", "--format-version", "1", "--offline"]),
            true,
        );
        self.build("build", true);
        assert!(!self.marker.exists());
        self.publish();
        self.resources();
        for (lang, hello) in LANGUAGES {
            let dir = self.deploy.join("lang").join(lang);
            fs::create_dir_all(&dir).unwrap();
            let text = format!(r#"{{"hello":"{hello}"}}"#);
            fs::write(dir.join("messages.json"), &text).unwrap();
            fs::write(dir.with_extension("json"), text).unwrap();
        }
        self.cache("cache-no-effects", true);
        assert!(!self.marker.exists());
        self.run("self-test", self.runtime(&self.main).arg("self-test"), true);
        let path = self
            .deploy
            .join("resources/views/vendor/native/overridden.blade.html");
        let original = fs::read(&path).unwrap();
        fs::remove_file(&path).unwrap();
        self.run(
            "package-fallback",
            self.runtime(&self.main)
                .env("NATIVE_PACKAGE_DEFAULT", "1")
                .arg("self-test"),
            true,
        );
        fs::write(path, original).unwrap();
        let before = fs::read(&self.marker).unwrap();
        self.run(
            "clear-no-effects",
            self.runtime(&self.main).args(["artisan", "view:clear"]),
            true,
        );
        assert_eq!(fs::read(&self.marker).unwrap(), before);
        self.run(
            "self-test-after-clear",
            self.runtime(&self.main).arg("self-test"),
            true,
        );
        let path = self.deploy.join("resources/views/proof.blade.html");
        let original = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("{original}<!--html-change-->")).unwrap();
        self.cache("html-only-cache", true);
        for (name, changed) in [
            (
                "changed",
                original.replace("let total: i64", "let total: u64"),
            ),
            (
                "added",
                format!(r#"{original}@rust context.set("new",1); @endrust"#),
            ),
        ] {
            fs::write(&path, changed).unwrap();
            assert!(
                self.cache(&format!("reject-{name}"), false)
                    .contains("重新构建")
            );
        }
        fs::write(path, original).unwrap();
        let branch = self.deploy.join("resources/views/branch.blade.html");
        let original = fs::read_to_string(&branch).unwrap();
        let start = original.find("@rust").unwrap();
        let end = start + original[start..].find("@endrust").unwrap() + 8;
        fs::write(
            &branch,
            format!(
                "{}{}{}",
                &original[..start],
                &original[end..],
                &original[start..end]
            ),
        )
        .unwrap();
        self.cache("reject-reordered", false);
        fs::write(branch, original).unwrap();
    }
    fn verify_rebuilds(&self) {
        let old = self
            .deploy
            .join(format!("main-before-rebuild{}", env::consts::EXE_SUFFIX));
        fs::copy(&self.main, &old).unwrap();
        let invalid = self.consumer.join("resources/views/invalid.blade.html");
        for (name, body, diagnostic) in [
            ("type", r#"let value: u32 = "invalid";"#, "error[E0308]"),
            (
                "borrow",
                r#"let s=String::from("x"); let moved=s; context.set("v",s);"#,
                "error[E0382]",
            ),
            (
                "private",
                "::native_package::private_function();",
                "error[E0603]",
            ),
            ("await", "async {}.await;", "error[E0728]"),
            ("return", r#"return String::from("bad");"#, "error[E0308]"),
            ("syntax", "let = ;", "原生块 1"),
        ] {
            fs::write(&invalid, format!("@rust {body} @endrust")).unwrap();
            let text = self.build(&format!("compile-fail-{name}"), false);
            assert!(
                text.contains(diagnostic) && text.contains("invalid.blade.html"),
                "{name} {:?}",
                self.logs
            );
        }
        fs::write(&invalid, "@rust let value=1;").unwrap();
        assert!(
            self.build("compile-fail-unclosed", false)
                .contains("缺少 @endrust")
        );
        fs::remove_file(invalid).unwrap();
        let dynamic = self.consumer.join("resources/views/new.blade.html");
        fs::write(&dynamic, r#"@rust context.set("x",7); @endrust{{ $x }}"#).unwrap();
        self.build("rebuild-added", true);
        self.resources();
        assert!(
            self.run(
                "old-binary-new-template",
                self.runtime(&old).args(["artisan", "view:cache"]),
                false
            )
            .contains("重新构建")
        );
        self.publish();
        self.cache("new-binary-new-template", true);
        fs::write(&dynamic, r#"@rust context.set("x",8); @endrust{{ $x }}"#).unwrap();
        self.build("rebuild-modified", true);
        self.resources();
        assert!(
            self.cache("old-binary-changed-template", false)
                .contains("重新构建")
        );
        self.publish();
        self.cache("new-binary-changed-template", true);
        fs::remove_file(dynamic).unwrap();
        self.build("rebuild-deleted", true);
        self.publish();
        assert!(
            self.cache("deleted-source-old-deploy-rejected", false)
                .contains("重新构建")
        );
        fs::remove_file(self.deploy.join("resources/views/new.blade.html")).unwrap();
        self.cache("cache-restored", true);
    }

    fn verify_http(&self) {
        let hidden = self.consumer.with_file_name("consumer-hidden");
        fs::rename(&self.consumer, &hidden).unwrap();
        let mut server = live_http::Server::launch(
            self.runtime(&self.main)
                .stderr(fs::File::create(self.logs.join("http-server.log")).unwrap()),
        );
        let get = || server.send("GET", "/native", "text/html", None);
        let ready = get();
        assert_eq!(ready.status(), 200, "{}", ready.body);
        assert!(ready.header("content-type").is_some());
        let request = |n: usize, locale: &str, hello: &str| {
            let name = format!("<user{n}>");
            let reply = server.send_headers(
                "GET",
                "/native",
                "text/html",
                [("X-Name", name.as_str()), ("Accept-Language", locale)],
            );
            assert_eq!(reply.status(), 200);
            assert_eq!(
                reply.body.trim(),
                format!("&lt;&lt;user{n}&gt;:{locale}&gt;|{hello}|nested-local")
            );
        };
        thread::scope(|scope| {
            for n in 0..8 {
                let request = &request;
                scope.spawn(move || {
                    for (locale, hello) in LANGUAGES {
                        request(n, locale, hello);
                    }
                });
            }
        });
        let view = self.deploy.join("resources/views/http.blade.html");
        let original = fs::read_to_string(&view).unwrap();
        for changed in [
            original.replace(
                r#"context.set("message","#,
                r#"context.set("changed_message","#,
            ),
            format!("{original}@rust let new_code=1; @endrust"),
        ] {
            assert_ne!(original, changed);
            fs::write(&view, changed).unwrap();
            assert_eq!(get().status(), 500);
        }
        fs::write(&view, format!("{original}<b>HTML only</b>")).unwrap();
        let refresh = get();
        assert_eq!(refresh.status(), 200);
        assert!(refresh.body.ends_with("<b>HTML only</b>"));
        fs::write(&view, original).unwrap();
        request(99, "en", "Hello");
        #[cfg(unix)]
        assert!(
            Command::new("kill")
                .arg("-TERM")
                .arg(server.child.id().to_string())
                .status()
                .unwrap()
                .success()
        );
        #[cfg(not(unix))]
        server.child.kill().unwrap();
        child::wait(&mut server.child, 15);
        fs::rename(hidden, &self.consumer).unwrap();
    }
}

const LANGUAGES: [(&str, &str); 3] = [("en", "Hello"), ("zh-Hans", "你好"), ("zh-Hant", "您好")];

#[test]
fn native_consumer() {
    let source = source();
    let work = Scratch::new("blade-native");
    let app = Deployment::stage(&source, work.path());
    println!("Blade 验收日志 {}", app.logs.display());
    app.verify_runtime();
    app.verify_rebuilds();
    app.verify_http();
}
