use openrust::testing::prelude::*;

mod handler {
    use openrust::prelude::*;

    pub fn route(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async { Ok(Response::new((StatusCode::OK, Body::from("ready")))) })
    }
}

#[tokio::test]
async fn both_preludes_compile_and_dispatch_a_route() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([("app".into(), json!({"env": "testing", "locale": "en"}))].into())
            })
            .with_commands(|artisan| {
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
