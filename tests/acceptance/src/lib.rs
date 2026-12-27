use std::{
    env, fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

/// 仅允许构建守卫下的隔离源码。拒绝直接在工作树或已初始化的应用中执行。
pub fn source() -> PathBuf {
    // Cargo 可以跨源码快照复用库制品。以测试进程的目录为准。
    let working = env::current_dir().unwrap().canonicalize().unwrap();
    let source = working
        .ancestors()
        .find(|dir| dir.join("tests/acceptance/Cargo.toml").is_file())
        .expect("请从隔离源码或其验收 crate 运行测试")
        .to_path_buf();
    let target = target_dir();
    let temporary = env::temp_dir().canonicalize().unwrap();
    let scratch = source
        .ancestors()
        .skip(1)
        .find(|dir| dir.ends_with("target/tmp"))
        .expect("用 ./scripts/check --source 指定 target/tmp 下的干净源码");
    assert!(target.starts_with(scratch) && temporary.starts_with(scratch));
    assert!(source.join("Cargo.toml").is_file() && source.join("Cargo.lock").is_file());
    for forbidden in [".git", ".env"] {
        assert!(
            !source.join(forbidden).try_exists().unwrap(),
            "快照已有 {forbidden}"
        );
    }
    source
}

mod host;
pub use host::HostFile;

pub fn target_dir() -> PathBuf {
    PathBuf::from(env::var_os("CARGO_TARGET_DIR").expect("请通过构建守卫运行"))
        .canonicalize()
        .unwrap()
}

pub fn build(source: &Path, features: &[&str]) -> PathBuf {
    let mut command = cargo();
    command.current_dir(source).args([
        "build",
        "--locked",
        "--bin",
        "main",
        "--no-default-features",
    ]);
    if !features.is_empty() {
        command.args(["--features", &features.join(",")]);
    }
    let result = run(&mut command, 300);
    assert!(result.success(), "{result:?}");
    target_dir()
        .join("debug")
        .join(format!("main{}", env::consts::EXE_SUFFIX))
}

/// 进程继承守卫的日志流，避免子进程在填满输出管道后阻塞。
pub fn run(command: &mut Command, seconds: u64) -> ExitStatus {
    let mut child = command.stdin(Stdio::null()).spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("命令超时 {:?}", command.get_program());
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// 在守卫分配的临时目录中创建本次测试独占的工作区。只清理创建成功的目录。
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        assert!(name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
        let root = env::temp_dir().join(format!(
            "{}-{}-{}",
            name,
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        Self(root)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// 安装器可修改清单、配置和业务源码，必须使用独立文件，不能用硬链接。
    pub fn application(&self, source: &Path) -> PathBuf {
        fn copy(from: &Path, to: &Path) {
            std::fs::create_dir(to).unwrap();
            for entry in std::fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                let name = entry.file_name();
                let text = name.to_string_lossy();
                if matches!(text.as_ref(), ".git" | "target" | "node_modules")
                    || (text.starts_with(".env") && text != ".env.example")
                {
                    continue;
                }
                let kind = entry.file_type().unwrap();
                let dest = to.join(&name);
                if kind.is_dir() {
                    copy(&entry.path(), &dest);
                } else if kind.is_file() {
                    std::fs::copy(entry.path(), dest).unwrap();
                }
            }
        }
        let app = self.path().join("app");
        assert!(!app.starts_with(source) || app.starts_with(source.join("target")));
        copy(source, &app);
        app
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            eprintln!("清理 {} 失败：{e}", self.0.display());
        }
    }
}

struct Consumer(PathBuf);
impl Drop for Consumer {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// 在空闲的隔离源码中创建短期集成测试，只删除本次成功创建的文件。
pub fn verify(source: &Path, package: &str, features: &[&str], examples: &[(&str, String)]) {
    verify_with(source, package, features, examples, |_| {});
}

/// 为生成测试配置独立的 Cargo 子进程。
pub fn verify_with(
    source: &Path,
    package: &str,
    features: &[&str],
    examples: &[(&str, String)],
    configure: impl FnOnce(&mut Command),
) {
    let tests = if package == "openrust" {
        source.join("tests")
    } else {
        source.join("vendor").join(package).join("tests")
    };
    let tests = tests.canonicalize().unwrap();
    assert!(tests.starts_with(source));
    let mut targets = Vec::new();
    let mut command = cargo();
    command
        .current_dir(source)
        .args(["test", "--locked", "--no-fail-fast", "-p", package]);
    if !features.is_empty() {
        command.args(["--features", &features.join(",")]);
    }
    for (name, code) in examples {
        let target = format!("{name}_docs_generated");
        let path = tests.join(format!("{target}.rs"));
        let mut file = fs::File::create_new(&path).unwrap();
        targets.push(Consumer(path));
        file.write_all(code.as_bytes()).unwrap();
        command.args(["--test", &target]);
    }
    configure(&mut command);
    assert!(run(&mut command, 600).success(), "{package}: {features:?}");
}
pub mod example;

/// 继承守卫选定的 Cargo、工作流目录和工具链。不要把外层测试 crate 的包信息
/// 传到内层 Cargo，否则 ring 等原生构建脚本会在切换入口时反复失效。
pub fn cargo() -> Command {
    let mut command = Command::new(env!("CARGO"));
    for name in [
        "CARGO_MANIFEST_DIR",
        "CARGO_PKG_NAME",
        "CARGO_PKG_VERSION_MAJOR",
        "CARGO_PKG_VERSION_MINOR",
        "CARGO_PKG_VERSION_PATCH",
        // 正式版也是 Some("")，与直接运行 Cargo 时的 None 不同。
        "CARGO_PKG_VERSION_PRE",
    ] {
        command.env_remove(name);
    }
    command
}

#[cfg(any(feature = "telemetry-tls", feature = "webhook-tls"))]
pub mod tls;
