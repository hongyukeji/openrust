mod locale_output {
    // snippet writing-command-output 0
    use openrust::console::Output;

    use openrust::support::facades::Facade as _;
    #[tokio::test]
    async fn formal_output_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_output),
            )
            .create();
        app.boot().await.unwrap();
        openrust::support::facades::App::set_facade_application(Some(&app), async {
            for expected in ["1", "2"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:output", &[], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                assert!(
                    output.stderr.contains("Report ready")
                        && !output.stdout.contains("Report ready")
                        && output.stdout.contains("Summary")
                        && output.stdout.contains(&format!("Calls: {}", expected))
                );
                assert!(!output.stdout.contains("<options="));
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_styled {
    // snippet output-style-verbosity 0

    use openrust::support::facades::Facade as _;
    #[tokio::test]
    async fn formal_style_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-style-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_styled),
            )
            .create();
        app.boot().await.unwrap();
        openrust::support::facades::App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "-v", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:styled", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("Essential"));
                    assert_eq!(output.stdout.contains("Details"), flag == "-v");
                    assert_eq!(output.stdout.contains("Summary"), flag != "--quiet");
                    assert_eq!(output.stdout.contains("<raw>text"), flag != "--quiet");
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_questions {
    // snippet interactive-questions 0

    use openrust::{
        console::Output,
        support::facades::{App, Facade as _},
    };
    #[tokio::test]
    async fn formal_questions_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-questions-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_questions),
            )
            .create();
        app.boot().await.unwrap();
        if std::env::var_os("FORMAL_QUESTIONS_TTY").is_some() {
            assert_eq!(
                app.handle_command(&["reports:questions".into()])
                    .await
                    .unwrap(),
                0
            );
            return;
        }
        App::set_facade_application(Some(&app), async {
            let mut output = Output::default();
            assert_eq!(
                Artisan::call("reports:questions", &[], &mut output)
                    .await
                    .unwrap(),
                0
            );
            assert!(
                output.stdout.contains("Guest")
                    && output.stdout.contains("blue")
                    && output.stdout.contains("false")
            );
            for flag in ["--no-interaction", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:questions", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                assert!(!output.stdout.contains(" > "));
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_choices {
    // snippet choice-questions 0

    use openrust::{
        console::Output,
        support::facades::{App, Facade as _},
    };
    #[tokio::test]
    async fn formal_choices_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-choices-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_choices),
            )
            .create();
        app.boot().await.unwrap();
        if std::env::var_os("FORMAL_CHOICES_TTY").is_some() {
            assert_eq!(
                app.handle_command(&["reports:choices".into()])
                    .await
                    .unwrap(),
                0
            );
            return;
        }
        App::set_facade_application(Some(&app), async {
            let mut output = Output::default();
            assert_eq!(
                Artisan::call("reports:choices", &["--no-interaction".into()], &mut output)
                    .await
                    .unwrap(),
                0
            );
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(output.stdout.trim()).unwrap(),
                serde_json::json!({"channel":"email","formats":["csv","json"],"priority":"normal"})
            );
            for flag in ["--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:choices", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                assert!(output.stdout.is_empty());
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_tables {
    // snippet tables 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_tables_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-table-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_tables),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:table", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(
                        output.stdout.contains("ada@example.test")
                            && output.stdout.contains("li@example.test")
                    );
                    assert_eq!(output.stdout.contains("\x1b[32m"), flag == "--ansi");
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_progress {
    // snippet progress-bars 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_progress_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_progress),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:progress", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty() && output.stderr.is_empty());
                } else {
                    assert!(
                        output.stderr.contains("CSV,JSON,HTML:11")
                            && !output.stdout.contains("CSV,JSON,HTML:11")
                    );
                    assert_eq!(output.stdout.matches("100%").count(), 2);
                    assert!(output.stdout.contains("build"));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_progress_iteration {
    // snippet lazy-progress-iteration 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_progress_iteration_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_progress_iteration),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:iterate", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty() && output.stderr.is_empty());
                } else {
                    assert!(output.stderr.contains("sum:12") && !output.stdout.contains("sum:12"));
                    assert_eq!(output.stdout.matches("100%").count(), 1);
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_progress_async {
    // snippet async-progress-callbacks 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_async_progress_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_progress_async),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:async", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty() && output.stderr.is_empty());
                } else {
                    assert!(
                        output.stderr.contains("values:12") && !output.stdout.contains("values:12")
                    );
                    assert_eq!(output.stdout.matches("100%").count(), 2);
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_progress_output {
    // snippet progress-placeholder-output 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_progress_output_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_progress_output),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:progress-output", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("step:0"));
                    assert!(output.stdout.contains("stage:2"));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_output_configuration {
    // snippet output-configuration 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_output_configuration_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_output_configuration),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:output-config", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert_eq!(output.stdout, "details;quiet;plain");
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_formatter_styles {
    // snippet formatter-styles 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_formatter_style_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_formatter_styles),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:styles", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("\x1b[34;1mready\x1b[39;22m"));
                    assert!(
                        output.stderr.contains("stack:plain")
                            && !output.stdout.contains("stack:plain")
                    );
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_formatters {
    // snippet output-formatters 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_formatter_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_formatter),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:format", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert_eq!(
                        output.stdout,
                        "ready\none two\nthree\n\x1b[32;1mdone\x1b[39;22m\n"
                    );
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_colors {
    // snippet colors-terminal 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_color_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_colors),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:colors", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let expected = if flag == "--ansi" {
                        "\x1b[32;1mready\x1b[39;22m\nterminal:"
                    } else {
                        "ready\nterminal:"
                    };
                    assert!(
                        output.stdout.starts_with(expected),
                        "{flag}: {:?}",
                        output.stdout
                    );
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}
