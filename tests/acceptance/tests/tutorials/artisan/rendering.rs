mod locale_component_data {
    // snippet component-data-scopes 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_component_data_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_component_data),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("components:data", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains(r#""active":true"#));
                    assert!(output.stdout.contains("Guest"));
                    assert!(output.stdout.contains("Calls:1"));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_component_compilation {
    // snippet component-markup-compilation 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_component_compilation_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_component_compilation),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("components:compile", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("Compiled &lt;report&gt;"));
                    assert!(output.stdout.contains("Custom:<strong>Ready</strong>"));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_component_rendering {
    // snippet component-markup-rendering 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_component_rendering_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_component_rendering),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("components:render", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("INFO"));
                    assert!(output.stdout.contains("Rendered <report>"));
                    assert!(output.stdout.contains("⇂ First"));
                    assert!(!output.stdout.contains("<div"));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_component_colors {
    // snippet component-color-breakpoints 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_component_colors_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_component_colors),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("components:colors", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("Palette"));
                    assert!(output.stdout.contains("<bg=#0f172a;fg=#fde68a>"));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_component_sizes {
    // snippet component-sizes-and-alignment 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_component_sizes_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_component_sizes),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("components:sizes", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("A                  B"));
                    assert!(output.stdout.contains("Half"));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_component_text {
    // snippet component-text-transforms 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_component_text_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_component_text),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("components:text", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("[X]mixed_words[Y]"));
                    assert!(output.stdout.contains("Mix…"));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_component_lists {
    // snippet component-list-elements 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_component_lists_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_component_lists),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("components:lists", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("• Alpha"));
                    assert!(output.stdout.contains("1. First"));
                    assert!(output.stdout.contains("2. Second"));
                    assert!(output.stdout.contains("────────────"));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_component_pre {
    // snippet component-preformatted-output 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_component_pre_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_component_pre),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("components:pre", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("One   "));
                    assert!(output.stdout.contains("Two   "));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_component_html_table {
    // snippet component-html-tables 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_component_table_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_component_table),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("components:table", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("Report"));
                    assert!(output.stdout.contains("Alpha"));
                    assert!(output.stdout.contains("12"));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}

mod locale_component_code {
    // snippet component-code-snippets 0
    use openrust::console::Output;

    use openrust::support::facades::{App, Facade as _};
    #[tokio::test]
    async fn formal_component_code_example() {
        let root = std::env::temp_dir().join(format!(
            "artisan-progress-doc-{}-{}",
            std::process::id(),
            module_path!()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = openrust::foundation::Application::configure_at(root.clone())
            .with_route_files(
                openrust::foundation::configuration::Routing::default()
                    .commands(register_component_code),
            )
            .create();
        app.boot().await.unwrap();
        App::set_facade_application(Some(&app), async {
            for flag in ["--no-ansi", "--ansi", "--quiet", "--silent"] {
                let mut output = Output::default();
                assert_eq!(
                    Artisan::call("components:code", &[flag.into()], &mut output)
                        .await
                        .unwrap(),
                    0
                );
                if flag == "--quiet" || flag == "--silent" {
                    assert!(output.stdout.is_empty());
                } else {
                    assert!(output.stdout.contains("first line"));
                    assert!(output.stdout.contains("second line"));
                    assert!(output.stdout.contains("➜"));
                }
            }
        })
        .await;
        std::fs::remove_dir_all(root).unwrap();
    }
}
