use openrust::testing::prelude::*;

mod handler {
    use openrust::prelude::*;

    pub fn route(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async { Ok(Response::new((StatusCode::OK, Body::from("ready")))) })
    }
}

#[tokio::test]
async fn test_commands_script_prompts_and_signals_through_artisan() {
    use openrust::console::{
        AsyncCommandCallback, ChoiceQuestion, ConsoleError, ConsoleStyle, Question,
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
                "prelude:signal",
                AsyncCommandCallback::new(|_, input, output| {
                    Box::pin(async move {
                        let signal = std::sync::Arc::new(tokio::sync::Notify::new());
                        let wake = signal.clone();
                        input
                            .io(output)
                            .trap(Signal::Interrupt, move |_| wake.notify_one())?;
                        signal.notified().await;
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
            .with_routing(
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
