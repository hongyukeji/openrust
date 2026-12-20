//! 从正式源码准备独立环境文件测试，可将生成目录交给原生 Windows 单独运行。
use openrust_acceptance::{run, source};
use std::{fs, process::Command};

fn main() {
    let root = source();
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert!(
        args.is_empty() || args == ["--prepare-only"],
        "用法：prepare-environment-file [--prepare-only]"
    );
    let tmp = root.join("target/tmp");
    fs::create_dir_all(&tmp).unwrap();
    assert_eq!(tmp.canonicalize().unwrap(), tmp);
    let stage = tmp.join(format!("environment-file-{}", std::process::id()));
    fs::create_dir(&stage).unwrap();
    let framework = root.join("vendor/openrust-framework");
    let output = Command::new(env!("CARGO"))
        .current_dir(&root)
        .args([
            "tree", "--locked", "-p", "regex", "--depth", "0", "--format", "{p}",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let package = String::from_utf8(output.stdout).unwrap();
    let version = package
        .trim()
        .strip_prefix("regex v")
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();
    let manifest = include_str!("../tests/fixtures/environment-file/Cargo.toml.in")
        .replace("REGEX_VERSION", version);
    fs::write(stage.join("Cargo.toml"), manifest).unwrap();
    fs::create_dir_all(stage.join("src/environment_file")).unwrap();
    fs::create_dir(stage.join("tests")).unwrap();
    fs::copy(
        root.join("tests/fixtures/environment-file/lib.rs"),
        stage.join("src/lib.rs"),
    )
    .unwrap();
    for file in [
        "environment_file.rs",
        "environment_file/document.rs",
        "environment_file/options.rs",
        "environment_file/storage.rs",
    ] {
        fs::copy(
            framework.join("src/config").join(file),
            stage.join("src").join(file),
        )
        .unwrap();
    }
    fs::copy(
        framework.join("tests/environment_file.rs"),
        stage.join("tests/environment_file.rs"),
    )
    .unwrap();
    println!("{}", stage.display());
    if args.is_empty() {
        let result = run(
            Command::new(env!("CARGO")).current_dir(&stage).arg("test"),
            300,
        );
        fs::remove_dir_all(&stage).unwrap();
        assert!(result.success(), "环境文件独立测试失败");
    }
}
