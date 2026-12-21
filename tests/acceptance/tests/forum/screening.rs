//! 独占宿主中注册本地内容审核驱动，用文件握手精确控制人工操作发生的时点。
use super::{Host, Session, build, host::HostFile, source};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

pub(super) struct Fixture<'a> {
    host: &'a Host,
    binary: PathBuf,
}
impl<'a> Fixture<'a> {
    pub(super) fn build(host: &'a Host, original: &Path) -> Self {
        assert!(
            host.artisan(original, &["help", "forum:screen"])
                .contains("revision")
        );
        let path = source().join("app/providers/app_service_provider.rs");
        let text = fs::read_to_string(&path).unwrap();
        let _guard = HostFile::edit(path, &[(&text, include_str!("screening_provider.rs"))]);
        let binary = build(
            &source(),
            &["admin", "blog", "cms", "forum", "content-moderation"],
        );
        assert!(
            host.artisan(&binary, &["help", "forum:screen"])
                .contains("revision")
        );
        Self { host, binary }
    }
    fn command(&self, kind: &str, id: u64, rev: u64, expected: &str, advice: &str) -> Command {
        let mut cmd = self.host.command(&self.binary);
        cmd.env("EXPECTED_TEXT", expected)
            .env("ADVICE", advice)
            .args([
                "artisan",
                "forum:screen",
                kind,
                &id.to_string(),
                &rev.to_string(),
            ]);
        cmd
    }
    pub(super) fn check(
        &self,
        kind: &str,
        id: u64,
        rev: u64,
        expected: &str,
        advice: &str,
        success: bool,
    ) {
        let result = self
            .command(kind, id, rev, expected, advice)
            .output()
            .unwrap();
        let msg = format!(
            "{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(result.status.success(), success, "{msg}");
        assert!(
            msg.contains(if success {
                advice
            } else if advice == "partial" {
                "未覆盖完整文本"
            } else {
                "已有机审建议"
            }),
            "{msg}"
        );
    }
    pub(super) fn advice(&self, user: &mut Session, path: &str, id: u64, expected: Value) {
        let row = user.call("GET", &format!("{path}/{id}"), Value::Null, 200);
        assert_eq!(row.get("screening"), Some(&expected), "{row}");
    }
    // 在队列已领取批任务且尚未写入业务表时终止真实 Worker。
    pub(super) fn interrupt(&self, batch: &str) {
        let marker = self.host.root.join("review-reserved");
        assert!(!marker.exists());
        let mut child = self
            .host
            .command(&self.binary)
            .env("QUEUE_CONNECTION", "database")
            .env("DB_QUEUE_RETRY_AFTER", "3")
            .env("FORUM_PAUSE_REVIEW", "1")
            .args([
                "artisan",
                "queue:work",
                "database",
                "--once",
                "--tries=1",
                "--timeout=2",
                "--memory=256",
            ])
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        while fs::read_to_string(&marker).as_deref().ok() != Some(batch) {
            if child.try_wait().unwrap().is_some() || start.elapsed() > Duration::from_secs(12) {
                let _ = child.kill();
                panic!("未收到任务领取信号 {:?}", child.wait().unwrap());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        child.kill().unwrap();
        assert!(!child.wait().unwrap().success());
        assert_eq!(
            self.host
                .db
                .column("SELECT attempts FROM jobs WHERE reserved_at IS NOT NULL"),
            ["1"]
        );
    }
    pub(super) fn waiting(&self, kind: &str, id: u64, rev: u64, expected: &str) -> Waiting {
        let root = self.host.root.clone();
        for name in ["started", "release"] {
            if root.join(name).exists() {
                fs::remove_file(root.join(name)).unwrap();
            }
        }
        let mut child = self
            .command(kind, id, rev, expected, "wait")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let start = Instant::now();
        while !root.join("started").exists() {
            if child.try_wait().unwrap().is_some() || start.elapsed() > Duration::from_secs(12) {
                let _ = child.kill();
                panic!("驱动未进入等待 {:?}", child.wait_with_output().unwrap());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Waiting { child, root }
    }
}
pub(super) struct Waiting {
    child: Child,
    root: PathBuf,
}
impl Waiting {
    pub(super) fn discard(self) {
        fs::write(self.root.join("release"), b"").unwrap();
        let result = self.child.wait_with_output().unwrap();
        assert!(!result.status.success());
        assert!(
            format!(
                "{}{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            )
            .contains("已丢弃本次建议"),
            "{result:?}"
        );
    }
}
