use super::*;
use std::{ffi::OsString, io::Write as _};

const READY: &[u8] = b"horizon worker ready";

#[test]
#[ignore = "由真实子进程回收测试独立启动"]
fn live_child() {
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(READY).unwrap();
    stdout.flush().unwrap();
    drop(stdout);
    std::thread::sleep(Duration::from_secs(45));
}

async fn start_child() -> InvokedProcess {
    let mut child = Factory::new()
        .command([
            std::env::current_exe().unwrap().into_os_string(),
            OsString::from("--ignored"),
            OsString::from("--exact"),
            OsString::from("supervisor::terminating_tests::live_child"),
            OsString::from("--nocapture"),
        ])
        .forever()
        .start()
        .unwrap();
    let mut output = Vec::new();
    let ready = tokio::time::timeout(
        Duration::from_secs(8),
        child.wait_until(|_, chunk| {
            output.extend_from_slice(chunk);
            output.windows(READY.len()).any(|bytes| bytes == READY)
        }),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(ready && child.running());
    child
}

#[tokio::test]
async fn pruning_stops_overdue_children_and_preserves_workers_within_grace() {
    let terminating = TerminatingProcesses::default();
    let grace = start_child().await;
    let grace_pid = grace.id().unwrap();
    terminating.push(grace, Duration::from_secs(60));
    terminating.push(start_child().await, Duration::ZERO);
    assert_eq!(terminating.count(), 2);

    tokio::time::timeout(Duration::from_secs(8), terminating.prune())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(terminating.pids(), [grace_pid]);
    let mut remaining = terminating.take_all().await;
    assert_eq!(remaining.len(), 1);
    let remaining = remaining.pop().unwrap().process.unwrap();
    assert!(remaining.running());
    remaining.stop(Duration::ZERO).await.unwrap();
}
