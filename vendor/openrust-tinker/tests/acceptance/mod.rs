//! 只运行与仓库固定补丁匹配的真实引擎。项目应用由当前工具链从干净快照构建。
use acceptance::{Scratch, source, target_dir};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    sync::LazyLock,
};
#[path = "../../../../tests/support/child.rs"]
mod child;
static MAIN: LazyLock<PathBuf> = LazyLock::new(|| {
    let root = source();
    // 分开应用与动态库构建工作流时，可复用同一快照刚构建的应用。
    if let Some(binary) = env::var_os("TEST_TINKER_ARTISAN") {
        let binary = PathBuf::from(binary).canonicalize().unwrap();
        let tmp = root
            .ancestors()
            .find(|p| p.ends_with("target/tmp"))
            .unwrap();
        let executable = format!("main{}", env::consts::EXE_SUFFIX);
        assert!(
            binary.is_file()
                && binary.starts_with(tmp)
                && ["debug", "release"]
                    .iter()
                    .any(|profile| binary.ends_with(Path::new(profile).join(&executable))),
            "{binary:?}"
        );
        binary
    } else {
        acceptance::build(&root, &["tinker"])
    }
});
const MANIFEST: &str = "[workspace]\nresolver = \"3\"\nmembers = [\"eval\"]\n";
fn engine() -> PathBuf {
    let _ = source();
    PathBuf::from(
        env::var_os("TEST_TINKER_ENGINE").expect("请指定固定补丁版本的 TEST_TINKER_ENGINE"),
    )
    .canonicalize()
    .unwrap()
}
fn evidence(name: &str) -> PathBuf {
    let path = target_dir()
        .parent()
        .unwrap()
        .join("tinker-evidence")
        .join(format!("{name}-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&path).unwrap();
    eprintln!("验收记录 {}", path.display());
    path
}
fn markers(root: &Path, name: &str) -> Vec<PathBuf> {
    let mut all = Vec::new();
    for f in fs::read_dir(root).unwrap() {
        let f = f.unwrap();
        if f.file_name() == name {
            all.push(f.path());
        } else if f.file_type().unwrap().is_dir() {
            all.extend(markers(&f.path(), name));
        }
    }
    all
}
// Unix 验收为生成的应用动态库补充搜索路径。Windows 验证兼容引擎自己的路径设置。
fn runtime(command: &mut Command) {
    if cfg!(windows) {
        return;
    }
    let var = if cfg!(target_os = "macos") {
        "DYLD_LIBRARY_PATH"
    } else {
        "LD_LIBRARY_PATH"
    };
    let out = Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .args(["--print", "target-libdir"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let dir = PathBuf::from(String::from_utf8(out.stdout).unwrap().trim());
    assert!(dir.is_dir(), "{dir:?}");
    let mut dirs = vec![dir];
    // Evcxr 使用显式目标构建应用适配库。
    let host = Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .args(["--print", "host-tuple"])
        .output()
        .unwrap();
    assert!(host.status.success(), "{host:?}");
    dirs.push(
        target_dir()
            .join(String::from_utf8(host.stdout).unwrap().trim())
            .join("debug/deps"),
    );
    if let Some(old) = env::var_os(var) {
        dirs.extend(env::split_paths(&old));
    }
    command.env(var, env::join_paths(dirs).unwrap());
}
fn cli(root: &Path) -> Command {
    let mut cmd = Command::new(&*MAIN);
    runtime(&mut cmd);
    cmd.current_dir(root)
        .args(["artisan", "tinker"])
        .env("APP_BASE_PATH", root)
        .env("CARGO_NET_OFFLINE", "true");
    cmd
}
fn capture(
    cmd: &mut Command,
    logs: &Path,
    name: &str,
    input: &str,
    timeout: u64,
) -> (i32, String, String) {
    let stdin = logs.join(format!("{name}.in"));
    fs::write(&stdin, input).unwrap();
    let out = logs.join(format!("{name}.out"));
    let err = logs.join(format!("{name}.err"));
    let mut process = cmd
        .stdin(fs::File::open(stdin).unwrap())
        .stdout(fs::File::create(&out).unwrap())
        .stderr(fs::File::create(&err).unwrap())
        .spawn()
        .unwrap();
    let status = child::wait(&mut process, timeout);
    (
        status.code().expect("子进程被信号终止"),
        fs::read_to_string(out).unwrap(),
        fs::read_to_string(err).unwrap(),
    )
}
fn execute(artisan: bool) {
    let logs = evidence(if artisan { "artisan" } else { "engine" });
    let engine = engine();
    for (name, code, expected) in [
        ("expression", "21 * 2", 0),
        ("compiler-error", r#"let n: u32 = "invalid";"#, 1),
        ("panic", r#"panic!("probe");"#, 1),
        (
            "handled-panic",
            r#"assert!(std::panic::catch_unwind(|| panic!("handled")).is_err());"#,
            0,
        ),
        ("propagated-error", r#"std::fs::read("missing-file")?;"#, 1),
        ("ordinary-stderr", r#"eprintln!("ordinary diagnostic");"#, 0),
        (
            "startup-panic",
            r#"std::fs::write("unexpected.txt", "ran").unwrap();"#,
            1,
        ),
        ("worker-exit-zero", "std::process::exit(0)", 1),
        (
            "stdout-marker",
            r#"println!("{}{}", char::from(0x91_u8), char::from(0x92_u8));"#,
            0,
        ),
        (
            "side-effect-panic",
            r#"use std::io::Write;
std::fs::OpenOptions::new().create(true).append(true).open("evidence.txt").unwrap().write_all(b"once\n").unwrap();
panic!("after-write");"#,
            1,
        ),
    ] {
        let tmp = Scratch::new(name);
        let dir = tmp.path();
        fs::create_dir(dir.join("eval")).unwrap();
        fs::create_dir(dir.join("config")).unwrap();
        fs::write(dir.join("Cargo.toml"), MANIFEST).unwrap();
        if name == "startup-panic" {
            fs::write(
                dir.join("config/prelude.rs"),
                "panic!(\"startup failed\");\n",
            )
            .unwrap();
        }
        let mut cmd = if artisan {
            let mut c = cli(dir);
            c.arg("--workspace").arg(dir).arg("--engine").arg(&engine);
            c
        } else {
            let mut c = Command::new(&engine);
            runtime(&mut c);
            c.args(["--disable-readline", "--opt", "0"]);
            c
        };
        cmd.current_dir(dir)
            .env("APP_BASE_PATH", dir)
            .env("CARGO_NET_OFFLINE", "true")
            .env("EVCXR_TMPDIR", dir.join("eval"))
            .env("EVCXR_CONFIG_DIR", dir.join("config"))
            .args(["--execute", code]);
        let (status, out, err) = capture(&mut cmd, &logs, name, "", 120);
        assert_eq!(status, expected, "{name}: {out} {err}");
        match name {
            "expression" => assert!(out.lines().any(|line| line.trim() == "42"), "{out}"),
            "ordinary-stderr" => assert!(err.contains("ordinary diagnostic"), "{err}"),
            "startup-panic" => assert!(markers(dir, "unexpected.txt").is_empty()),
            "stdout-marker" => assert!(out.contains("\u{91}\u{92}"), "{out}"),
            "side-effect-panic" => {
                let [file]: [PathBuf; 1] = markers(dir, "evidence.txt").try_into().unwrap();
                assert_eq!(fs::read(file).unwrap(), b"once\n");
            }
            _ => {}
        }
        eprintln!("{name} exit {status}");
    }
}
#[test]
fn engine_execute() {
    execute(false)
}
#[test]
fn artisan_execute() {
    execute(true)
}
#[test]
fn workspace() {
    let logs = evidence("workspace");
    let temp = Scratch::new("tinker-workspace");
    let app = temp.path();
    let config = app.join("storage/framework/tinker");
    fs::create_dir_all(&config).unwrap();
    fs::write(app.join("Cargo.toml"),"[package]\nname = \"example\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[patch.crates-io]\ntinker-local-probe = { path = \"vendor/local-probe\" }\n").unwrap();
    let dep = app.join("vendor/local-probe");
    fs::create_dir_all(dep.join("src")).unwrap();
    fs::write(
        dep.join("Cargo.toml"),
        "[package]\nname = \"tinker-local-probe\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    fs::write(dep.join("src/lib.rs"), "pub const VALUE: i32 = 39;\n").unwrap();
    fs::write(
        config.join("init.evcxr"),
        ":dep tinker-local-probe = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(
        config.join("prelude.rs"),
        "let initial: i32 = tinker_local_probe::VALUE;\n",
    )
    .unwrap();
    let cleanup = || {
        assert!(
            fs::read_dir(app.join("target/tmp/tinker"))
                .unwrap()
                .next()
                .is_none()
        )
    };
    let engine = engine();
    for n in [3, 4] {
        let line = format!("println!(\"PRELUDE={{}}\", initial + {n});");
        let (status, out, err) = capture(
            cli(app).arg("--engine").arg(&engine).arg("--plain"),
            &logs,
            &format!("session-{n}"),
            &format!("{line}\n:quit\n"),
            120,
        );
        assert_eq!(status, 0, "{err}");
        assert!(
            out.lines()
                .any(|s| s.ends_with(&format!("PRELUDE={}", 39 + n))),
            "{out}"
        );
        cleanup();
    }
    let history = fs::read_to_string(config.join("history.txt")).unwrap();
    for n in [3, 4] {
        assert_eq!(
            history
                .matches(&format!("println!(\"PRELUDE={{}}\", initial + {n});"))
                .count(),
            1
        );
    }
    let (status, out, err) = capture(
        cli(app)
            .arg("--engine")
            .arg(app.join("missing-engine"))
            .arg("--plain"),
        &logs,
        "missing",
        "",
        20,
    );
    assert_ne!(status, 0);
    assert!((out + &err).contains("missing-engine"));
    cleanup();
}
mod model;
#[cfg(unix)]
#[path = "../../../../tests/support/pty.rs"]
pub mod pty;
#[cfg(unix)]
mod terminal;
