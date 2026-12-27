// 内容审核的共享 HTTP 夹具有多个深层数据库和队列异步调用。
#![recursion_limit = "256"]

#[path = "../config_app.rs"]
mod app;
#[path = "../../../config/mod.rs"]
mod config;
#[cfg(any(feature = "content-moderation", feature = "pay"))]
#[path = "../../../database/migrations/0001_01_01_000002_create_jobs_table.rs"]
mod jobs;
#[cfg(feature = "content-moderation")]
mod moderation;
#[cfg(all(feature = "content-moderation", feature = "webhook-client"))]
mod moderation_callbacks;
#[cfg(feature = "pay")]
mod pay;
mod sms;
mod storage;

use openrust::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output,
    },
    contracts::{container::Container as _, foundation::Application as _},
    filesystem::{FilesystemAdapter, FilesystemManager},
    foundation::{Application, configuration::Routing, run_application},
    http::{HttpError, HttpFuture, Request, Response},
    support::{
        ProviderResult, ServiceProvider,
        facades::{Route, Storage},
    },
};
use openrust_sms::Sms;
use serde_json::json;
use std::{
    error::Error,
    process::ExitCode,
    sync::{Arc, atomic::AtomicUsize},
};

struct StorageProvider;
impl ServiceProvider for StorageProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.container()
                .make::<FilesystemManager>()?
                .extend("example", |manager, profile| {
                    Ok(Arc::new(FilesystemAdapter::custom(
                        Arc::new(storage::External {
                            disk: manager.disk(Some("backing"))?,
                            writes: Arc::new(AtomicUsize::new(0)),
                            reported_size: None,
                        }),
                        true,
                        false,
                        profile["url"].as_str().map(str::to_owned),
                    )))
                });
            Ok(())
        })
    }
}
async fn probe() -> Result<serde_json::Value, Box<dyn Error + Send + Sync>> {
    Storage::extend("ondemand_example", |manager, _| {
        manager.disk(Some("external"))
    })?;
    let disk = Storage::build_from_config(json!({"driver":"ondemand_example"}))?;
    assert!(Arc::ptr_eq(&disk, &Storage::disk(Some("external"))?));
    let count = disk
        .get("counter")
        .await?
        .map(|b| String::from_utf8(b).unwrap().parse::<u32>().unwrap())
        .unwrap_or(0)
        + 1;
    disk.put("counter", count.to_string()).await?;
    let receipt = Sms::driver("example_primary")?
        .send(openrust::notifications::sms::SmsMessage::new(
            "+12025550123",
            "probe",
        )?)
        .await?;
    Ok(json!({"counter":count,"url":disk.url("counter")?,"sms":receipt}))
}
fn http(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let value = probe()
            .await
            .map_err(|source| HttpError::Internal { source })?;
        Response::json(openrust::http::StatusCode::OK, &value)
    })
}
struct Probe(CommandDefinition);
impl Command for Probe {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        _: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let value = probe()
                .await
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            output
                .write_raw(&format!("{value}\n"))
                .map_err(ConsoleError::from_source)?;
            Ok(0)
        })
    }
}
fn commands(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    artisan.add_command(Box::new(Probe(CommandDefinition::new(clap::Command::new(
        "drivers:probe",
    )))))?;
    #[cfg(feature = "pay")]
    pay::register_command(artisan)?;
    #[cfg(feature = "content-moderation")]
    moderation::register_command(artisan)?;
    #[cfg(all(feature = "content-moderation", feature = "webhook-client"))]
    moderation_callbacks::commands(artisan)?;
    Ok(())
}
#[cfg(all(windows, target_env = "msvc"))]
fn main() -> ExitCode {
    // Cargo 的测试入口未使用正式 main.exe 的 MSVC 栈设置。
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(run)
        .expect("启动扩展验收线程失败")
        .join()
        .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
}

#[cfg(not(all(windows, target_env = "msvc")))]
fn main() -> ExitCode {
    run()
}

#[tokio::main(flavor = "current_thread")]
async fn run() -> ExitCode {
    if std::env::args_os().nth(1).is_none() && std::env::var_os("DRIVER_HTTP").is_none() {
        return ExitCode::SUCCESS;
    }
    run_application(|| {
        let root = Application::infer_base_path(Some(env!("CARGO_MANIFEST_DIR")))?;
        let builder = Application::configure_at(root)
            .with_config(|path, env| {
                let mut config = config::load(path, env)?;
                config.get_mut("filesystems").unwrap()["disks"]["backing"] =
                    json!({"driver":"local","root":"storage/probe","throw":false});
                config.get_mut("filesystems").unwrap()["disks"]["external"] =
                    json!({"driver":"example","url":"https://cdn.example/assets"});
                let sms = match config.entry("sms".into()) {
                    std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        entry.insert(openrust_sms::configuration::load(env)?)
                    }
                };
                sms["drivers"]["example_primary"] =
                    json!({"driver":"example","endpoint":env.get_utf8("SMS_EXAMPLE_ENDPOINT")?});
                #[cfg(feature = "pay")]
                config.insert("pay".into(), pay::configuration(env)?);
                #[cfg(feature = "content-moderation")]
                config.insert("moderation".into(), moderation::configuration(env)?);
                #[cfg(all(feature = "content-moderation", feature = "webhook-client"))]
                config.insert(
                    "webhook-client".into(),
                    moderation_callbacks::configuration(env)?,
                );
                Ok(config)
            })
            .with_providers(vec![
                Box::new(StorageProvider),
                Box::new(openrust_sms::SmsServiceProvider),
                Box::new(sms::ExampleSmsProvider),
                #[cfg(feature = "pay")]
                Box::new(openrust_pay::PayServiceProvider),
                #[cfg(feature = "pay")]
                Box::new(pay::ExternalPayProvider),
                #[cfg(all(feature = "content-moderation", feature = "webhook-client"))]
                Box::new(openrust_webhook_client::WebhookClientServiceProvider),
                #[cfg(feature = "content-moderation")]
                Box::new(openrust_content_moderation::ModerationServiceProvider),
                #[cfg(feature = "content-moderation")]
                Box::new(moderation::ExternalProvider),
                #[cfg(all(feature = "content-moderation", feature = "webhook-client"))]
                Box::new(moderation_callbacks::CallbackFixtureProvider),
            ])
            .with_artisan_commands(commands)
            .with_route_files(
                Routing::default()
                    .web(|| {
                        Route::get("/drivers", http)?;
                        Ok(())
                    })
                    .api(|| {
                        #[cfg(all(feature = "content-moderation", feature = "webhook-client"))]
                        moderation_callbacks::routes()?;
                        #[cfg(feature = "pay")]
                        Route::post("/drivers/pay", pay::callback)?;
                        #[cfg(feature = "content-moderation")]
                        {
                            Route::get("/drivers/moderation", moderation::route)?;
                            Route::post("/drivers/moderation/group", moderation::group_route)?;
                            Route::post("/drivers/moderation/cancel", moderation::cancel_route)?;
                            Route::post("/drivers/moderation/aliyun", moderation::aliyun_route)?;
                            Route::post(
                                "/drivers/moderation/aliyun-image",
                                moderation::aliyun_image_route,
                            )?;
                            Route::post(
                                "/drivers/moderation/aliyun-video",
                                moderation::aliyun_video_route,
                            )?;
                            Route::post("/drivers/moderation/tencent", moderation::tencent_route)?;
                            Route::post(
                                "/drivers/moderation/tencent-image",
                                moderation::tencent_image_route,
                            )?;
                            Route::post(
                                "/drivers/moderation/tencent-video",
                                moderation::tencent_video_route,
                            )?;
                            Route::post(
                                "/drivers/moderation/sightengine",
                                moderation::sightengine_route,
                            )?;
                            Route::post(
                                "/drivers/moderation/sightengine-image",
                                moderation::sightengine_image_route,
                            )?;
                            Route::post(
                                "/drivers/moderation/sightengine-video",
                                moderation::sightengine_video_route,
                            )?;
                            Route::post("/drivers/moderation/hive", moderation::hive_route)?;
                            Route::post(
                                "/drivers/moderation/hive-image",
                                moderation::hive_image_route,
                            )?;
                            Route::post(
                                "/drivers/moderation/hive-ocr",
                                moderation::hive_ocr_route,
                            )?;
                            Route::post(
                                "/drivers/moderation/hive-video",
                                moderation::hive_video_route,
                            )?;
                        }
                        Ok(())
                    })
                    .health("/up"),
            );
        #[cfg(any(feature = "pay", feature = "content-moderation"))]
        let builder = {
            use openrust::database::migrations::MigrationEntry;
            // 两个测试驱动共用应用队列，组合启用时只登记一次 jobs 迁移。
            static MIGRATIONS: &[MigrationEntry] = &[
                MigrationEntry::new(
                    "database/migrations/0001_01_01_000002_create_jobs_table.rs",
                    &jobs::Definition,
                ),
                #[cfg(feature = "pay")]
                pay::ORDERS,
            ];
            builder.with_migrations(MIGRATIONS)
        };
        #[cfg(feature = "content-moderation")]
        let builder = builder.with_schedule_fallible(moderation::schedule);
        builder.try_create().map_err(Into::into)
    })
    .await
}
