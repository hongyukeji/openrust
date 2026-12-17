use std::sync::Mutex;

use tokio::sync::watch;

/// 最外层提交或当前层回滚的结果，与提交后回调是否成功无关。
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TransactionOutcome {
    Committed,
    RolledBack,
    Unknown,
}

/// 观察一次事务尝试或保存点，不持有数据库连接。
#[derive(Clone)]
pub struct TransactionObserver(watch::Receiver<Option<TransactionOutcome>>);

impl std::fmt::Debug for TransactionObserver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TransactionObserver")
            .field("outcome", &self.outcome())
            .finish()
    }
}

impl TransactionObserver {
    pub(super) fn unknown() -> Self {
        Self(watch::channel(Some(TransactionOutcome::Unknown)).1)
    }

    /// 释放保存点后，仍需等待外层事务结束。
    pub fn outcome(&self) -> Option<TransactionOutcome> {
        let closed = self.0.has_changed().is_err();
        (*self.0.borrow()).or_else(|| closed.then_some(TransactionOutcome::Unknown))
    }

    /// 请在被观察的事务之外等待，以免阻止事务结束。
    pub async fn wait(&self) -> TransactionOutcome {
        let mut receiver = self.0.clone();
        let _ = receiver.wait_for(Option::is_some).await;
        receiver.borrow().unwrap_or(TransactionOutcome::Unknown)
    }
}

#[derive(Default)]
pub(super) struct Observers(Mutex<Vec<watch::Sender<Option<TransactionOutcome>>>>);

impl Observers {
    fn senders(&self) -> std::sync::MutexGuard<'_, Vec<watch::Sender<Option<TransactionOutcome>>>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(super) fn observe(&self) -> TransactionObserver {
        let mut senders = self.senders();
        if senders.is_empty() {
            senders.push(watch::Sender::new(None));
        }
        TransactionObserver(senders[0].subscribe())
    }

    pub(super) fn release_into(&self, parent: &Self) {
        parent.senders().append(&mut self.senders());
    }

    pub(super) fn finish(&self, outcome: TransactionOutcome) {
        for sender in self.senders().drain(..) {
            sender.send_replace(Some(outcome));
        }
    }
}
