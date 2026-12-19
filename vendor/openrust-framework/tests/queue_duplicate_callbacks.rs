use openrust::{config::queue::Queue, queue, testing::TestApp};

#[path = "support/queue_boot.rs"]
mod queue_boot;

// inventory 按进程收集注册项，冲突用例单独链接，防止影响其他应用。
#[derive(queue::Queueable)]
struct First;

#[queue::callback(name = "same.name")]
impl First {
    async fn catch(self, _error: &openrust::Error) -> openrust::Result<()> {
        Ok(())
    }
}

#[derive(queue::Queueable)]
struct Second;

#[queue::callback(name = "same.name")]
impl Second {
    async fn catch(self, _error: &openrust::Error) -> openrust::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn duplicate_callbacks_stop_boot_before_consumption() {
    let error = queue::validate(&Queue::default()).unwrap_err();
    for part in [
        "same.name",
        "First",
        "Second",
        r#"#[callback(name = "..")]"#,
    ] {
        assert!(error.contains(part), "{error}");
    }
    queue_boot::assert_rejected(|| TestApp::create(|builder| builder).unwrap(), &error).await;
}
