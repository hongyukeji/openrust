mod locale_line_components {
    // snippet line-components 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_line_components_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_line_components),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:components", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/line-docs-oracle.json"
                    ))
                    .unwrap();
                    let expected = cases
                        .iter()
                        .find(|c| {
                            c["level"] == 32
                                && c["decorated"] == serde_json::json!(flag == "--ansi")
                        })
                        .unwrap();
                    assert_eq!(output.stdout, expected["output"].as_str().unwrap());
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_display_components {
    // snippet display-components 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_display_components_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_display_components),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:display", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/display-docs-oracle.json"
                    ))
                    .unwrap();
                    let expected = cases
                        .iter()
                        .find(|c| {
                            c["level"] == 32
                                && c["decorated"] == serde_json::json!(flag == "--ansi")
                        })
                        .unwrap();
                    assert_eq!(output.stdout, expected["output"].as_str().unwrap());
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_task_results {
    // snippet task-results 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_task_results_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_task_results),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("tasks:states", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert_eq!(output.stdout, "Success:1\nFailure:2\nSkipped:3\n");
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_task_components {
    // snippet task-components 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_task_components_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_task_components),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:tasks", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert_eq!(output.stdout.matches("DONE").count(), 3);
                    assert_eq!(output.stdout.matches("SKIPPED").count(), 1);
                    assert_eq!(output.stdout.matches("FAIL").count(), 1);
                    assert!(output.stdout.contains("CSV "));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_question_helpers {
    // snippet question-helpers 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_question_helpers_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_question_helpers),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:question-helpers", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("Users:Guest/Guest"));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_question_components {
    // snippet question-components 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_question_components_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_question_components),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app),async {
        for flag in ["--no-ansi","--ansi","--quiet","--silent"] {
            let mut output=Output::default();
            assert_eq!(Artisan::call("reports:question-components",&[flag.into()],&mut output).await.unwrap(),0);
            if flag=="--quiet" || flag=="--silent" {assert!(output.stdout.is_empty());}
            else {assert!(output.stdout.contains("User:\"Guest\"; Color:\"red\"; Confirmed:false; Format:\"CSV\"; Secret supplied:false"),"{}",output.stdout);}
        }
    }).await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_component_factories {
    // snippet component-factories 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_component_factory_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_component_factories),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("components:save", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("Saved"));
                    assert!(output.stdout.contains("Guest"));
                    assert!(output.stdout.contains("DONE"));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_dynamic_components {
    // snippet dynamic-component-calls 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_dynamic_components_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_dynamic_components),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("components:dynamic", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("Saved"));
                    assert!(output.stdout.contains("red"));
                    assert!(output.stdout.contains("DONE"));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_custom_components {
    // snippet custom-console-components 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_custom_component_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_providers(vec![Box::new(BadgeProvider)])
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_custom_components),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("components:badge", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("Badge:Ready"));
                    assert!(output.stdout.contains("label"));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}
