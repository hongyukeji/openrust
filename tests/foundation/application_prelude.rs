use openrust::testing::prelude::*;

mod handler {
    use openrust::prelude::*;

    pub fn route(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async { Ok(Response::new((StatusCode::OK, Body::from("ready")))) })
    }
}

#[tokio::test]
async fn test_commands_script_prompts_and_signals_through_artisan() {
    #[derive(Clone, Debug, Eq, PartialEq)]
    enum Role {
        Reader,
        Editor,
    }
    use openrust::console::{
        AsyncCommandCallback, ChoiceQuestion, ConsoleError, ConsoleStyle, PromptError, Question,
        QuestionCallback, Signal,
    };
    use std::future::IntoFuture;

    let fixture = TestApp::create(|builder| {
        builder.with_artisan_commands(|artisan| {
            artisan.command_with(
                "prelude:prompts",
                AsyncCommandCallback::new(|_, input, output| {
                    Box::pin(async move {
                        let mut style = ConsoleStyle::new(input, output);
                        let name = style.ask("Name?").await?.unwrap();
                        let confirmation = style.confirm("Proceed?").await?;
                        let mut password = Question::new("Password?", None)?;
                        password.set_hidden(true)?;
                        password.set_validator(Some(QuestionCallback::sync(|answer| {
                            if answer == "fixture-password" {
                                Ok(answer)
                            } else {
                                Err(ConsoleError::new(format!("rejected {answer}")))
                            }
                        })));
                        let password = style.ask_question(&password).await?;
                        assert_eq!(password, "fixture-password");
                        let selected = style.choice("Role?", ["reader", "editor"]).await?;
                        let mut choices = ChoiceQuestion::new("Tags?", ["ui", "data"], None)?;
                        choices.set_multiselect(true);
                        let tags = style.ask_question(choices.as_question()).await?;
                        output
                            .stdout
                            .push_str(&format!("{name}/{confirmation}/{selected}/{tags}"));
                        Ok(0)
                    })
                }),
            )?;
            artisan.command_with(
                "prelude:progress",
                AsyncCommandCallback::new(|_, input, output| {
                    Box::pin(async move {
                        let mut io = input.io(output);
                        let results = io
                            .progress_each("Import", [3, 7], |item, mut update| async move {
                                assert_eq!(update.length(), Some(2));
                                update.message(format!("Row {item}")).hint("{row}");
                                Ok(item * 2)
                            })
                            .await
                            .map_err(|error| ConsoleError::new(error.to_string()))?;
                        let group = io
                            .progress_group("Index")
                            .map_err(ConsoleError::from_source)?;
                        let mut bar = group
                            .progress(2, "Rows")
                            .map_err(ConsoleError::from_source)?;
                        let task = group.spinner("Cache").map_err(ConsoleError::from_source)?;
                        bar.advance(5);
                        assert_eq!(bar.position(), 2);
                        bar.finish("Indexed").map_err(ConsoleError::from_source)?;
                        drop(task);
                        group.finish("Done").map_err(ConsoleError::from_source)?;
                        io.line(format!("{results:?}"));
                        Ok(0)
                    })
                }),
            )?;
            artisan.command_with(
                "prelude:progress-errors",
                AsyncCommandCallback::new(|_, input, output| {
                    Box::pin(async move {
                        let mut io = input.io(output);
                        let cancelled = io
                            .spin("Refresh", || async {
                                tokio::task::yield_now().await;
                                Err::<(), _>(PromptError::Cancelled.into())
                            })
                            .await
                            .unwrap_err();
                        assert!(matches!(
                            cancelled.downcast_ref::<PromptError>(),
                            Some(PromptError::Cancelled)
                        ));
                        let error = io
                            .progress_each("Import", [1, 2, 3], |row, mut update| async move {
                                assert!(row < 3);
                                update.message(format!("Row {row}"));
                                tokio::task::yield_now().await;
                                if row == 2 {
                                    return Err(std::io::Error::other("row failure").into());
                                }
                                Ok(row)
                            })
                            .await
                            .unwrap_err();
                        assert_eq!(
                            error.downcast_ref::<std::io::Error>().unwrap().to_string(),
                            "row failure"
                        );
                        Ok(23)
                    })
                }),
            )?;
            artisan.command_with(
                "prelude:table",
                AsyncCommandCallback::new(|_, input, output| {
                    Box::pin(async move {
                        input
                            .io(output)
                            .table(["Name", "Status"], [["中文", "Ready\nNext"]]);
                        Ok(0)
                    })
                }),
            )?;
            artisan.command_with(
                "prelude:markup",
                AsyncCommandCallback::new(|_, input, output| {
                    Box::pin(async move {
                        let mut io = input.io(output);
                        io.line("<fg=red>raw</>");
                        io.new_line();
                        io.markup("<fg=sky-400>A <bg=#abc;options=bold>B</> C</>");
                        io.markup("<fg=unknown>literal</>");
                        let text = openrust::console::escape_markup(
                            "user\\</><fg=red>literal</>\x1b[2J\x07",
                        );
                        io.markup(format!("<fg=green>{text}</>"));
                        io.ensure_written().map_err(ConsoleError::from_source)?;
                        Ok(0)
                    })
                }),
            )?;
            artisan.command_with(
                "prelude:status",
                AsyncCommandCallback::new(|_, input, output| {
                    Box::pin(async move {
                        let mut io = input.io(output);
                        io.info("info");
                        io.step("step");
                        io.success("success");
                        io.warn("warning");
                        io.note("title", "first\n\nthird");
                        io.error("error");
                        Ok(0)
                    })
                }),
            )?;
            artisan.command_with(
                "prelude:verbosity",
                AsyncCommandCallback::new(|_, input, output| {
                    Box::pin(async move {
                        use openrust::console::Verbosity;
                        let mut io = input.io(output);
                        assert_eq!(
                            input.option("verbose"),
                            Some(serde_json::Value::Bool(io.is_verbose()))
                        );
                        assert!(!io.is_interactive());
                        assert_eq!(io.is_quiet(), io.verbosity() == Verbosity::Quiet);
                        assert_eq!(io.is_verbose(), io.verbosity() >= Verbosity::Verbose);
                        assert_eq!(
                            io.is_very_verbose(),
                            io.verbosity() >= Verbosity::VeryVerbose
                        );
                        assert_eq!(io.is_debug(), io.verbosity() == Verbosity::Debug);
                        io.verbose("first");
                        io.very_verbose("second");
                        io.debug("<debug>");
                        Ok(0)
                    })
                }),
            )?;
            artisan.command_with(
                "prelude:prompt-errors",
                AsyncCommandCallback::new(|_, input, output| {
                    Box::pin(async move {
                        let mut io = input.io(output);
                        assert!(matches!(
                            io.ask("Name?").await,
                            Err(PromptError::NonInteractive(question)) if question == "Name?"
                        ));
                        assert!(matches!(
                            io.ask("Notes?").multiline().autocomplete(["sample"]).await,
                            Err(PromptError::InvalidConfiguration { .. })
                        ));
                        assert!(matches!(
                            io.choice("Role?", ["reader", "reader"]).await,
                            Err(PromptError::InvalidChoice { .. })
                        ));
                        let secret = io
                            .password("Secret?")
                            .default("hidden-value")
                            .validate(|value| Err(format!("rejected {value}")))
                            .await
                            .unwrap_err();
                        assert!(matches!(&secret, PromptError::InvalidAnswer { .. }));
                        assert!(!secret.to_string().contains("hidden-value"));
                        Err(ConsoleError::from(PromptError::Cancelled))
                    })
                }),
            )?;
            artisan.command_with(
                "prelude:typed-prompts",
                AsyncCommandCallback::new(|_, input, output| {
                    Box::pin(async move {
                        let mut io = input.io(output);
                        let name = io
                            .ask("Name?")
                            .default("Ada")
                            .required(true)
                            .autocomplete(["Ada", "Grace"])
                            .await?;
                        let password = io
                            .password("Secret?")
                            .default("fixture-secret")
                            .required(true);
                        assert!(!format!("{password:?}").contains("fixture-secret"));
                        password
                            .validate(|value| (value.len() >= 4).then_some(()).ok_or("too short"))
                            .await?;
                        let accepted = io.confirm("Accept?").default(false).await?;
                        io.line(format!("{name}/{accepted}"));
                        Ok(0)
                    })
                }),
            )?;
            artisan.command_with(
                "prelude:menu",
                AsyncCommandCallback::new(|_, input, output| {
                    Box::pin(async move {
                        use openrust::console::Choice;
                        let roles = || {
                            [
                                Choice::new(Role::Reader, "Read"),
                                Choice::new(Role::Editor, "Edit").hint("Write access"),
                            ]
                        };
                        let mut io = input.io(output);
                        let role = io.choice("Role?", roles()).default(Role::Reader).await?;
                        let scopes = io
                            .multiselect("Scopes?", roles())
                            .default([Role::Reader])
                            .required(true)
                            .await?;
                        io.line(format!("{role:?}/{scopes:?}"));
                        Ok(0)
                    })
                }),
            )?;
            artisan.command_with(
                "prelude:signal",
                AsyncCommandCallback::new(|_, input, output| {
                    Box::pin(async move {
                        let io = input.io(output);
                        assert_eq!(
                            io.trap([], |_| {}).unwrap_err().kind(),
                            std::io::ErrorKind::InvalidInput
                        );
                        #[cfg(unix)]
                        assert_eq!(
                            io.trap(Signal::Unix(9), |_| {}).unwrap_err().kind(),
                            std::io::ErrorKind::InvalidInput
                        );
                        let shutdown = io.trap_shutdown()?;
                        assert!(!shutdown.is_requested());
                        let signal = std::sync::Arc::new(tokio::sync::Notify::new());
                        let wake = signal.clone();
                        let mut deliveries = 0;
                        io.trap([Signal::Interrupt, Signal::Interrupt], move |received| {
                            deliveries += 1;
                            assert_eq!(deliveries, 1);
                            assert_eq!(received, Signal::Interrupt);
                            wake.notify_one();
                        })?;
                        signal.notified().await;
                        shutdown.clone().wait().await;
                        assert!(shutdown.is_requested());
                        output.stdout.push_str("signal received");
                        Ok(0)
                    })
                }),
            )?;
            Ok(())
        })
    })
    .unwrap();
    let app = fixture.app();
    let progress = app.command("prelude:progress").await;
    assert_eq!(progress.assert_successful().output(), "[6, 14]\n");
    assert_eq!(
        progress.error_output(),
        "Import\nImport\nIndex\nRows\nCache\nIndexed\nCancelled: Cache\nDone\n"
    );
    let quiet = app.command("prelude:progress -q").await;
    quiet.assert_successful().assert_no_output();
    assert!(quiet.error_output().is_empty());
    for (command, expected) in [
        (
            "prelude:progress-errors",
            "Refresh\nCancelled: Refresh\nImport\nFailed: Row 2\n",
        ),
        ("prelude:progress-errors -q", ""),
    ] {
        let result = app.command(command).await;
        assert_eq!(result.assert_exit_code(23).output(), "");
        assert_eq!(result.error_output(), expected);
    }
    let table = app.command("prelude:table").await;
    table
        .assert_successful()
        .assert_output_contains("│ 中文 ┆ Ready")
        .assert_output_contains("│      ┆ Next");
    assert!(table.error_output().is_empty());
    app.command("prelude:table -q")
        .await
        .assert_successful()
        .assert_no_output();
    let markup = app.command("prelude:markup").await;
    assert_eq!(
        markup.assert_successful().output(),
        "<fg=red>raw</>\n\nA B C\n<fg=unknown>literal</>\nuser\\</><fg=red>literal</>\n"
    );
    assert!(markup.error_output().is_empty());
    app.command("prelude:markup -q")
        .await
        .assert_successful()
        .assert_no_output();
    for (command, expected) in [
        (
            "prelude:status",
            "info\nstep\nsuccess\nwarning\ntitle\nfirst\n\nthird\nerror\n",
        ),
        ("prelude:status -q", "error\n"),
        ("prelude:status --silent", ""),
    ] {
        let result = app.command(command).await;
        assert_eq!(result.assert_successful().output(), "");
        assert_eq!(result.error_output(), expected);
    }
    for (command, expected) in [
        ("prelude:verbosity", ""),
        ("prelude:verbosity -q", ""),
        ("prelude:verbosity -v", "first\n"),
        ("-v prelude:verbosity", "first\n"),
        ("-nv prelude:verbosity -v", "first\nsecond\n"),
        ("prelude:verbosity -vv", "first\nsecond\n"),
        ("prelude:verbosity -vvv", "first\nsecond\n<debug>\n"),
        ("-v prelude:verbosity -v", "first\nsecond\n"),
        (
            "--verbose prelude:verbosity -vv",
            "first\nsecond\n<debug>\n",
        ),
        (
            "-vv prelude:verbosity --verbose",
            "first\nsecond\n<debug>\n",
        ),
    ] {
        let result = app.command(command).await;
        assert_eq!(result.assert_successful().output(), "");
        assert_eq!(result.error_output(), expected);
    }
    for command in [
        "--quiet --help",
        "--help -qn",
        "prelude:verbosity -q --help",
    ] {
        app.command(command)
            .await
            .assert_successful()
            .assert_no_output();
    }
    for command in [
        "prelude:verbosity -q --unknown",
        "prelude:verbosity -q -v",
        "-q prelude:verbosity -v",
        "-v prelude:verbosity --quiet",
    ] {
        let result = app.command(command).await;
        assert_eq!(result.assert_exit_code(2).output(), "");
        assert!(!result.error_output().is_empty());
    }
    app.command("prelude:prompt-errors -n")
        .await
        .assert_exit_code(130)
        .assert_output_missing("hidden-value")
        .assert_error_output_missing("hidden-value");
    app.command("prelude:typed-prompts")
        .await
        .assert_successful()
        .assert_output_contains("Ada/false")
        .assert_output_missing("fixture-secret");
    let typed = app
        .command("prelude:typed-prompts")
        .expects_question("Name?", "Grace")
        .expects_password("Secret?", "script-secret")
        .expects_confirmation("Accept?", true)
        .await;
    typed
        .assert_successful()
        .assert_output_contains("Grace/true")
        .assert_output_missing("script-secret")
        .assert_error_output_missing("script-secret");
    assert_eq!(typed.questions(), ["Name?", "Secret?", "Accept?"]);
    app.command("prelude:typed-prompts -q")
        .expects_question("Name?", "Grace")
        .expects_password("Secret?", "script-secret")
        .expects_confirmation("Accept?", true)
        .await
        .assert_successful()
        .assert_asked("Accept?")
        .assert_no_output();
    let quiet = app.command("-qn prelude:menu").await;
    quiet.assert_successful().assert_no_output();
    assert_eq!(quiet.questions(), ["Role?", "Scopes?"]);
    let unused = tokio::spawn(
        app.command("prelude:typed-prompts --no-interaction")
            .expects_question("Name?", "unused-answer")
            .into_future(),
    )
    .await
    .unwrap_err()
    .into_panic();
    let diagnostic = unused.downcast_ref::<String>().unwrap();
    assert!(diagnostic.contains("命令未询问预期问题"));
    assert!(diagnostic.contains("Ada/false"));
    assert!(!diagnostic.contains("unused-answer"));
    app.command("prelude:menu")
        .await
        .assert_successful()
        .assert_output_contains("Reader/[Reader]");
    app.command("prelude:menu")
        .expects_choice("Role?", Role::Editor)
        .expects_multiselect("Scopes?", [Role::Editor, Role::Reader])
        .await
        .assert_successful()
        .assert_output_contains("Editor/[Reader, Editor]");
    let scripted = app
        .command("prelude:prompts")
        .expects_question("Name?", "Ada")
        .expects_confirmation("Proceed?", true)
        .expects_password("Password?", "fixture-password")
        .expects_choice("Role?", "editor")
        .expects_multiselect("Tags?", ["data", "ui"]);
    assert!(!format!("{scripted:?}").contains("fixture-password"));
    let result = scripted.await;
    result
        .assert_successful()
        .assert_asked("Password?")
        .assert_output_contains(r#"Ada/true/"editor"/["data","ui"]"#)
        .assert_output_missing("fixture-password");
    assert_eq!(
        result.questions(),
        ["Name?", "Proceed?", "Password?", "Role?", "Tags?"]
    );

    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        app.command("prelude:signal")
            .sends_signal(Signal::Interrupt)
            .await
    })
    .await
    .expect("测试信号唤醒命令")
    .assert_successful()
    .expects_output("signal received");

    let missing = app.command("prelude:prompts").await;
    missing.assert_failed().assert_asked("Name?");

    let rejected = tokio::spawn(
        app.command("prelude:prompts")
            .expects_question("Name?", "Ada")
            .expects_confirmation("Proceed?", true)
            .expects_password("Password?", "should-not-appear")
            .into_future(),
    )
    .await
    .unwrap_err()
    .into_panic();
    let diagnostic = rejected.downcast_ref::<String>().unwrap();
    assert!(diagnostic.contains("拒绝了测试应答"));
    assert!(!diagnostic.contains("should-not-appear"));

    let unhandled = tokio::spawn(
        app.command("list")
            .sends_signal(Signal::Interrupt)
            .into_future(),
    )
    .await
    .unwrap_err()
    .into_panic();
    assert!(
        unhandled
            .downcast_ref::<String>()
            .unwrap()
            .contains("未处理预期信号")
    );
}

#[tokio::test]
async fn both_preludes_compile_and_dispatch_a_route() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"env": "testing", "locale": "en"}))].into())
            })
            .with_artisan_commands(|artisan| {
                artisan.command_with(
                    "prelude:literal {value}",
                    |input: &openrust::console::Input, output: &mut openrust::console::Output| {
                        let value = input.argument("value").unwrap();
                        output.stdout = value.as_str().unwrap().to_owned();
                        Ok(0)
                    },
                )?;
                Ok(())
            })
            .with_route_files(
                openrust::foundation::configuration::Routing::default().web(|| {
                    Route::get("/hello", handler::route)?;
                    Ok(())
                }),
            )
    })
    .unwrap();
    let _: &openrust::Application = app.app();
    app.get("/hello")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("ready");
    let command = app.artisan(["route:list", "--json"]).await;
    command.assert_successful();
    assert!(
        serde_json::from_str::<serde_json::Value>(&command.stdout)
            .unwrap()
            .is_array()
    );
    assert!(command.stdout.contains("hello"));

    let command = app.app().command("prelude:literal 'A B $HOME'").await;
    command.assert_successful().expects_output("A B $HOME");
    let command = app
        .app()
        .command_args(["prelude:literal", "quote's and spaces"])
        .await;
    command
        .assert_successful()
        .expects_output("quote's and spaces");
    let failed = app.app().command("prelude:literal").await;
    assert_ne!(failed.status, 0);
    assert!(!failed.stderr.is_empty());
}
