//! 两种交付入口只读写本次创建的临时钱包。Foundry 使用无网络、无宿主目录挂载的本地镜像。
#[path = "../../../../tests/support/cargo_artifacts.rs"]
mod artifacts;
use acceptance::{Scratch, source};
use regex::Regex;
use rusqlite::{Connection, OpenFlags};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
const PASSWORD: &str = " wallet acceptance fixture ";
const INPUT: &str = " wallet acceptance fixture \n";
const BOTH: &str = " wallet acceptance fixture \n wallet acceptance fixture \n";
const FOUNDRY: &str = "ghcr.io/foundry-rs/foundry@sha256:3a70bfa9bd2c732a767bb60d12c8770b40e8f9b6cca28efc4b12b1be81c7f28e";

struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn child(cmd: &mut Command, input: &str) -> Process {
    let mut task = Process(cmd.stdin(Stdio::piped()).spawn().unwrap());
    task.0
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    task
}
fn capture(cmd: &mut Command, input: &str, expected: i32, seconds: u64) -> String {
    let temp = Scratch::new("wallet-output");
    let path = temp.path().join("console");
    let output = fs::File::create_new(&path).unwrap();
    cmd.stdout(output.try_clone().unwrap()).stderr(output);
    let mut proc = child(cmd, input);
    let start = Instant::now();
    loop {
        if let Some(status) = proc.0.try_wait().unwrap() {
            assert_eq!(status.code(), Some(expected));
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(seconds), "命令超时");
        thread::sleep(Duration::from_millis(20));
    }
    let text = fs::read_to_string(path).unwrap();
    assert!(!text.contains(PASSWORD));
    text
}
fn field(text: &str, regex: &str) -> String {
    Regex::new(regex).unwrap().captures(text).unwrap()[1].to_owned()
}
fn id(text: &str) -> String {
    field(text, r"任务 ID ([a-f0-9-]{36})")
}
fn address(text: &str) -> String {
    field(text, r"已保存 (0x[0-9a-fA-F]{40})")
}
fn verify_csv(dir: &Path, task: &str, expected: &str) {
    let path = dir.join(format!("{task}.csv"));
    assert_eq!(
        fs::read_dir(dir)
            .unwrap()
            .map(|f| f.unwrap().path())
            .collect::<Vec<_>>(),
        std::slice::from_ref(&path)
    );
    let data = fs::read_to_string(path).unwrap();
    let mut rows = data.lines();
    assert_eq!(rows.next(), Some("address,private_key"));
    let (public, private) = rows.next().unwrap().split_once(',').unwrap();
    assert!(rows.next().is_none());
    assert_eq!(public, expected);
    assert!(Regex::new("^0x[0-9a-f]{64}$").unwrap().is_match(private));
    let derived = capture(
        Command::new("docker").args([
            "run",
            "--rm",
            "--pull=never",
            "--network",
            "none",
            "-i",
            "--entrypoint",
            "sh",
            FOUNDRY,
            "-c",
            r#"read -r key && exec cast wallet address "$key""#,
        ]),
        &format!("{private}\n"),
        0,
        30,
    );
    assert!(
        expected.eq_ignore_ascii_case(derived.trim()),
        "独立地址验证失败"
    );
}

struct Host {
    binary: PathBuf,
    app: PathBuf,
    storage: PathBuf,
    standalone: bool,
}
impl Host {
    fn db(&self) -> Connection {
        Connection::open_with_flags(self.database(), OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap()
    }
    fn database(&self) -> PathBuf {
        self.storage.join("app/evm-wallet-vanity/vanity.sqlite")
    }
    fn read(&self, key: &str) -> (i64, i64) {
        self.db()
            .query_row("SELECT cursor,saved FROM tasks WHERE id=?1", [key], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap()
    }
    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.binary);
        cmd.env("APP_LOCALE", "zh-Hans")
            .env("APP_BASE_PATH", &self.app)
            .env("APP_STORAGE_PATH", &self.storage);
        for name in ["PREFIX", "SUFFIX", "EXCLUDE", "EXCLUDE_MIDDLE"] {
            cmd.env_remove(format!("EVM_WALLET_VANITY_{name}"));
        }
        if !self.standalone {
            cmd.args(["artisan", "evm:wallet:vanity"]);
        }
        cmd
    }
    fn run(&self, args: &[&str], password: Option<&str>, code: i32) -> String {
        let mut cmd = self.command();
        cmd.args(args);
        if password.is_some() {
            cmd.arg("--password");
        }
        capture(&mut cmd, password.unwrap_or_default(), code, 45)
    }
    fn estimate(&self) {
        fs::create_dir(&self.app).unwrap();
        let dotenv = self.app.join(".env");
        let test = |options: &[&str], status| self.run(options, None, status);
        assert!(test(&["--estimate"], 0).contains("单次命中概率 1e0"));
        fs::write(&dotenv, "EVM_WALLET_VANITY_PREFIX=88\n").unwrap();
        assert!(test(&["--estimate"], 0).contains("2.560000e2"));
        fs::write(&dotenv,"EVM_WALLET_VANITY_PREFIX=888888\nEVM_WALLET_VANITY_SUFFIX=888888\nEVM_WALLET_VANITY_EXCLUDE=4,7,a\nEVM_WALLET_VANITY_EXCLUDE_MIDDLE=7\n").unwrap();
        let check = |args: &[&str], expected: [&str; 3]| {
            assert_eq!(test(args, 0).lines().take(3).collect::<Vec<_>>(), expected)
        };
        check(
            &["--estimate"],
            ["前缀 \"888888\"", "后缀 \"888888\"", "中间禁用 \"4,7,a\""],
        );
        check(
            &["--estimate", "--prefix=88", "--suffix=", "--exclude="],
            ["前缀 \"88\"", "后缀 \"\"", "中间禁用 \"\""],
        );
        assert!(
            test(&["--estimate", "--prefix=", "--suffix=", "--exclude="], 0)
                .contains("单次命中概率 1e0")
        );
        assert!(
            test(&["--estimate", "--exclude-middle=7"], 2)
                .contains("无法识别的参数: --exclude-middle")
        );
        fs::write(
            &dotenv,
            "EVM_WALLET_VANITY_PREFIX=88\nEVM_WALLET_VANITY_EXCLUDE_MIDDLE=7\n",
        )
        .unwrap();
        assert!(test(&["--estimate"], 0).contains("中间禁用 \"\""));
        assert!(test(&["--rule=debug", "--estimate"], 2).contains("无法识别的参数: --rule"));
    }
}

fn checkpoint(host: &Host) {
    let pattern = format!("--prefix={}", "0".repeat(40));
    let paused = host.run(
        &[&pattern, "--threads=1", "--max-runtime=1s"],
        Some(BOTH),
        0,
    );
    let key = id(&paused);
    let (first, saved) = host.read(&key);
    assert!(first > 0 && saved == 0);
    let lines = paused.lines().collect::<Vec<_>>();
    let [.., status, speed, checked, stored, elapsed] = lines.as_slice() else {
        panic!("缺少断点统计")
    };
    assert_eq!(*status, "已暂停并保存断点");
    assert!(Regex::new(r"^平均速度 \d+ 个/秒$").unwrap().is_match(speed));
    assert_eq!(*checked, format!("已检查 {first}"));
    assert_eq!(*stored, "已保存 0");
    assert!(
        Regex::new(r"^用时 \d{2,}:\d{2}:\d{2}$")
            .unwrap()
            .is_match(elapsed)
    );
    let resume = format!("--resume={key}");
    let mut cmd = host.command();
    cmd.args([
        &resume,
        "--threads=2",
        "--checkpoint-interval=1s",
        "--password",
    ])
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x200);
    }
    let mut active = child(&mut cmd, INPUT);
    let start = Instant::now();
    while host.read(&key).0 <= first {
        assert!(
            start.elapsed() < Duration::from_secs(25) && active.0.try_wait().unwrap().is_none()
        );
        thread::sleep(Duration::from_millis(100));
    }
    let durable = host.read(&key).0;
    let locked = host.run(&[&resume, "--max-runtime=1s"], Some(INPUT), 1);
    assert!(locked.contains("另一个进程"));
    active.0.kill().unwrap();
    let killed = Instant::now();
    while active.0.try_wait().unwrap().is_none() {
        assert!(killed.elapsed() < Duration::from_secs(15));
        thread::sleep(Duration::from_millis(20));
    }
    assert!(host.read(&key).0 >= durable);
    host.run(
        &[&resume, "--threads=1", "--max-runtime=1s"],
        Some(INPUT),
        0,
    );
    assert!(host.read(&key).0 > durable);
    host.db().execute_batch("CREATE TRIGGER reject_wallet BEFORE INSERT ON wallets BEGIN SELECT RAISE(ABORT, 'acceptance fixture'); END").unwrap();
    let failed = host.run(&["--prefix=88", "--count=1"], Some(BOTH), 1);
    let replay = id(&failed);
    assert!(failed.contains("最近成功位置: 0"));
    assert_eq!(host.read(&replay), (0, 0));
    host.db()
        .execute_batch("DROP TRIGGER reject_wallet")
        .unwrap();
    let tmp = Scratch::new("wallet-backup");
    let restored = Host {
        storage: tmp.path().join("restored"),
        app: host.app.clone(),
        binary: host.binary.clone(),
        standalone: host.standalone,
    };
    fs::create_dir_all(restored.database().parent().unwrap()).unwrap();
    host.db()
        .backup(
            rusqlite::MAIN_DB,
            restored.database(),
            rusqlite::backup::NO_PROGRESS,
        )
        .unwrap();
    let run = |site: &Host, threads: &str| {
        address(&site.run(&[&format!("--resume={replay}"), threads], Some(INPUT), 0))
    };
    let expected = run(host, "--threads=2");
    assert!(expected.starts_with("0x88"));
    assert_eq!(host.read(&replay).1, 1);
    assert_eq!(run(&restored, "--threads=1"), expected);
    let path = tmp.path().join("backup.sqlite");
    host.db()
        .backup(rusqlite::MAIN_DB, &path, rusqlite::backup::NO_PROGRESS)
        .unwrap();
    let copy = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert_eq!(
        copy.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
    assert_eq!(
        copy.query_row("SELECT count(*) FROM wallets", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        host.db()
            .execute("UPDATE tasks SET version=999 WHERE id=?1", [&key])
            .unwrap(),
        1
    );
    let before = host.read(&key);
    assert!(host.run(&[&resume], Some(INPUT), 1).contains("算法版本"));
    assert_eq!(host.read(&key), before);
}
fn verify(binary: PathBuf, standalone: bool) {
    let tmp = Scratch::new("wallet-contract");
    let mut host = Host {
        binary,
        standalone,
        app: tmp.path().join("dotenv-app"),
        storage: tmp.path().join("storage"),
    };
    host.estimate();
    host.app = source();
    assert!(
        host.run(&["--prefix=88", "--estimate"], None, 0)
            .contains("2.560000e2")
    );
    assert!(!host.database().exists());
    assert!(
        host.run(&["--prefix=88", "--estimate", "--count=1"], None, 2)
            .contains("参数冲突: --estimate --count")
    );
    assert!(!host.database().exists());
    let args = ["--prefix=88", "--count=1"];
    let output = host.run(&args, Some(BOTH), 0);
    let task = id(&output);
    let expected = address(&output);
    assert!(expected.starts_with("0x88"));
    let export = tmp.path().join("export");
    let options = [
        format!("--export={task}"),
        format!("--output={}", export.display()),
    ];
    let options = options.each_ref().map(String::as_str);
    for attempt in [
        None,
        Some("incorrect\n"),
        Some("wallet acceptance fixture\n"),
    ] {
        host.run(&options, attempt, 1);
    }
    assert!(!export.exists());
    for _ in 0..2 {
        host.run(&options, Some(INPUT), 0);
    }
    verify_csv(&export, &task, &expected);
    let resume = format!("--resume={task}");
    for attempt in [None, Some("incorrect\n")] {
        host.run(&[&resume], attempt, 1);
    }
    assert!(host.run(&[&resume], Some(INPUT), 0).contains("任务已完成"));
    checkpoint(&host);
    host.run(&["--prefix=8", "--count=0"], None, 1);
    let unlimited = host.run(
        &["--prefix=8", "--suffix=", "--exclude=", "--max-runtime=2s"],
        Some(BOTH),
        0,
    );
    let task = id(&unlimited);
    let (cursor, saved) = host.read(&task);
    assert!(cursor > 0 && saved > 1);
    host.run(
        &[&format!("--resume={task}"), "--max-runtime=2s"],
        Some(INPUT),
        0,
    );
    assert!(host.read(&task).1 > saved);
    for attempt in ["", "\n", "\nnot-empty\n"] {
        host.run(&args, Some(attempt), 1);
    }
    let blank = host.run(&args, None, 0);
    let task = id(&blank);
    assert!(
        host.run(&[&format!("--resume={task}")], None, 0)
            .contains("任务已完成")
    );
    let output = tmp.path().join("blank-export");
    host.run(
        &[
            &format!("--export={task}"),
            &format!("--output={}", output.display()),
        ],
        None,
        0,
    );
    verify_csv(&output, &task, &address(&blank));
}
#[test]
fn artisan_and_standalone() {
    verify(acceptance::build(&source(), &["evm-wallet-vanity"]), false);
    let bin = artifacts::binary(
        &artifacts::build(&[
            "build",
            "-p",
            "openrust-evm-wallet-vanity",
            "--features",
            "standalone",
            "--bin",
            "evm-wallet-vanity",
        ]),
        "evm-wallet-vanity",
    );
    verify(bin, true);
}
