use std::{future::Future, sync::Mutex, time::Duration};

use tokio_util::{
    sync::CancellationToken,
    task::{TaskTracker, task_tracker::TaskTrackerToken},
};

#[derive(Default)]
pub(crate) struct BackgroundTasks {
    state: Mutex<Stage>,
    tasks: TaskTracker,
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
        let mut stage = self.state.lock().expect("后台任务状态锁中毒");
        if *stage == Stage::Running {
            *stage = Stage::Stopping;
        }
    }

    pub(crate) async fn finish(&self, timeout: Duration) {
        *self.state.lock().expect("后台任务状态锁中毒") = Stage::Closed;
        self.tasks.close();
        if tokio::time::timeout(timeout, self.tasks.wait())
            .await
            .is_err()
        {
            self.cancellation.cancel();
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
