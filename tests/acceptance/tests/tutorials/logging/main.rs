#[test]
fn formal_main_example() {
    if std::env::var("DOC_LOG_EXAMPLE_CHILD").ok().as_deref() == Some("DOC_NAME") {
        main().unwrap();
        crate::checks::check_INDEX();
        return;
    }
    let temporary = tempfile::tempdir().unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            concat!("DOC_NAME", "::formal_main_example"),
            "--nocapture",
        ])
        .env("DOC_LOG_EXAMPLE_CHILD", "DOC_NAME")
        .current_dir(temporary.path())
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("1 passed;"),
        "独立进程未执行目标测试：{} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
