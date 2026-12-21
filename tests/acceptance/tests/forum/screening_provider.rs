//! 隔离宿主替换的 Provider。只通过本地文件信号同步两个进程。
use openrust::{
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};
pub(crate) struct AppServiceProvider;
impl ServiceProvider for AppServiceProvider {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        _: &openrust::config::Environment,
    ) -> ProviderResult {
        config.set("moderation.default", serde_json::json!("fixture"))?;
        config.set(
            "moderation.drivers.fixture",
            serde_json::json!({"driver":"local"}),
        )?;
        Ok(())
    }
    fn boot(&mut self, _app: &Application) -> HttpFuture<'_, ProviderResult> {
        Box::pin(async {
            use openrust_content_moderation::*;
            if std::env::var_os("FORUM_PAUSE_REVIEW").is_some() {
                openrust::support::facades::Queue::before(|event| {
                    Box::pin(async move {
                        assert_eq!(event.job.payload.name(), "admin.bulk.forum-moderation");
                        assert_eq!(event.job.attempts, 1);
                        std::fs::write("review-reserved", event.job.payload.batch_id().unwrap())
                            .unwrap();
                        tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                        panic!("测试未在预定时间终止 Worker")
                    })
                })?;
            }
            struct Local;
            impl ModerationDriver for Local {
                fn supports(&self, op: Operation) -> bool {
                    op == Operation::Text
                }
                fn text<'a>(&'a self, text: &'a TextInput) -> ModerationFuture<'a, Assessment> {
                    Box::pin(async move {
                        assert_eq!(text.text(), std::env::var("EXPECTED_TEXT").unwrap());
                        let value = std::env::var("ADVICE").unwrap();
                        if value == "wait" {
                            std::fs::write("started", b"").unwrap();
                            let start = std::time::Instant::now();
                            while !std::path::Path::new("release").exists() {
                                assert!(start.elapsed().as_secs() < 30);
                                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                            }
                        }
                        let coverage = if value == "partial" {
                            Coverage::Partial
                        } else {
                            Coverage::Complete
                        };
                        Ok(Assessment::new(
                            if value == "block" {
                                Decision::Block
                            } else {
                                Decision::Allow
                            },
                            [(Modality::Text, coverage)].into(),
                            vec![],
                        ))
                    })
                }
            }
            Moderation::manager()?.extend("local", |_| Ok(std::sync::Arc::new(Local)));
            Ok(())
        })
    }
}
