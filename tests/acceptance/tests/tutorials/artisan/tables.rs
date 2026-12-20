mod locale_layout {
    // snippet table-layout-controls 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_layout_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_layout),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:layout", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/table-layout-oracle.json"
                    ))
                    .unwrap();
                    let expected = cases
                        .iter()
                        .find(|case| {
                            case["headers"] == serde_json::json!(["Name", "Count"])
                                && case["decorated"] == serde_json::json!(flag == "--ansi")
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

mod locale_rows {
    // snippet table-rows-orientation 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_rows_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_rows),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:rows", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/table-rows-oracle.json"
                    ))
                    .unwrap();
                    let expected = cases
                        .iter()
                        .find(|case| {
                            case["headers"] == serde_json::json!(["Name", "Value"])
                                && case["decorated"] == serde_json::json!(flag == "--ansi")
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

mod locale_table_definitions {
    // snippet table-style-definitions 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_table_definitions_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_table_styles),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:table-styles", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/table-definitions-oracle.json"
                    ))
                    .unwrap();
                    let expected = cases
                        .iter()
                        .find(|c| {
                            c["decorated"] == serde_json::json!(flag == "--ansi")
                                && c["ops"][0][0] == "external"
                                && c["ops"].as_array().unwrap().len() == 9
                        })
                        .unwrap();
                    let text: String = expected["trace"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|s| s.as_str().unwrap())
                        .collect();
                    assert_eq!(output.stdout, text);
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_separators {
    // snippet table-row-separators 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_separators_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_separators),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:separators", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/table-separators-oracle.json"
                    ))
                    .unwrap();
                    let expected = cases
                        .iter()
                        .find(|c| {
                            c["style"] == "box-double"
                                && c["decorated"] == serde_json::json!(flag == "--ansi")
                                && c["mode"] == "default"
                                && c["headers"] == serde_json::json!(["A", "B"])
                                && c["rows"]
                                    == serde_json::json!([["one", "two"], "@sep", ["three"]])
                                && c.get("header").is_none()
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

mod locale_cell_styles {
    // snippet table-cell-styles 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_cell_styles_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_cell_styles),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:cell-styles", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/table-cell-styles-oracle.json"
                    ))
                    .unwrap();
                    let expected = cases
                        .iter()
                        .find(|c| {
                            c["decorated"] == serde_json::json!(flag == "--ansi")
                                && c["headers"] == serde_json::json!(["Name", "Score"])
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

mod locale_spans {
    // snippet table-cell-spans 0

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_spans_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(register_spans),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:spans", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/table-spans-oracle.json"
                    ))
                    .unwrap();
                    let expected = cases
                        .iter()
                        .find(|c| {
                            c["decorated"] == serde_json::json!(flag == "--ansi")
                                && c["headers"][0][0]["cell"] == "Summary"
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
