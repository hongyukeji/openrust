use openrust::{contracts::foundation::Application as _, foundation::Application, log::LogManager};
use serde_json::json;

// 全局订阅器在一个进程内只能安装一次，单独运行这个测试目标。
#[tokio::test]
async fn tracing_reloads_nested_channel_filters_at_the_same_callsite()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let root = tempfile::tempdir()?;
    let mut app = Application::configure_at(root.path().canonicalize()?)
        .with_config(|_, _| {
            Ok([(
                "logging".into(),
                json!({
                    "default":"outer", "channels":{
                        "outer":{"driver":"stack","channels":["inner"]},
                        "inner":{"driver":"stack","channels":["file"]},
                        "file":{"driver":"single","path":"first.log","level":"error"},
                        "other":{"driver":"single","path":"second.log","level":"info"}
                    }
                }),
            )]
            .into())
        })
        .try_create()?;
    app.boot().await?;
    let guard = app.init_logging()?;
    let logs = app.make::<LogManager>().await?;
    let config = app.config()?;
    let emit = |message: &str| tracing::info!("{message}");
    emit("before-refresh");
    config.set("logging.channels.file.level", json!("info"))?;
    logs.forget_channel(Some("file"));
    emit("after-refresh");
    config.set("logging.channels.file.level", json!("error"))?;
    logs.forget_channel(Some("file"));
    emit("after-tightening");
    logs.set_default_driver("other")?;
    emit("after-switch");
    guard.flush()?;
    for (file, message) in [
        ("first.log", "after-refresh"),
        ("second.log", "after-switch"),
    ] {
        let contents = std::fs::read_to_string(root.path().join(file))?;
        assert_eq!(contents.lines().count(), 1, "{contents}");
        assert!(contents.contains(message), "{contents}");
    }
    Ok(())
}
