#[test]
fn formal_owned_formatter_example() {
    if std::env::var("DOC_LOG_EXAMPLE_CHILD").ok().as_deref() == Some("DOC_NAME") {
        let manager = LogManager::new(
            Arc::new(openrust::config::Repository::new(Default::default())),
            std::env::current_dir().unwrap(),
        );
        register_own_formatter(&manager);
        manager.build(&serde_json::json!({"driver":"monolog","handler":"own_text","handler_with":{"prefix":"APP"},"formatter":"default"})).unwrap().info("formal own",&openrust::log::LogContext::new()).unwrap();
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            concat!("DOC_NAME", "::formal_owned_formatter_example"),
            "--nocapture",
        ])
        .env("DOC_LOG_EXAMPLE_CHILD", "DOC_NAME")
        .current_dir(root.path())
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
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "APP:formal own\n"
    );
    assert!(!root.path().join("storage/logs/app.log").exists());
}
