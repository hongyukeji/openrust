//! 用真实导出入口和一次性 Git 仓库验证导出行为，成功路径使用最小库生成 Rustdoc。
use openrust_acceptance::{Scratch, source};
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
    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\n[package]\nname = \"api-example\"\nversion = \"1.0.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    assert!(
        fixture
            .command("cargo")
            .args(["+1.99.0", "generate-lockfile", "--offline"])
            .status()
            .unwrap()
            .success()
    );
    let revision = fixture.checkout();
    let output = fixture.cli().output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let exported = root.join("output");
    let info = fs::read_to_string(exported.join("build-info.json")).unwrap();
    assert!(info.contains(&revision) && info.contains("src/lib.rs"));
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
}
