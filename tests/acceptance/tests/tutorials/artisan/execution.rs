mod locale_exit_codes {
    // snippet exit-codes 0

    #[tokio::test]
    async fn formal_exit_codes_example() {
        use openrust::foundation::{Application, configuration::Routing};
        use openrust::support::facades::{App, Facade as _};
        let root = std::env::temp_dir().join(format!(
            "artisan-exit-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = Application::configure_at(root.clone())
            .with_route_files(Routing::default().commands(register_exit_codes))
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            let mut good = Output::default();
            assert_eq!(
                Artisan::call(
                    "jobs:check",
                    &["ready".into(), "--no-ansi".into()],
                    &mut good
                )
                .await
                .unwrap(),
                0
            );
            assert_eq!(good.stdout, "Ready\n");
            let mut bad = Output::default();
            assert_eq!(
                Artisan::call(
                    "jobs:check",
                    &["waiting".into(), "--no-ansi".into()],
                    &mut bad
                )
                .await
                .unwrap(),
                1
            );
            assert!(bad.stdout.contains("The job is not ready."));
            assert!(bad.stderr.is_empty());
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_command_type {
    // snippet command-structure 0

    #[tokio::test]
    async fn formal_command_type_example() {
        use openrust::support::facades::{App, Facade as _};
        let root = std::env::temp_dir().join(format!(
            "artisan-command-type-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = configure_commands(Application::configure_at(root.clone())).create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            let mut output = Output::default();
            assert_eq!(report_from_handler("Ada", &mut output).await.unwrap(), 0);
            assert_eq!(output.stdout, "Report ready for Ada\n");
            let mut help = Output::default();
            assert_eq!(
                Artisan::call(
                    "reports:send",
                    &["--help".into(), "--no-ansi".into()],
                    &mut help
                )
                .await
                .unwrap(),
                0
            );
            assert!(help.stdout.contains("Send a report"));
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_call_arguments {
    // snippet passing-boolean-values 0

    fn register() -> Result<(), ConsoleError> {
        Artisan::command_with(
            "reports:deliver {user} {--id=*} {--urgent}",
            |input: &openrust::console::Input, output: &mut Output| {
                input.io(output).line(
                    &json!({
                        "user":input.argument("user"),
                        "id":input.option("id"),
                        "urgent":input.option("urgent"),
                    })
                    .to_string(),
                );
                Ok(0)
            },
        )?;
        Ok(())
    }

    #[tokio::test]
    async fn formal_named_call_arguments_example() {
        use openrust::foundation::{Application, configuration::Routing};
        use openrust::support::facades::{App, Facade as _};
        let root = std::env::temp_dir().join(format!(
            "artisan-call-args-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = Application::configure_at(root.clone())
            .with_route_files(Routing::default().commands(register))
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            let mut named = Output::default();
            let mut line = Output::default();
            assert_eq!(send_reports(&mut named).await.unwrap(), 0);
            assert_eq!(send_from_line(&mut line).await.unwrap(), 0);
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&named.stdout).unwrap(),
                json!({"user":"Ada Lovelace","id":["5","13"],"urgent":false})
            );
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&line.stdout).unwrap(),
                json!({"user":"Ada Lovelace","id":["5","13"],"urgent":true})
            );
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_nested_calls {
    // snippet calling-commands-from-other-commands 0

    #[tokio::test]
    async fn formal_nested_commands_example() {
        use openrust::foundation::{Application, configuration::Routing};
        use openrust::support::facades::{App, Facade as _};
        let root = std::env::temp_dir().join(format!(
            "artisan-nested-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = Application::configure_at(root.clone())
            .with_route_files(Routing::default().commands(register_nested_commands))
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            let (status, captured) = capture_report().await.unwrap();
            assert_eq!(status, 0);
            assert_eq!(captured.stdout, "Preparing\nReady\n");
            assert!(captured.stderr.is_empty());
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_queue_named {
    // snippet queue-named-commands 0

    use openrust::{
        config::{ConfigError, Environment},
        console::{AsyncCommandCallback, ConsoleError},
        contracts::foundation::Application as _,
        foundation::{Application, configuration::Routing},
        support::facades::{App, Facade as _},
    };
    fn register() -> Result<(), ConsoleError> {
        Artisan::command_with(
            "reports:deliver {user} {--id=*} {--urgent}",
            AsyncCommandCallback::new(|app, input, _| {
                Box::pin(async move {
                    let data = json!({"user":input.argument("user"),"id":input.option("id"),"urgent":input.option("urgent")});
                    std::fs::write(app.base_path().join("queue.json"), data.to_string())
                        .map_err(ConsoleError::from_source)?;
                    Ok(0)
                })
            }),
        )?;
        Ok(())
    }
    fn configure(
        _: &std::path::Path,
        _: &Environment,
    ) -> Result<std::collections::BTreeMap<String, serde_json::Value>, ConfigError> {
        Ok(std::collections::BTreeMap::from([(
            "queue".into(),
            json!({"default":"sync","connections":{"sync":{"driver":"sync"}}}),
        )]))
    }
    #[tokio::test]
    async fn formal_queued_artisan_arguments_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-queue-named-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = Application::configure_at(root.clone())
            .with_config(configure)
            .with_route_files(Routing::default().commands(register))
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            queue_report("sync").await.unwrap();
            let data: serde_json::Value =
                serde_json::from_slice(&std::fs::read(root.join("queue.json")).unwrap()).unwrap();
            assert_eq!(
                data,
                json!({"user":"Ada Lovelace","id":["5","13"],"urgent":false})
            );
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(any(unix, windows))]
mod locale_signal_handling {
    // snippet signal-handling 0

    use openrust::{
        foundation::{Application, configuration::Routing},
        support::facades::{App, Facade as _},
    };
    #[tokio::test]
    async fn formal_signal_handling_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-signal-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = Application::configure_at(root.clone())
            .with_route_files(Routing::default().commands(register_signal_command))
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            let (status, output) = Artisan::call_captured("reports:watch", &["--once".into()])
                .await
                .unwrap();
            assert_eq!(status, 0);
            assert_eq!(output.stdout.trim(), "Report watcher stopped");
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_development_processes {
    // snippet customizing-dev-processes 0

    use openrust::{
        console::ConsoleFuture,
        foundation::Application,
        support::{
            ProviderResult, ServiceProvider,
            facades::{App, Artisan, Facade as _},
        },
    };
    struct Tutorial;
    impl ServiceProvider for Tutorial {
        fn boot<'a>(&'a mut self, _: &'a Application) -> ConsoleFuture<'a, ProviderResult> {
            Box::pin(async move {
                register_development_processes()?;
                Ok(())
            })
        }
    }
    #[tokio::test]
    async fn formal_development_processes_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-dev-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("pnpm-lock.yaml"), "").unwrap();
        let mut app = Application::configure_at(root.clone())
            .with_providers(vec![Box::new(Tutorial)])
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            let (status, output) = Artisan::call_captured("dev:list", &["--json".into()])
                .await
                .unwrap();
            assert_eq!(status, 0);
            let listing: Vec<serde_json::Value> = serde_json::from_str(&output.stdout).unwrap();
            assert_eq!(listing.len(), 2);
            assert_eq!(listing[0]["command"], "./artisan serve --port=9000");
            assert_eq!(listing[0]["color"], "#86efac");
            assert_eq!(listing[1]["command"], "pnpm dlx tailwindcss --watch");
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_starting_event {
    // snippet artisan-starting-event 0

    use openrust::{
        foundation::{Application, events::DiscoverEvents},
        support::facades::{App, Artisan, Facade as _},
    };
    #[tokio::test]
    async fn formal_artisan_starting_event_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-starting-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = Application::configure_at(root.clone())
            .with_event_manifest(DiscoverEvents::new(&[register_console_listeners]))
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for _ in 0..2 {
                let (status, output) = Artisan::call_captured("reports:about", &[]).await.unwrap();
                assert_eq!(status, 0);
                assert_eq!(output.stdout.trim(), "Reporting commands available");
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_execution_events {
    // snippet command-execution-events 0

    use openrust::{
        console::{ArtisanCommand, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output},
        contracts::{container::Container as _, foundation::Application as _},
        foundation::{Application, configuration::Routing, events::DiscoverEvents},
        support::facades::{Artisan, Facade as _},
    };
    struct Report(CommandDefinition);
    impl ArtisanCommand for Report {
        fn definition(&self) -> &CommandDefinition {
            &self.0
        }
        fn handle<'a>(
            &'a self,
            _: &'a Application,
            _: &'a Input,
            _: &'a mut Output,
        ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
            Box::pin(async move { Ok(9) })
        }
    }
    fn commands() -> Result<(), ConsoleError> {
        Artisan::add(Box::new(Report(CommandDefinition::new(
            clap::Command::new("reports:events"),
        ))))
    }
    #[tokio::test]
    async fn formal_command_execution_events_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-lifecycle-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = Application::configure_at(root.clone())
            .with_event_manifest(DiscoverEvents::new(&[listen_to_commands]))
            .with_route_files(Routing::default().commands(commands))
            .create();
        let log = Arc::new(CommandLog::default());
        app.container().instance(log.clone()).unwrap();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            assert_eq!(
                Artisan::call_captured("reports:events", &[])
                    .await
                    .unwrap()
                    .0,
                9
            );
        })
        .await;
        assert_eq!(
            *log.0.lock().unwrap(),
            [
                ("reports:events".into(), None),
                ("reports:events".into(), Some(9))
            ]
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
