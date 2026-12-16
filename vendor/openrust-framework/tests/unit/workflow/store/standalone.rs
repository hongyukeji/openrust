use super::*;

#[test]
fn wakeups_respect_rescheduling_and_cancellation() {
    let now = Timestamp::from_second(1_800_000_000).unwrap();
    let mut run = RunRecord::new(NewRun::__starting(
        RunId::generate(),
        "test".into(),
        "{}".into(),
        "{}".into(),
        ("database".into(), "default".into()),
        now,
    ));
    assert!(run.accepts_wakeup(Some(now)));
    let later = now.checked_add(std::time::Duration::from_nanos(1)).unwrap();
    run.wake_at = Some(later);
    assert!(!run.accepts_wakeup(Some(now)));
    assert!(run.accepts_wakeup(Some(later)));
    assert!(run.accepts_wakeup(None));
    run.cancel(None, now);
    assert!(!run.accepts_wakeup(None));
    assert!(!run.accepts_wakeup(Some(later)));
}
