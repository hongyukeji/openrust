use tokio::sync::watch;

tokio::task_local! {
    static SCOPES: Vec<watch::Sender<()>>;
}

/// 通道不传值；最后一个提交任务结束时，发送端随任务一起释放。
pub(crate) struct PendingCommits(watch::Receiver<()>);

impl PendingCommits {
    pub(crate) fn track<F: Future>(work: F) -> (Self, impl Future<Output = F::Output>) {
        let (sender, receiver) = watch::channel(());
        let mut scopes = SCOPES.try_with(Clone::clone).unwrap_or_default();
        scopes.push(sender);
        (Self(receiver), SCOPES.scope(scopes, work))
    }

    pub(crate) async fn finished(&mut self) {
        let _ = self.0.changed().await;
    }
}

/// 在启动独立任务前捕获所有外层作用域，包含提交后回调发起的新提交。
pub(super) fn inherit<F: Future>(work: F) -> impl Future<Output = F::Output> {
    let scopes = SCOPES.try_with(Clone::clone).unwrap_or_default();
    SCOPES.scope(scopes, work)
}
