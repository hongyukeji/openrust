use std::{future::Future, sync::Mutex, time::Duration};

use tokio_util::{
    sync::CancellationToken,
    task::{TaskTracker, task_tracker::TaskTrackerToken},
};

#[derive(Default)]
pub(crate) struct BackgroundTasks {
    state: Mutex<Stage>,
    tasks: TaskTracker,
    stopping: CancellationToken,
    shutdown_started: std::sync::OnceLock<tokio::time::Instant>,
    cancellation: CancellationToken,
}

#[derive(Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Running,
    Stopping,
    Closed,
}

impl BackgroundTasks {
    pub(crate) fn admit(&self, committed: bool) -> Option<TaskTrackerToken> {
        let stage = self.state.lock().expect("后台任务状态锁中毒");
        if *stage == Stage::Closed || (*stage == Stage::Stopping && !committed) {
            return None;
        }
        Some(self.tasks.token())
    }

    pub(crate) fn begin(&self) {
        self.shutdown_started.get_or_init(tokio::time::Instant::now);
        let mut stage = self.state.lock().expect("后台任务状态锁中毒");
        if *stage == Stage::Running {
            *stage = Stage::Stopping;
        }
        self.stopping.cancel();
    }

    pub(crate) fn cut_off(&self) {
        self.shutdown_started.get_or_init(tokio::time::Instant::now);
        *self.state.lock().expect("后台任务状态锁中毒") = Stage::Closed;
        self.tasks.close();
        self.stopping.cancel();
        self.cancellation.cancel();
    }

    pub(crate) async fn cancelled(&self) {
        self.cancellation.cancelled().await;
    }

    pub(crate) async fn stopping(&self) {
        self.stopping.cancelled().await;
    }

    pub(crate) fn remaining(&self, timeout: Duration) -> Duration {
        self.shutdown_started
            .get()
            .map_or(timeout, |start| timeout.saturating_sub(start.elapsed()))
    }

    pub(crate) async fn finish(&self, timeout: Duration) {
        self.shutdown_started.get_or_init(tokio::time::Instant::now);
        *self.state.lock().expect("后台任务状态锁中毒") = Stage::Closed;
        self.tasks.close();
        self.stopping.cancel();
        if tokio::time::timeout(timeout, self.tasks.wait())
            .await
            .is_err()
        {
            self.cut_off();
            self.tasks.wait().await;
        }
    }

    pub(crate) async fn run(&self, work: TaskTrackerToken, future: impl Future<Output = ()>) {
        tokio::select! {
            _ = self.cancellation.cancelled() => {},
            _ = future => {},
        }
        drop(work);
    }
}
