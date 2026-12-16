use std::{error::Error, sync::Arc, time::Duration};

use futures_util::StreamExt;
use openrust::{
    foundation::configuration::Routing,
    http::{HttpFuture, StatusCode, client::Response},
    support::facades::Route,
    testing::TestApp,
};
use openrust_ai::{
    AgentResponse, Ai, AiError, AiResult, GeminiBatchGateway, GeminiBatchRequest, GeminiBatches,
    GeminiCacheExpiration, GeminiCacheGateway, GeminiCacheRequest, GeminiCaches, TextPrompt,
    TextProvider,
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

struct CustomGeminiResources;

impl TextProvider for CustomGeminiResources {
    fn name(&self) -> &str {
        "custom-gemini"
    }

    fn default_text_model(&self) -> AiResult<&str> {
        Ok("demo")
    }

    fn generate_text<'a>(&'a self, _: TextPrompt<'a>) -> HttpFuture<'a, AiResult<AgentResponse>> {
        Box::pin(async { Err(AiError::EndpointNotSupported) })
    }

    fn gemini_cache_gateway(&self) -> Option<&dyn GeminiCacheGateway> {
        Some(self)
    }

    fn gemini_batch_gateway(&self) -> Option<&dyn GeminiBatchGateway> {
        Some(self)
    }
}

impl GeminiCacheGateway for CustomGeminiResources {
    fn cache_scope(&self) -> AiResult<String> {
        Ok("custom-cache-scope".into())
    }

    fn send_cache<'a>(
        &'a self,
        request: GeminiCacheRequest<'a>,
    ) -> HttpFuture<'a, AiResult<Response>> {
        Box::pin(async move {
            let GeminiCacheRequest::Create { model, content } = request else {
                panic!("意外的缓存请求");
            };
            assert_eq!(model, "demo");
            assert_eq!(content, &json!({"ttl":"60s"}));
            let body = json!({"name":"cachedContents/custom","model":"models/demo",
                "expireTime":"2030-01-01T00:00:00Z","usageMetadata":{"totalTokenCount":42}});
            Ok(Response::new(
                StatusCode::OK,
                Default::default(),
                body.to_string(),
            ))
        })
    }
}

impl GeminiBatchGateway for CustomGeminiResources {
    fn batch_scope(&self) -> AiResult<String> {
        Ok("custom-batch-scope".into())
    }

    fn send_batch<'a>(
        &'a self,
        request: GeminiBatchRequest<'a>,
    ) -> HttpFuture<'a, AiResult<Response>> {
        Box::pin(async move {
            let body = match request {
                GeminiBatchRequest::Generate { model, batch } => {
                    assert_eq!(model, "demo");
                    assert_eq!(batch, &json!({"displayName":"fixture"}));
                    json!({"name":"batches/custom","metadata":{"state":"JOB_STATE_PENDING"}})
                        .to_string()
                }
                GeminiBatchRequest::Get { name } => {
                    assert_eq!(name, "batches/custom");
                    json!({"name":"batches/custom","done":true,
                        "response":{"responsesFile":"files/custom-result"}})
                    .to_string()
                }
                GeminiBatchRequest::Download { file } => {
                    assert_eq!(file, "files/custom-result");
                    "{\"index\":0}\n".into()
                }
                _ => panic!("意外的批任务请求"),
            };
            Ok(Response::new(StatusCode::OK, Default::default(), body))
        })
    }
}

#[tokio::test]
async fn custom_provider_dispatches_gemini_resource_requests()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                    (
                        "ai".into(),
                        json!({"providers":{"custom":{"driver":"custom-gemini"}}}),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/custom-gemini-resources", || async {
                    Ai::manager()
                        .unwrap()
                        .extend("custom-gemini", |_| Ok(Arc::new(CustomGeminiResources)));
                    let provider = Ai::text_provider(Some("custom")).unwrap();
                    let catalog = Ai::models(Some("custom")).await.unwrap();
                    assert!(catalog.models.is_empty());
                    assert_eq!(catalog.discovery_error, Some(AiError::ModelsNotSupported));
                    assert_eq!(
                        provider
                            .gemini_cache_gateway()
                            .unwrap()
                            .cache_scope()
                            .unwrap(),
                        "custom-cache-scope"
                    );
                    assert_eq!(
                        provider
                            .gemini_batch_gateway()
                            .unwrap()
                            .batch_scope()
                            .unwrap(),
                        "custom-batch-scope"
                    );

                    let caches = GeminiCaches::for_connection("custom").unwrap();
                    let item = caches.create("demo", &json!({"ttl":"60s"})).await.unwrap();
                    assert_eq!(item.name, "cachedContents/custom");
                    assert_eq!(item.usage_metadata.unwrap()["totalTokenCount"], 42);

                    let batches = GeminiBatches::for_connection("custom").unwrap();
                    let job = batches
                        .generate("demo", &json!({"displayName":"fixture"}))
                        .await
                        .unwrap();
                    assert_eq!(job.state(), Some("JOB_STATE_PENDING"));
                    assert!(matches!(
                        batches.download("not-a-batch").await,
                        Err(AiError::InvalidPrompt)
                    ));
                    let mut stream = batches.download(&job.name).await.unwrap();
                    assert_eq!(
                        stream.next().await.unwrap().unwrap().as_ref(),
                        b"{\"index\":0}\n"
                    );
                    assert!(stream.next().await.is_none());
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    app.get("/custom-gemini-resources").await?.assert_ok();
    Ok(())
}

#[tokio::test]
async fn named_gemini_connection_supports_caches_and_batches()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let addr = upstream.local_addr()?;
    let fixture = tokio::spawn(async move {
        let cache = json!({"name":"cachedContents/context","model":"models/demo", "expireTime":"2030-01-01T00:00:00Z"});
        let pending = json!({"name":"batches/job","metadata":{"state":"JOB_STATE_PENDING"}});
        let completed =
            json!({"name":"batches/job","done":true,"response":{"responsesFile":"files/results"}});
        let requests = [
            (
                "POST",
                "/edge/v1beta/cachedContents",
                json!({"model":"models/demo","ttl":"60s"}),
                cache.clone(),
            ),
            (
                "GET",
                "/edge/v1beta/cachedContents/context",
                Value::Null,
                cache.clone(),
            ),
            (
                "GET",
                "/edge/v1beta/cachedContents?pageSize=2&pageToken=next%2F%2B",
                Value::Null,
                json!({"cachedContents":[cache.clone()],"nextPageToken":"last"}),
            ),
            (
                "PATCH",
                "/edge/v1beta/cachedContents/context?updateMask=expireTime",
                json!({"expireTime":"2030-01-01T00:00:00Z"}),
                cache,
            ),
            (
                "DELETE",
                "/edge/v1beta/cachedContents/context",
                Value::Null,
                json!({}),
            ),
            (
                "POST",
                "/edge/v1beta/models/demo:batchGenerateContent",
                json!({"batch":{"displayName":"fixture"}}),
                pending.clone(),
            ),
            (
                "POST",
                "/edge/v1beta/models/demo:asyncBatchEmbedContent",
                json!({"batch":{"displayName":"fixture"}}),
                pending.clone(),
            ),
            (
                "GET",
                "/edge/v1beta/batches?pageSize=2&pageToken=next%2F%2B",
                Value::Null,
                json!({"operations":[pending],"nextPageToken":"last"}),
            ),
            (
                "GET",
                "/edge/v1beta/batches/job",
                Value::Null,
                json!({"name":"batches/different"}),
            ),
            ("GET", "/edge/v1beta/batches/job", Value::Null, completed),
            (
                "GET",
                "/edge/download/v1beta/files/results:download?alt=media",
                Value::Null,
                Value::Null,
            ),
            (
                "POST",
                "/edge/v1beta/batches/job:cancel",
                json!({}),
                json!({}),
            ),
            ("DELETE", "/edge/v1beta/batches/job", Value::Null, json!({})),
        ];
        for (method, path, expected_body, response) in requests {
            let (socket, _) = timeout(Duration::from_secs(12), upstream.accept()).await??;
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await?;
            assert_eq!(line.trim_end(), format!("{method} {path} HTTP/1.1"));
            let mut length = 0;
            let mut authorized = false;
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await?, 0);
                if line == "\r\n" {
                    break;
                }
                let (key, value) = line.split_once(':').unwrap();
                if key.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse()?;
                }
                if key.eq_ignore_ascii_case("x-goog-api-key") {
                    authorized = value.trim() == "gemini-fixture";
                }
            }
            assert!(authorized);
            let mut body = vec![0; length];
            socket.read_exact(&mut body).await?;
            if expected_body.is_null() {
                assert!(body.is_empty());
            } else {
                assert_eq!(serde_json::from_slice::<Value>(&body)?, expected_body);
            }
            let body = if response.is_null() {
                "{\"index\":0}\n".into()
            } else {
                response.to_string()
            };
            socket.get_mut().write_all(format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()
            ).as_bytes()).await?;
        }
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });
    let mut app = TestApp::create(|builder| {
        builder.with_providers(openrust_ai::package_providers())
            .with_config(|_, env| Ok([
                ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                ("ai".into(), json!({"providers":{
                    "native":{"driver":"gemini","url":env.get_utf8("GEMINI_TEST_URL")?,"key_env":"GEMINI_TEST_KEY"},
                    "other":{"driver":"openai-compatible","url":"http://127.0.0.1:1/v1","key_env":"GEMINI_TEST_KEY"}
                }})),
            ].into()))
            .with_route_files(Routing::default().web(|| {
                Route::get("/gemini-sdk", || async {
                    assert!(matches!(GeminiCaches::for_connection("other"), Err(AiError::EndpointNotSupported)));
                    assert!(matches!(GeminiBatches::for_connection("other"), Err(AiError::EndpointNotSupported)));
                    let caches = GeminiCaches::for_connection("native").unwrap();
                    assert!(matches!(caches.create("demo", &json!({"ttl":"60s","expireTime":"2030-01-01T00:00:00Z"})).await, Err(AiError::InvalidPrompt)));
                    let cache = caches.create("demo", &json!({"ttl":"60s"})).await.unwrap();
                    assert_eq!(caches.get(&cache.name).await.unwrap().model, "models/demo");
                    assert_eq!(caches.list(Some(2), Some("next/+")).await.unwrap().next_page_token.as_deref(), Some("last"));
                    let expire = "2030-01-01T00:00:00Z";
                    assert_eq!(caches.update(&cache.name, GeminiCacheExpiration::ExpireTime(expire)).await.unwrap().expire_time, expire);
                    caches.delete(&cache.name).await.unwrap();

                    let batches = GeminiBatches::for_connection("native").unwrap();
                    assert!(matches!(batches.generate("demo", &json!({"model":"different"})).await, Err(AiError::InvalidPrompt)));
                    let payload = json!({"displayName":"fixture"});
                    let job = batches.generate("demo", &payload).await.unwrap();
                    assert_eq!(batches.embed("demo", &payload).await.unwrap().name, job.name);
                    assert_eq!(batches.list(Some(2), Some("next/+")).await.unwrap().operations[0].state(), Some("JOB_STATE_PENDING"));
                    assert!(matches!(batches.get(&job.name).await, Err(AiError::InvalidResponse)));
                    let mut stream = batches.download(&job.name).await.unwrap();
                    let mut bytes = Vec::new();
                    while let Some(chunk) = stream.next().await {
                        bytes.extend_from_slice(&chunk.unwrap());
                    }
                    assert_eq!(bytes, b"{\"index\":0}\n");
                    batches.cancel(&job.name).await.unwrap();
                    batches.delete(&job.name).await.unwrap();
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    std::fs::write(
        app.root().join(".env.testing"),
        format!("GEMINI_TEST_URL=http://{addr}/edge/v1beta\nGEMINI_TEST_KEY=gemini-fixture\n"),
    )?;
    app.get("/gemini-sdk").await?.assert_ok();
    fixture.await??;
    Ok(())
}
