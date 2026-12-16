use super::*;

#[test]
fn debug_log_skips_formatting_when_unavailable() {
    ActivityLog::default().record(|| panic!("未开启调试"));
    let (sender, mut receiver) = mpsc::channel(1);
    let log = ActivityLog(Some(sender));
    log.record(|| "first".into());
    log.record(|| panic!("诊断队列已满"));
    assert_eq!(receiver.try_recv().unwrap(), "first");
    drop(receiver);
    log.record(|| panic!("接收端已退出"));
}

#[tokio::test]
async fn cancelled_writer_releases_active_count() {
    let writers = Writers {
        active: AtomicUsize::new(0),
        threshold: 0,
        turns: Semaphore::new(0),
    };
    {
        let mut waiting = std::pin::pin!(writers.write(async { true }));
        assert!(waiting.as_mut().now_or_never().is_none());
        assert_eq!(writers.active.load(Ordering::Relaxed), 1);
    }
    assert_eq!(writers.active.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn slow_writer_yields_its_turn() {
    let writers = Writers {
        active: AtomicUsize::new(0),
        threshold: 0,
        turns: Semaphore::new(1),
    };
    let mut slow = std::pin::pin!(writers.write(std::future::pending()));
    assert!(slow.as_mut().now_or_never().is_none());
    assert_eq!(writers.write(async { true }).now_or_never(), Some(true));
    assert_eq!(writers.active.load(Ordering::Relaxed), 0);
}
