mod locale_style_helpers {
    // snippet style-question-helpers 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_style_helpers_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_style_helpers),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app),async {
        for flag in ["--no-ansi","--ansi","--quiet","--silent"] {
            let mut output=Output::default();
            assert_eq!(Artisan::call("reports:style-questions",&[flag.into(),"--no-interaction".into()],&mut output).await.unwrap(),0);
            if flag=="--quiet" || flag=="--silent" {assert!(output.stdout.is_empty());}
            else {let value:serde_json::Value=serde_json::from_str(output.stdout.trim()).unwrap();assert_eq!(value,serde_json::json!({"profile":{"name":"Ada"},"confirmed":true,"color":"green"}));}
        }
    }).await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_table_factory {
    // snippet table-output-factory 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_table_factory_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_factory_table),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:factory-table", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/table-output-oracle.json"
                    ))
                    .unwrap();
                    let expected = cases
                        .iter()
                        .find(|c| {
                            c["mode"] == "factory"
                                && c["depth"] == 1
                                && c["section"] == false
                                && c["level"] == 32
                                && c["decorated"] == serde_json::json!(flag == "--ansi")
                                && c["before"] == false
                                && c["custom_guide"] == false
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

mod locale_style_tables {
    // snippet style-table-helpers 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_style_tables_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_style_tables),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:style-tables", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/style-table-oracle.json"
                    ))
                    .unwrap();
                    let mut expected = String::new();
                    for (mode, variant) in [("table", 0), ("horizontal", 7), ("definition", 0)] {
                        let case = cases
                            .iter()
                            .find(|c| {
                                c["mode"] == mode
                                    && c["variant"] == variant
                                    && c["depth"] == 1
                                    && c["section"] == false
                                    && c["level"] == 32
                                    && c["decorated"] == serde_json::json!(flag == "--ansi")
                            })
                            .unwrap();
                        expected.push_str(case["output"].as_str().unwrap());
                    }
                    assert_eq!(output.stdout, expected);
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_style_interface {
    // snippet style-interface 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_style_interface_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_style_interface),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app),async {
        for flag in ["--no-ansi","--ansi","--quiet","--silent"] {
            let mut output=Output::default();
            assert_eq!(Artisan::call("reports:interface",&[flag.into()],&mut output).await.unwrap(),0);
            if flag=="--quiet" || flag=="--silent" {assert!(output.stdout.is_empty());}
            else {let cases:Vec<serde_json::Value>=serde_json::from_str(include_str!("../.agents/project/audits/artisan-tutorial/style-interface-docs-oracle.json")).unwrap();let expected=cases.iter().find(|c|c["level"]==32&&c["decorated"]==serde_json::json!(flag=="--ansi")).unwrap();assert_eq!(output.stdout,expected["output"].as_str().unwrap());}
        }
    }).await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_error_style {
    // snippet error-style 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_error_style_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_error_style),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:error-style", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/error-style-docs-oracle.json"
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

mod locale_tree_nodes {
    // snippet tree-nodes 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_tree_nodes_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_tree_nodes),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:tree-nodes", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert_eq!(output.stdout, "Project:3\n");
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_trees {
    // snippet trees 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_trees_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_tree_output),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("reports:trees", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
                        "../.agents/project/audits/artisan-tutorial/tree-docs-oracle.json"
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

mod locale_mutators {
    // snippet component-mutators 0

    #[test]
    fn formal_component_mutators_example() {
        assert_eq!(
            transform_component_text("Created [report].").unwrap(),
            "Created <options=bold>[report]</>"
        );
        assert_eq!(transform_component_text("").unwrap(), "");
    }
}
