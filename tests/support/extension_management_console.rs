fn extension_management_commands() -> Result<(), ConsoleError> {
    use openrust::console::AsyncCommandCallback;
    Artisan::command_with(
        "extension-test:enqueue",
        AsyncCommandCallback::new(|_, _, _| {
            Box::pin(async {
                Artisan::queue("extension-test:consume", &[])
                    .on_connection("database")
                    .on_queue("extension-acceptance")
                    .dispatch()
                    .await
                    .map_err(|error| ConsoleError::new(error.to_string()))?;
                Ok(0)
            })
        }),
    )?;
    Artisan::command_with(
        "extension-test:consume",
        AsyncCommandCallback::new(|_, _, _| {
            Box::pin(async {
                let path = std::env::var_os("EXTENSION_ACCEPTANCE_MARKERS")
                    .ok_or_else(|| ConsoleError::new("缺少验收标记目录"))?;
                let path = std::path::PathBuf::from(path);
                let error = |error: std::io::Error| ConsoleError::new(error.to_string());
                std::fs::write(path.join("ready"), []).map_err(error)?;
                tokio::time::timeout(std::time::Duration::from_secs(30), async {
                    while !path.join("release").exists() {
                        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                    }
                })
                .await
                .map_err(|error| ConsoleError::new(error.to_string()))?;
                use std::io::Write as _;
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path.join("finished"))
                    .and_then(|mut file| file.write_all(b"completed\n"))
                    .map_err(error)?;
                Ok(0)
            })
        }),
    )?;
    Ok(())
}
