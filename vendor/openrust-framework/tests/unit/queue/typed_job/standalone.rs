use super::*;

#[test]
fn replaced_error_is_dropped_after_unlocking_attempt() {
    use std::sync::{
        Weak,
        atomic::{AtomicBool, Ordering},
    };

    #[derive(Debug)]
    struct Probe(Weak<Attempt>, Arc<AtomicBool>);

    impl fmt::Display for Probe {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("检查任务结果替换")
        }
    }

    impl std::error::Error for Probe {}

    impl Drop for Probe {
        fn drop(&mut self) {
            if let Some(attempt) = self.0.upgrade() {
                let unlocked = attempt.effects.try_lock().is_ok();
                self.1.store(unlocked, Ordering::SeqCst);
            }
        }
    }

    let attempt = Arc::new(Attempt {
        id: JobId(uuid::Uuid::now_v7()),
        name: "probe",
        connection: "sync".into(),
        queue: "default".into(),
        number: 1,
        batch: None,
        effects: Mutex::default(),
    });
    let unlocked = Arc::new(AtomicBool::new(false));
    attempt.fail(Probe(Arc::downgrade(&attempt), unlocked.clone()));
    attempt.delete();
    assert!(unlocked.load(Ordering::SeqCst));
    assert!(matches!(
        attempt.effects().requested,
        Some(Requested::Delete)
    ));
}
