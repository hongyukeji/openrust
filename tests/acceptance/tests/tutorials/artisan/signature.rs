mod locale {
    // snippet command-signatures 0

    use openrust::support::facades::Facade as _;
    #[tokio::test]
    async fn formal_signature_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register),
            )
            .create();
        app.boot().await.unwrap();
        openrust::support::facades::App::set_facade_application(Some(&app), async {
            let mut output = Output::default();
            assert_eq!(
                Artisan::call(
                    "mail:send",
                    &["42".into(), "--queue=urgent".into(), "--id=7".into()],
                    &mut output
                )
                .await
                .unwrap(),
                0
            );
            assert!(output.stdout.contains("42") && output.stdout.contains("urgent"));
            let mut output = Output::default();
            assert_eq!(
                Artisan::call(
                    "help",
                    &["mail:send".into(), "--format=json".into()],
                    &mut output
                )
                .await
                .unwrap(),
                0
            );
            assert!(output.stdout.contains("Send a marketing email"));
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_injected {
    // snippet command-signatures 1

    use openrust::support::facades::Facade as _;
    #[tokio::test]
    async fn formal_injected_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_injected),
            )
            .create();
        use openrust::contracts::{container::Container as _, foundation::Application as _};
        app.container().instance(Arc::new(Mailer)).unwrap();
        app.boot().await.unwrap();
        openrust::support::facades::App::set_facade_application(Some(&app), async {
            let mut output = Output::default();
            assert_eq!(
                Artisan::call("mail:send-injected", &["42".into()], &mut output)
                    .await
                    .unwrap(),
                0
            );
            assert!(output.stdout.contains("Sent to 42"));
            let mut output = Output::default();
            assert_eq!(
                Artisan::call(
                    "help",
                    &["mail:send-injected".into(), "--format=json".into()],
                    &mut output
                )
                .await
                .unwrap(),
                0
            );
            assert!(output.stdout.contains("Send with an injected service"));
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_typed {
    // snippet typed-command-input 0

    use openrust::support::facades::Facade as _;
    #[tokio::test]
    async fn formal_typed_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_typed),
            )
            .create();
        app.boot().await.unwrap();
        openrust::support::facades::App::set_facade_application(Some(&app), async {
            let mut output = Output::default();
            assert_eq!(
                Artisan::call(
                    "reports:send",
                    &[
                        "--from=2026-11-25".into(),
                        "--limit=12".into(),
                        "--active".into()
                    ],
                    &mut output
                )
                .await
                .unwrap(),
                0
            );
            assert!(output.stdout.contains("limit=12, active=true, date=true"));
            let mut output = Output::default();
            assert_eq!(
                Artisan::call(
                    "help",
                    &["reports:send".into(), "--format=json".into()],
                    &mut output
                )
                .await
                .unwrap(),
                0
            );
            assert!(output.stdout.contains("Send a typed report"));
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_isolated {
    // snippet isolatable-commands 0

    use openrust::support::facades::Facade as _;
    #[tokio::test]
    async fn formal_isolated_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_config(|_, _| {
                Ok(std::collections::BTreeMap::from([(
                    "cache".into(),
                    serde_json::json!({"default":"array","stores":{"array":{"driver":"array"}}}),
                )]))
            })
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_isolated),
            )
            .create();
        app.boot().await.unwrap();
        openrust::support::facades::App::set_facade_application(Some(&app), async {
            let mut output = Output::default();
            assert_eq!(
                Artisan::call(
                    "reports:isolated",
                    &["42".into(), "--isolated=12".into()],
                    &mut output
                )
                .await
                .unwrap(),
                0
            );
            assert!(output.stdout.contains("Report for") && output.stdout.contains("42"));
            let mut output = Output::default();
            assert_eq!(
                Artisan::call(
                    "help",
                    &["reports:isolated".into(), "--format=json".into()],
                    &mut output
                )
                .await
                .unwrap(),
                0
            );
            assert!(output.stdout.contains("isolated"));
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_edited {
    // snippet editing-command-input 0

    use openrust::support::facades::Facade as _;
    #[tokio::test]
    async fn formal_edited_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_edited),
            )
            .create();
        app.boot().await.unwrap();
        openrust::support::facades::App::set_facade_application(Some(&app), async {
            let mut output = Output::default();
            assert_eq!(
                Artisan::call(
                    "reports:edit",
                    &["Ada".into(), "--ansi".into(), "--no-interaction".into()],
                    &mut output
                )
                .await
                .unwrap(),
                0
            );
            assert!(output.stdout.contains("user=42, queue=priority"));
            let mut output = Output::default();
            assert_eq!(
                Artisan::call(
                    "help",
                    &["reports:edit".into(), "--format=json".into()],
                    &mut output
                )
                .await
                .unwrap(),
                0
            );
            assert!(output.stdout.contains("Edit parsed command input"));
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_prompted {
    // snippet prompting-for-missing-input 0

    use openrust::support::facades::Facade as _;
    #[tokio::test]
    async fn formal_prompted_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_prompted),
            )
            .create();
        app.boot().await.unwrap();
        if std::env::var_os("FORMAL_PROMPT_TTY").is_some() {
            assert_eq!(
                app.handle_command(&["reports:prompt".into()])
                    .await
                    .unwrap(),
                0
            );
            return;
        }
        openrust::support::facades::App::set_facade_application(Some(&app), async {
            let mut output = Output::default();
            assert_eq!(
                Artisan::call(
                    "reports:prompt",
                    &["42".into(), "--queue".into()],
                    &mut output
                )
                .await
                .unwrap(),
                0
            );
            assert!(output.stdout.contains("user=42, queue=true"));
            let mut output = Output::default();
            assert_eq!(
                Artisan::call(
                    "help",
                    &["reports:prompt".into(), "--format=json".into()],
                    &mut output
                )
                .await
                .unwrap(),
                0
            );
            assert!(output.stdout.contains("user"));
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_registry {
    // snippet command-lifecycle 0

    use openrust::support::facades::Facade as _;
    #[tokio::test]
    async fn formal_registry_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_counter),
            )
            .create();
        app.boot().await.unwrap();
        openrust::support::facades::App::set_facade_application(Some(&app), async {
            for expected in ["1", "2"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:count", &[], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                assert_eq!(output.stdout, expected);
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}
