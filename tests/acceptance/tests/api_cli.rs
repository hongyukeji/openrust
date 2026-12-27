//! 用真实导出入口和一次性 Git 仓库验证导出行为，成功路径使用最小库生成 Rustdoc。
use acceptance::{Scratch, source};
use std::{fs, path::PathBuf, process::Command};

const REVISION: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
struct Fixture {
    tmp: Scratch,
    script: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let tmp = Scratch::new("api-cli");
        let relative = "scripts/docs/build_api.py";
        let script = tmp.path().join(relative);
        fs::create_dir_all(script.parent().unwrap()).unwrap();
        fs::copy(source().join(relative), &script).unwrap();
        Self { tmp, script }
    }
    fn command(&self, program: &str) -> Command {
        let mut cmd = Command::new(program);
        cmd.current_dir(self.tmp.path());
        for key in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_COMMON_DIR",
            "GIT_OBJECT_DIRECTORY",
            "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        ] {
            cmd.env_remove(key);
        }
        cmd
    }
    fn checkout(&self) -> String {
        let git = |args: &[&str]| {
            let output = self
                .command("git")
                .args([
                    "-c",
                    "user.name=API test",
                    "-c",
                    "user.email=api@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{args:?} {}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout).unwrap().trim().to_owned()
        };
        git(&["init", "-q"]);
        git(&["add", "."]);
        git(&["commit", "-qm", "fixture"]);
        git(&["rev-parse", "HEAD"])
    }
    fn cli(&self) -> Command {
        let mut cli = self.command(if cfg!(windows) { "py" } else { "python3" });
        if cfg!(windows) {
            cli.arg("-3");
        }
        cli.arg("-B")
            .arg(&self.script)
            .args(["--output", "output", "--target-dir", "target"]);
        cli
    }
    fn reject(&self, args: &[&str], reason: &str) {
        let output = self.cli().args(args).output().unwrap();
        let err = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{err}");
        assert!(err.contains(reason), "{err}");
    }
}
#[test]
fn archive_requires_revision() {
    Fixture::new().reject(&[], "--revision is required");
}
#[test]
fn full_revision_required() {
    Fixture::new().reject(&["--revision", "invalid"], "full Git commit SHA");
}
#[test]
fn existing_output_preserved() {
    let fixture = Fixture::new();
    let output = fixture.tmp.path().join("output");
    fs::create_dir(&output).unwrap();
    let marker = output.join("marker");
    fs::write(&marker, "keep").unwrap();
    fixture.reject(&["--revision", REVISION], "already exists");
    assert_eq!(fs::read_to_string(marker).unwrap(), "keep");
}
#[test]
fn nested_directories_rejected() {
    Fixture::new().reject(
        &["--output", "target/inside", "--revision", REVISION],
        "separate directories",
    );
}
#[test]
fn revision_must_match_head() {
    let fixture = Fixture::new();
    fixture.checkout();
    fixture.reject(&["--revision", REVISION], "checkout's HEAD");
}
#[test]
fn explicit_revision_cannot_bypass_dirty_checkout() {
    let fixture = Fixture::new();
    let revision = fixture.checkout();
    let script = fs::read_to_string(&fixture.script).unwrap();
    fs::write(&fixture.script, format!("{script}\n# dirty\n")).unwrap();
    fixture.reject(&["--revision", &revision], "uncommitted changes");
}
#[test]
fn untracked_source_rejected() {
    let fixture = Fixture::new();
    let revision = fixture.checkout();
    fs::write(fixture.tmp.path().join("untracked.rs"), "// new source\n").unwrap();
    fixture.reject(&["--revision", &revision], "uncommitted changes");
}

#[test]
fn clean_checkout_exports_rustdoc() {
    let fixture = Fixture::new();
    let root = fixture.tmp.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/lib.rs"), "pub struct ApiExample;\n").unwrap();
    fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "# 含中文注释的 Cargo 清单 · Ё\n\
         [workspace]\nmembers = [\"framework\", \"mysql\"]\nresolver = \"3\"\n\
         [package]\nname = \"api-example\"\nversion = \"1.0.0\"\nedition = \"2024\"\n\
         [[bin]]\nname = \"fixture-tool\"\npath = \"src/main.rs\"\n",
    )
    .unwrap();
    fs::create_dir_all(root.join("framework/src")).unwrap();
    fs::write(
        root.join("framework/Cargo.toml"),
        "[package]\nname = \"openrust-framework\"\nversion = \"1.0.0\"\nedition = \"2024\"\n\
         [features]\noptional-api = []\n\
         [dependencies]\nmysql_async = { path = \"../mysql\", default-features = false, features = [\"rustls-tls\"] }\n",
    )
    .unwrap();
    fs::write(
        root.join("framework/src/lib.rs"),
        "#[cfg(feature = \"optional-api\")]\npub struct OptionalApi;\n",
    )
    .unwrap();
    fs::create_dir_all(root.join("mysql/src")).unwrap();
    fs::write(
        root.join("mysql/Cargo.toml"),
        "[package]\nname = \"mysql_async\"\nversion = \"1.0.0\"\nedition = \"2024\"\n\
         [features]\ndefault = [\"native-tls-tls\"]\nnative-tls-tls = []\nrustls-tls = []\nnightly = []\n",
    )
    .unwrap();
    fs::write(
        root.join("mysql/src/lib.rs"),
        "#[cfg(any(feature = \"native-tls-tls\", feature = \"nightly\"))]\n\
         compile_error!(\"only the framework's driver selection may be documented\");\n\
         #[cfg(feature = \"rustls-tls\")]\npub struct ClientIdentity;\n",
    )
    .unwrap();
    assert!(
        fixture
            .command("rustup")
            .args(["run", "1.99.0", "cargo", "generate-lockfile", "--offline"])
            .status()
            .unwrap()
            .success()
    );
    let revision = fixture.checkout();
    let output = fixture.cli().env("PYTHONUTF8", "0").output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let exported = root.join("output");
    let info: serde_json::Value =
        serde_json::from_slice(&fs::read(exported.join("build-info.json")).unwrap()).unwrap();
    assert_eq!(info["revision"], revision);
    assert!(info["source_sha256"]["src/lib.rs"].is_string());
    assert_eq!(
        info["feature_overrides"]["mysql_async"],
        serde_json::json!(["rustls-tls"])
    );
    assert!(
        fs::read_to_string(exported.join("index.html"))
            .unwrap()
            .contains("api_example/index.html")
    );
    assert!(
        exported
            .join("api_example/struct.ApiExample.html")
            .is_file()
    );
    assert!(
        exported
            .join("openrust_framework/struct.OptionalApi.html")
            .is_file()
    );
    assert!(
        exported
            .join("mysql_async/struct.ClientIdentity.html")
            .is_file()
    );
    assert!(!exported.join("fixture_tool/index.html").exists());
}
