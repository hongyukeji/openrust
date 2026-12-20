#[tokio::test]
async fn tutorial_LOCALE() {
    let fixture = support::Fixture::new().await;
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_owned())
        .with_providers(vec![
            Box::new(SettingsServiceProvider),
            Box::new(Configure {
                database: fixture.config.get("database").unwrap(),
                table: fixture.table.clone(),
            }),
            Box::new(consumer::Consumer),
        ])
        .create();
    app.boot().await.unwrap();
    let result: Result<(), Box<dyn std::error::Error + Send + Sync>> = app
        .container()
        .scope(async {
            // DOC operations
            let cache = app.make::<CacheManager>().await?.store(None)?;
            cache
                .put(
                    "site:rendered",
                    &openrust::cache::Value::Json(json!("old")),
                    None,
                )
                .await?;
            settings
                .fill(json!({"title":"changed after callback registration"}))
                .await?;
            settings.save().await?;
            manager.poll().await?;
            assert!(cache.get("site:rendered").await?.is_none());
            let _ = (current, state);
            // DOC forget
            Ok(())
        })
        .await;
    result.unwrap();
    app.make::<SettingsManager>()
        .await
        .unwrap()
        .shutdown()
        .await;
    drop(app);
    fixture.close().await;
}
