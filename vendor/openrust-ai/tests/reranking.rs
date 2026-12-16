use std::{error::Error, fs, time::Duration};

use openrust::{
    foundation::configuration::Routing,
    http::{HttpError, Response, StatusCode},
    support::facades::Route,
    testing::TestApp,
};
use openrust_ai::{AiError, ProviderTarget, Reranking, events::RerankingFailedOver};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

#[tokio::test]
async fn reranking_failover_preserves_model_selection_and_terminal_errors() -> TestResult {
    use openrust::{
        http::client::{Factory, Response as ClientResponse},
        support::facades::Event,
    };
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|_, env| {
                let mut ai = openrust_ai::default_config(env)?;
                for name in ["primary", "backup"] {
                    ai["providers"][name] = json!({
                        "driver":"cohere",
                        "url":format!("https://{name}.fixture.invalid/v2"),
                        "models":{"reranking":{"default":"first-model"}}
                    });
                }
                Ok([
                    ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                    ("ai".into(), ai),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/probe", || async {
                    let pending = || {
                        Reranking::of(["first", "second"])
                            .unwrap()
                            .limit(1)
                            .with_providers([
                                ProviderTarget::new("primary"),
                                ProviderTarget::new("backup").with_model("second-model"),
                            ])
                    };
                    let result = pending().rerank("normal").await.unwrap();
                    assert_eq!(result.provider, "backup");
                    assert_eq!(result.model, "second-model");
                    assert_eq!(result.first().unwrap().index, 1);
                    assert_eq!(
                        pending().rerank("denied").await,
                        Err(AiError::ProviderAuthenticationFailed)
                    );
                    assert_eq!(
                        pending()
                            .rerank_with("normal", Some("primary"), Some("explicit"))
                            .await,
                        Err(AiError::ProviderRateLimited),
                    );
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    app.boot().await?;
    let events = app
        .app()
        .scope(async { Event::fake(&[RerankingFailedOver::NAME]) })
        .await?;
    let calls = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let observed = calls.clone();
    app.app().make::<Factory>().await?.fake(move |request| {
        let body: Value =
            serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
        let host = request.url().host_str().unwrap();
        observed
            .lock()
            .unwrap()
            .push((host.to_owned(), body["model"].as_str().unwrap().to_owned()));
        let (status, response) = match host {
            "primary.fixture.invalid" if body["query"] == "denied" => {
                (StatusCode::UNAUTHORIZED, json!({}))
            }
            "primary.fixture.invalid" => (StatusCode::TOO_MANY_REQUESTS, json!({})),
            "backup.fixture.invalid" => {
                assert_eq!(body["documents"], json!(["first", "second"]));
                assert_eq!(body["top_n"], 1);
                (
                    StatusCode::OK,
                    json!({"results":[{"index":1,"relevance_score":0.9}]}),
                )
            }
            _ => panic!("意外的重排序连接"),
        };
        Some(Ok(ClientResponse::new(
            status,
            http::HeaderMap::new(),
            response.to_string(),
        )))
    });
    app.get("/probe").await?.assert_ok();
    events.assert_dispatched_times(RerankingFailedOver::NAME, 1);
    let recorded = events.dispatched(RerankingFailedOver::NAME);
    let event = (recorded[0].as_ref() as &dyn std::any::Any)
        .downcast_ref::<RerankingFailedOver>()
        .unwrap();
    assert_eq!(event.provider, "primary");
    assert_eq!(event.model.as_deref(), Some("first-model"));
    assert_eq!(event.error, AiError::ProviderRateLimited);
    assert!(
        calls
            .lock()
            .unwrap()
            .iter()
            .map(|(host, model)| (host.as_str(), model.as_str()))
            .eq([
                ("primary.fixture.invalid", "first-model"),
                ("backup.fixture.invalid", "second-model"),
                ("primary.fixture.invalid", "first-model"),
                ("primary.fixture.invalid", "explicit"),
            ])
    );
    Ok(())
}

#[tokio::test]
async fn native_reranking_drivers_preserve_original_indexes() -> TestResult {
    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", upstream.local_addr()?);
    let hits = tokio::spawn(async move {
        let expected = [
            (
                "cohere/v2",
                "top_n",
                "results",
                "cohere-key",
                "cohere-default",
                false,
            ),
            ("jina/v1", "top_n", "results", "jina-key", "selected", false),
            (
                "voyage/v1",
                "top_k",
                "data",
                "voyage-key",
                "selected",
                false,
            ),
            (
                "router/api/v1",
                "top_n",
                "results",
                "router-key",
                "selected",
                false,
            ),
            (
                "cohere/v2",
                "top_n",
                "results",
                "cohere-key",
                "cohere-default",
                true,
            ),
        ];
        for (path, limit, field, token, model, duplicate) in expected {
            let (socket, _) = timeout(Duration::from_secs(5), upstream.accept())
                .await
                .unwrap()
                .unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            assert_eq!(line.trim_end(), format!("POST /{path}/rerank HTTP/1.1"));
            let mut size = 0;
            let mut authorized = false;
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                let (key, value) = line.split_once(':').unwrap();
                if key.eq_ignore_ascii_case("content-length") {
                    size = value.trim().parse().unwrap();
                }
                if key.eq_ignore_ascii_case("authorization") {
                    authorized = value.trim() == format!("Bearer {token}");
                }
            }
            assert!(authorized);
            let mut bytes = vec![0; size];
            socket.read_exact(&mut bytes).await.unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["model"], model);
            assert_eq!(body["query"], "How do I return an item?");
            assert_eq!(body[limit], 2);
            assert_eq!(
                body["documents"],
                json!(["Shipping", "Exchanges", "Returns"])
            );

            let mut response = if path == "cohere/v2" {
                json!({"meta":{"billed_units":{"input_tokens":17,"search_units":1}}})
            } else {
                json!({"model":"actual","usage":{"total_tokens":18}})
            };
            response[field] = json!([
                {"index":2,"relevance_score":0.92},
                {"index":if duplicate {2} else {0},"relevance_score":0.31},
            ]);
            let payload = response.to_string();
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len(),
            );
            socket.get_mut().write_all(head.as_bytes()).await.unwrap();
            socket
                .get_mut()
                .write_all(payload.as_bytes())
                .await
                .unwrap();
        }
    });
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
            .with_route_files(Routing::default().web(|| {
                Route::get("/rerank", || async {
                    let documents = ["Shipping", "Exchanges", "Returns"];
                    let query = "How do I return an item?";
                    assert!(Reranking::of(["   "]).is_err());
                    assert!(matches!(
                        Reranking::of(documents)
                            .unwrap()
                            .limit(0)
                            .rerank(query)
                            .await,
                        Err(AiError::InvalidConfiguration(_))
                    ));
                    let first = Reranking::of(documents)
                        .unwrap()
                        .limit(2)
                        .rerank(query)
                        .await
                        .unwrap();
                    assert_eq!(first.provider, "cohere");
                    assert_eq!(first.model, "cohere-default");
                    assert_eq!(first.usage.prompt_tokens, Some(17));
                    assert_eq!(documents[first.first().unwrap().index], "Returns");
                    for provider in ["jina", "voyageai", "openrouter"] {
                        let reranked = Reranking::of(documents)
                            .unwrap()
                            .limit(2)
                            .rerank_with(query, Some(provider), Some("selected"))
                            .await
                            .unwrap();
                        assert_eq!(reranked.provider, provider);
                        assert_eq!(reranked.model, "actual");
                        assert_eq!(reranked.len(), 2);
                        assert!(!reranked.is_empty());
                        assert!((&reranked).into_iter().map(|item| item.index).eq([2, 0]));
                        assert_eq!(reranked.usage.prompt_tokens, Some(18));
                        assert!(reranked.into_iter().map(|item| item.index).eq([2, 0]));
                    }
                    assert_eq!(
                        Reranking::of(documents)
                            .unwrap()
                            .limit(2)
                            .rerank(query)
                            .await,
                        Err(AiError::InvalidResponse)
                    );
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_RERANKING_PROVIDER=cohere\nCOHERE_URL={url}/cohere/v2\nCOHERE_API_KEY=cohere-key\nCOHERE_RERANK_MODEL=cohere-default\nJINA_URL={url}/jina/v1\nJINA_API_KEY=jina-key\nVOYAGE_URL={url}/voyage/v1\nVOYAGE_API_KEY=voyage-key\nOPENROUTER_URL={url}/router/api/v1\nOPENROUTER_API_KEY=router-key\n"
        ),
    )?;
    assert_eq!(app.get("/rerank").await?.status(), StatusCode::OK);
    hits.await?;
    Ok(())
}

#[tokio::test]
async fn reranking_fake_intercepts_the_sdk_and_preserves_collection_items() -> TestResult {
    use openrust::support::Collection;
    use openrust_ai::{RankedDocument, RerankingOptions, RerankingResponse, Reranks, Usage};

    let upstream = TcpListener::bind("127.0.0.1:0").await?;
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
            .with_route_files(Routing::default().web(|| {
                Route::get("/fake-rerank", || async {
                    assert!(!Reranking::is_faked().unwrap());
                    let result = RankedDocument {
                        index: 1,
                        relevance_score: 0.97,
                    };
                    let fake = Reranking::fake([RerankingResponse {
                        results: vec![result],
                        usage: Usage {
                            prompt_tokens: Some(6),
                            completion_tokens: None,
                            ..Usage::default()
                        },
                        provider: "fixture".into(),
                        model: "selected-model".into(),
                    }
                    .into()])
                    .unwrap();
                    fake.prevent_stray_rerankings(true);
                    Reranking::assert_nothing_reranked().unwrap();
                    let response = Reranking::of(["shipping", "returns"])
                        .unwrap()
                        .limit(1)
                        .rerank("refund")
                        .await
                        .unwrap();
                    assert_eq!(response.results[0].index, 1);
                    assert_eq!(response.usage.prompt_tokens, Some(6));
                    assert_eq!(response.model, "selected-model");
                    Reranking::assert_reranked(|request| {
                        request.query == "refund"
                            && request.provider.as_deref() == Some("cohere")
                            && request.model.as_deref() == Some("cohere-default")
                    })
                    .unwrap();
                    Reranking::assert_not_reranked(|request| request.query == "other").unwrap();
                    assert!(matches!(
                        Reranking::of(["shipping"]).unwrap().rerank("other").await,
                        Err(AiError::FakeExhausted)
                    ));

                    let fake = Reranking::fake_with(|request| {
                        assert_eq!(request.documents, ["shipping", "returns"]);
                        assert_eq!(request.query, "refund");
                        assert_eq!(request.limit, Some(1));
                        assert_eq!(request.timeout, Duration::from_secs(2));
                        Ok(vec![RankedDocument {
                            index: 1,
                            relevance_score: 0.8,
                        }]
                        .into())
                    })
                    .unwrap();
                    let catalog = Collection::make([(10, "shipping"), (42, "returns")]);
                    let ranked = catalog
                        .rerank_with(
                            |item| item.1.to_owned(),
                            "refund",
                            RerankingOptions {
                                limit: Some(1),
                                timeout: Some(Duration::from_secs(2)),
                                ..Default::default()
                            },
                        )
                        .await
                        .unwrap();
                    assert_eq!(
                        ranked.all().values().copied().collect::<Vec<_>>(),
                        [(42, "returns")]
                    );
                    assert_eq!(fake.recorded().len(), 1);

                    Reranking::fake([]).unwrap();
                    let default = Reranking::of(["a", "b", "c"])
                        .unwrap()
                        .limit(2)
                        .rerank("x")
                        .await
                        .unwrap();
                    assert_eq!(default.results.len(), 2);
                    assert_ne!(default.results[0].index, default.results[1].index);
                    assert!(
                        default.results[0].relevance_score > default.results[1].relevance_score
                    );
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_RERANKING_PROVIDER=cohere\nCOHERE_API_KEY=unused-fixture\nCOHERE_RERANK_MODEL=cohere-default\nCOHERE_URL=http://{}/v2\n",
            upstream.local_addr()?,
        ),
    )?;
    assert_eq!(app.get("/fake-rerank").await?.status(), StatusCode::OK);
    assert!(
        timeout(Duration::from_millis(100), upstream.accept())
            .await
            .is_err()
    );
    Ok(())
}
