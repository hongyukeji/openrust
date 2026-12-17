use std::{error::Error, fs};

use openrust::{
    config::EnvironmentFile,
    testing::{MakesConsoleRequests as _, TestApp},
};

#[tokio::test]
async fn interactive_selection_saves_only_the_confirmed_connection()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let fixture = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|_, _| {
                Ok([
                    ("app".into(), serde_json::json!({"locale":"en"})),
                    (
                        "ai".into(),
                        serde_json::json!({"default":null,"providers":{
                            "alpha":{"models":{"text":{"default_env":"ALPHA_MODEL"}}},
                            "beta":{"models":{"text":{"default_env":"BETA_MODEL"}}}
                        }}),
                    ),
                ]
                .into())
            })
    })?;
    let path = fixture.root().join(".env.testing");
    let original = "ALPHA_MODEL=original\n";
    fs::write(&path, original)?;
    let command = "ai:select-model --model=MixedCase/Model --save --default";
    for confirmed in [false, true] {
        fixture
            .app()
            .command(command)
            .expects_choice("Choose an AI connection", "beta")
            .expects_confirmation("Save the model for beta in BETA_MODEL?", confirmed)
            .await
            .assert_successful();
        if !confirmed {
            assert_eq!(fs::read_to_string(&path)?, original);
        }
    }
    let file = EnvironmentFile::open(&path)?;
    assert_eq!(file.get("ALPHA_MODEL")?.as_deref(), Some("original"));
    assert_eq!(file.get("BETA_MODEL")?.as_deref(), Some("MixedCase/Model"));
    assert_eq!(file.get("AI_PROVIDER")?.as_deref(), Some("beta"));
    Ok(())
}

#[tokio::test]
async fn selection_only_writes_when_requested_and_preserves_other_entries()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    serde_json::json!({"locale":"en","fallback_locale":"en"}),
                )]
                .into())
            })
    })?;
    let path = app.root().join(".env.testing");
    let original = "# existing comments\nDEEPSEEK_MODEL=previous\n";
    fs::write(&path, original)?;
    app.artisan([
        "ai:select-model",
        "deepseek",
        "--model=MixedCase/Model",
        "--no-interaction",
    ])
    .await
    .assert_successful()
    .expects_output("MixedCase/Model");
    assert_eq!(fs::read_to_string(&path)?, original);
    app.artisan(["ai:select-model", "deepseek", "--no-interaction"])
        .await
        .assert_exit_code(1);
    assert_eq!(fs::read_to_string(&path)?, original);
    app.artisan([
        "ai:select-model",
        "deepseek",
        "--model=MixedCase/Model",
        "--save",
        "--default",
        "--no-interaction",
    ])
    .await
    .assert_successful();
    let file = EnvironmentFile::open(&path)?;
    assert_eq!(
        file.get("DEEPSEEK_MODEL")?.as_deref(),
        Some("MixedCase/Model")
    );
    assert_eq!(file.get("AI_PROVIDER")?.as_deref(), Some("deepseek"));
    assert!(fs::read_to_string(&path)?.starts_with("# existing comments\n"));
    Ok(())
}
