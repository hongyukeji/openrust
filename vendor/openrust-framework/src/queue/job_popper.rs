use std::{
    cell::Cell,
    future::{Future, poll_fn},
    sync::Arc,
    task::Poll,
};

use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::contracts::queue::{Job, Queue};

use super::{QueueFuture, QueueResult};

/// Selects a reservation for a named worker, using its configured connection.
pub type JobPopCallback = Arc<
    dyn for<'a> Fn(JobPopper<'a>, &'a str) -> QueueFuture<'a, QueueResult<Option<Box<dyn Job>>>>
        + Send
        + Sync,
>;

pub(super) type WorkerReservationGuard =
    Arc<dyn Fn() -> QueueFuture<'static, QueueResult<bool>> + Send + Sync>;

tokio::task_local! {
    static RESERVATION_GUARD: WorkerReservationGuard;
    static WORKER_RESERVATION: WorkerReservation;
}

struct WorkerReservation {
    claims: Cell<usize>,
    shutdown: CancellationToken,
    deadline: Option<Instant>,
}

pub(crate) fn reservation_stopped() -> bool {
    WORKER_RESERVATION
        .try_with(|state| {
            state.shutdown.is_cancelled()
                || state
                    .deadline
                    .is_some_and(|deadline| Instant::now() >= deadline)
        })
        .unwrap_or(false)
}

pub(crate) async fn complete_claim<T>(claim: impl Future<Output = T>) -> T {
    struct Claim;
    impl Drop for Claim {
        fn drop(&mut self) {
            let _ = WORKER_RESERVATION.try_with(|state| state.claims.set(state.claims.get() - 1));
        }
    }
    let _claim = WORKER_RESERVATION
        .try_with(|state| state.claims.set(state.claims.get() + 1))
        .ok()
        .map(|()| Claim);
    claim.await
}

/// 先交付已就绪的领取结果。底层已开始变更任务所有权时，等待领取完成。
pub(super) async fn poll_reservation<T>(
    reservation: impl Future<Output = T>,
    shutdown: &CancellationToken,
    deadline: Option<Instant>,
) -> Result<T, super::WorkerStopReason> {
    use super::WorkerStopReason;

    let mut reservation = std::pin::pin!(reservation);
    let mut stop = std::pin::pin!(shutdown.cancelled());
    let mut elapsed = std::pin::pin!(async move {
        match deadline {
            Some(deadline) => tokio::time::sleep_until(deadline).await,
            None => std::future::pending().await,
        }
    });
    let mut reason = None;
    WORKER_RESERVATION
        .scope(
            WorkerReservation {
                claims: Cell::new(0),
                shutdown: shutdown.clone(),
                deadline,
            },
            poll_fn(|context| {
                if let Poll::Ready(result) = reservation.as_mut().poll(context) {
                    return Poll::Ready(Ok(result));
                }
                if reason.is_none() {
                    if stop.as_mut().poll(context).is_ready() {
                        reason = Some(WorkerStopReason::Interrupted);
                    } else if elapsed.as_mut().poll(context).is_ready() {
                        reason = Some(WorkerStopReason::MaxTimeExceeded);
                    }
                }
                if let Some(reason) = reason
                    && WORKER_RESERVATION.with(|state| state.claims.get() == 0)
                {
                    return Poll::Ready(Err(reason));
                }
                Poll::Pending
            }),
        )
        .await
}

/// Redis 等待结束及领取成功后，重新核对当前 Worker 能否领取任务。
#[cfg(feature = "redis")]
pub(super) async fn may_resume_reservation() -> QueueResult<bool> {
    match RESERVATION_GUARD.try_with(|guard| guard()) {
        Ok(check) => check.await,
        Err(_) => Ok(true),
    }
}

/// Reserves a job using the current worker's polling limits.
pub struct JobPopper<'a> {
    connection: &'a dyn Queue,
    immediate: bool,
    deadline: Option<Instant>,
    reservation_guard: Option<&'a WorkerReservationGuard>,
}

impl<'a> JobPopper<'a> {
    pub(super) fn new(
        connection: &'a dyn Queue,
        immediate: bool,
        deadline: Option<Instant>,
        reservation_guard: Option<&'a WorkerReservationGuard>,
    ) -> Self {
        Self {
            connection,
            immediate,
            deadline,
            reservation_guard,
        }
    }

    /// Reserves a job on the given queue, or on the connection's default queue.
    pub async fn pop(&self, queue: Option<&str>) -> QueueResult<Option<Box<dyn Job>>> {
        if self.immediate {
            return self.pop_now(queue).await;
        }
        let pop = if let Some(deadline) = self.deadline {
            let wait = deadline.saturating_duration_since(Instant::now());
            self.connection.pop_within(queue, wait)
        } else {
            self.connection.pop(queue)
        };
        if let Some(guard) = self.reservation_guard {
            RESERVATION_GUARD.scope(Arc::clone(guard), pop).await
        } else {
            pop.await
        }
    }

    /// Checks a queue for an available job without waiting.
    pub async fn pop_now(&self, queue: Option<&str>) -> QueueResult<Option<Box<dyn Job>>> {
        let pop = self.connection.pop_now(queue);
        if let Some(guard) = self.reservation_guard {
            RESERVATION_GUARD.scope(Arc::clone(guard), pop).await
        } else {
            pop.await
        }
    }
}
