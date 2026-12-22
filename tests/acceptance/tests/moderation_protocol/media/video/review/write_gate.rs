//! 在独立 Worker 的关联 SQL 发出前暂停，允许真实查单先完成写回。
use super::*;
use std::{process::Child, thread, time::Instant};

pub(super) struct WriteGate {
    worker: Child,
    path: PathBuf,
}

impl WriteGate {
    pub(super) fn start(app: &App<'_>, env: &str, queue: &str, pause_retry: bool) -> Self {
        let path = app.root.join(env);
        fs::create_dir(&path).unwrap();
        if pause_retry {
            fs::File::create_new(path.join("pause-retry")).unwrap();
        }
        let output = fs::File::create_new(path.join("worker.log")).unwrap();
        let worker = app
            .cmd()
            .env(env, &path)
            .args(["artisan", "queue:work", "database", queue, "--once"])
            .stdout(output.try_clone().unwrap())
            .stderr(output)
            .spawn()
            .unwrap();
        Self { worker, path }
    }

    fn await_condition(&mut self, label: &str, mut condition: impl FnMut(&mut Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while !condition(self) {
            assert!(Instant::now() < deadline, "等待关联 Worker {label} 超时");
            thread::sleep(Duration::from_millis(20));
        }
    }

    pub(super) fn wait(&mut self, index: usize) {
        let marker = format!("write-{index}");
        self.await_condition(&marker, |gate| {
            assert!(
                gate.worker.try_wait().unwrap().is_none(),
                "关联 Worker 在 {marker} 前退出"
            );
            gate.path.join(&marker).exists()
        });
    }

    pub(super) fn release(&self, index: usize) {
        fs::File::create_new(self.path.join(format!("resume-{index}"))).unwrap();
    }

    pub(super) fn finish(mut self, app: &App<'_>, writes: usize) {
        self.await_condition("退出", |gate| gate.worker.try_wait().unwrap().is_some());
        let log = fs::read_to_string(self.path.join("worker.log")).unwrap();
        app.safe(&log);
        assert!(self.worker.try_wait().unwrap().unwrap().success(), "{log}");
        assert_eq!(
            fs::read_dir(&self.path)
                .unwrap()
                .filter(|entry| entry
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with("write-"))
                .count(),
            writes
        );
    }
}

impl Drop for WriteGate {
    fn drop(&mut self) {
        let _ = self.worker.kill();
        let _ = self.worker.wait();
    }
}
