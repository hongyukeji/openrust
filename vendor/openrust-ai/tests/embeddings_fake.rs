use std::{error::Error, time::Duration};

use openrust::{
    foundation::configuration::Routing,
    http::{HttpError, Response, StatusCode},
    support::facades::Route,
    testing::TestApp,
};
use openrust_ai::{AiError, Embeddings};
use serde_json::{Value, json};

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

fn application() -> Result<TestApp, Box<dyn Error + Send + Sync>> {
    TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    serde_json::json!({"locale":"en","fallback_locale":"en"}),
                )]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/has-fake", || async {
                    Response::json(
                        StatusCode::OK,
                        json!({"faked":Embeddings::is_faked().unwrap()}),
                    )
                })?;
                Route::get("/fake", || async {
                    let sequence =
                        Embeddings::fake([vec![vec![0.1, 0.2], vec![0.3, 0.4]]]).unwrap();
                    sequence.prevent_stray_embeddings(true);
                    Embeddings::assert_nothing_generated();
                    let vectors = Embeddings::r#for(["first", "second"])
                        .unwrap()
                        .dimensions(2)
                        .timeout(Duration::from_secs(5))
                        .cache(None, None)
                        .with_provider_options(
                            "openai",
                            serde_json::from_value(json!({"user":"selected"})).unwrap(),
                        )
                        .with_provider_options(
                            "other",
                            serde_json::from_value(json!({"user":"unused"})).unwrap(),
                        )
                        .generate_with(Some("openai"), Some("fixture"))
                        .await
                        .unwrap();
                    assert_eq!(vectors.len(), 2);
                    assert!(!vectors.is_empty());
                    assert_eq!(vectors.first(), Some([0.1, 0.2].as_slice()));
                    assert!(
                        (&vectors)
                            .into_iter()
                            .map(Vec::as_slice)
                            .eq([[0.1, 0.2].as_slice(), [0.3, 0.4].as_slice(),])
                    );
                    assert_eq!(vectors.model, "fixture");
                    assert_eq!(vectors.usage.prompt_tokens, None);
                    assert!(vectors.into_iter().eq([vec![0.1, 0.2], vec![0.3, 0.4]]));
                    Embeddings::assert_generated(|request| {
                        request.inputs == ["first", "second"]
                            && request.dimensions == Some(2)
                            && request.timeout == Duration::from_secs(5)
                            && request.provider.as_deref() == Some("openai")
                            && request.provider_options["user"] == "selected"
                    });
                    let exhausted = Embeddings::r#for(["other"]).unwrap().generate().await;
                    assert_eq!(exhausted, Err(AiError::FakeExhausted));
                    Embeddings::assert_not_generated(|request| request.inputs == ["other"]);

                    Embeddings::fake_with(|request| {
                        Ok(vec![vec![request.inputs.len() as f32, 0.5]])
                    })
                    .unwrap();
                    let callback = Embeddings::r#for(["input"])
                        .unwrap()
                        .generate()
                        .await
                        .unwrap();
                    assert_eq!(callback.embeddings, [[1.0, 0.5]]);

                    Embeddings::fake([]).unwrap();
                    let generated = Embeddings::r#for(["auto"])
                        .unwrap()
                        .dimensions(12)
                        .generate()
                        .await
                        .unwrap();
                    let first = generated.first().unwrap();
                    assert_eq!(first.len(), 12);
                    assert!(
                        (first.iter().map(|value| value * value).sum::<f32>() - 1.0).abs() < 0.0001
                    );
                    assert!(Embeddings::fake_embedding(0).is_err());
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })
}

#[tokio::test]
async fn embeddings_fake_scripts_responses_and_stays_inside_the_application() -> TestResult {
    let mut first = application()?;
    let mut second = application()?;
    assert_eq!(first.get("/fake").await?.status(), StatusCode::OK);
    assert_eq!(
        first.get("/has-fake").await?.try_json::<Value>()?["faked"],
        true
    );
    assert_eq!(
        second.get("/has-fake").await?.try_json::<Value>()?["faked"],
        false
    );
    Ok(())
}
