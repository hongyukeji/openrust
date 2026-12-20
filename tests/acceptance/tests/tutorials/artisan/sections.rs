mod locale_sections {
    // snippet console-sections 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_sections_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_sections),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:sections", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/table-append-oracle.json"
                    ))
                    .unwrap();
                    let expected = cases
                        .iter()
                        .find(|c| {
                            c["decorated"] == serde_json::json!(flag == "--ansi")
                                && c["style"] == "default"
                                && c["mode"] == "default"
                                && c["before"] == false
                                && c["rows"][0][0] == "x"
                        })
                        .unwrap();
                    assert_eq!(
                        output.stdout,
                        expected["steps"].as_array().unwrap().last().unwrap()["output"]
                            .as_str()
                            .unwrap()
                    );
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_section_progress {
    // snippet section-consumers 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_section_progress_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_section_progress),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:section-progress", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/section-progress-oracle.json"
                    ))
                    .unwrap();
                    let expected = cases
                        .iter()
                        .find(|c| {
                            c["decorated"] == serde_json::json!(flag == "--ansi")
                                && c["width"] == 80
                                && c["level"] == 32
                                && c["ctor"] == "manual"
                                && c["overwrite"].is_null()
                                && c["format"] == "<info>%current%/%max%</info>"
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

mod locale_editor {
    // snippet section-editors 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_editor_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_editor),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call(
                        "reports:editor",
                        &[flag.into(), "--no-interaction".into()],
                        &mut output
                    )
                    .await
                    .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert_eq!(output.stdout, "answer=Guest\n");
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_nested {
    // snippet nested-output-styles 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_nested_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_nested),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:nested", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert_eq!(output.stdout, "\nA\n\nB\ncount=1\n");
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_text_layout {
    // snippet style-text-layout 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_text_layout_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_text_layout),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:text-layout", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/style-text-oracle.json"
                    ))
                    .unwrap();
                    let expected = cases
                        .iter()
                        .find(|c| {
                            c["depth"] == 1
                                && c["section"] == false
                                && c["level"] == 32
                                && c["decorated"] == serde_json::json!(flag == "--ansi")
                                && c["operations"][0][1] == "Hello"
                        })
                        .unwrap();
                    assert_eq!(
                        output.stdout,
                        expected["steps"].as_array().unwrap().last().unwrap()["output"]
                            .as_str()
                            .unwrap()
                    );
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_blocks {
    // snippet styled-message-blocks 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_blocks_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_blocks),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:blocks", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/style-block-oracle.json"
                    ))
                    .unwrap();
                    let expected = cases
                        .iter()
                        .find(|c| {
                            c["depth"] == 1
                                && c["section"] == false
                                && c["level"] == 32
                                && c["width"] == 80
                                && c["decorated"] == serde_json::json!(flag == "--ansi")
                                && c["operations"][0][1] == "Preparing report"
                        })
                        .unwrap();
                    assert_eq!(
                        output.stdout,
                        expected["steps"].as_array().unwrap().last().unwrap()["output"]
                            .as_str()
                            .unwrap()
                    );
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}
