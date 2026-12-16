mod support;

use std::{error::Error, fs, sync::Arc, time::Duration};

use futures_util::StreamExt;
use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    foundation::configuration::Routing,
    http::{Response, StatusCode},
    support::facades::Route,
    testing::TestApp,
};
use openrust_ai::{
    Agent, AgentPrompt, AgentResponse, Ai, AiError, AiManager, ComposedAgentPrompt,
    DocumentAttachment, Message, MessageRole, PromptOptions, ProviderTarget, StreamEventData,
    TextGenerationOptions, TextPrompt, agent, package_providers,
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    task::JoinHandle,
    time::timeout,
};

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

#[tokio::test]
async fn revised_agent_prompt_keeps_history_and_generation_options() -> TestResult {
    let (url, requests) = upstream(
        "POST",
        "/private/v1/chat/completions",
        vec![(200, json!({"choices":[{"message":{"content":"revised"}}]}))],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/revise", || async {
                    let provider = Ai::text_provider(Some("deepseek")).unwrap();
                    let history = [Message::user("Earlier")];
                    let attachment =
                        DocumentAttachment::from_bytes("report.pdf", b"%PDF-1.4".as_slice())
                            .unwrap();
                    let files = [attachment.into()];
                    let mut prompt = AgentPrompt::from(TextPrompt {
                        instructions: "Instructions",
                        prompt: "Original input",
                        model: provider.default_text_model().unwrap(),
                        timeout: Some(Duration::from_secs(5)),
                    })
                    .with_attachments(&files);
                    prompt.messages = &history;
                    prompt.options = TextGenerationOptions {
                        max_tokens: Some(16),
                        ..Default::default()
                    };
                    assert!(prompt.contains("Original"));
                    assert!(!prompt.contains("original"));
                    assert!(!prompt.contains(""));
                    let revised = prompt.revise("Revised input", None);
                    assert_eq!(revised.attachments, &files);
                    assert_eq!(revised.text.timeout, Some(Duration::from_secs(5)));
                    let revised = revised.revise("Revised input", Some(&[]));
                    let composed: ComposedAgentPrompt<'_> =
                        revised.clone().prepend("Before").append("After");
                    let reverse = revised.append("After").prepend("Before");
                    assert_eq!(
                        composed.as_prompt().text.prompt,
                        reverse.as_prompt().text.prompt
                    );
                    let response = provider.generate(composed.as_prompt()).await.unwrap();
                    assert_eq!(response.text, "revised");
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "DEEPSEEK_URL={url}\nDEEPSEEK_API_KEY=local-fixture-key\nDEEPSEEK_MODEL=fixture-model\n"
        ),
    )?;
    app.get("/revise").await?.assert_ok();
    let requests = requests.await?;
    assert_eq!(requests[0]["model"], "fixture-model");
    assert_eq!(requests[0]["max_tokens"], 16);
    assert_eq!(requests[0]["messages"][0]["content"], "Instructions");
    assert_eq!(requests[0]["messages"][1]["content"], "Earlier");
    let paragraph_break = if cfg!(windows) { "\r\n\r\n" } else { "\n\n" };
    assert_eq!(
        requests[0]["messages"][2]["content"],
        ["Before", "Revised input", "After"].join(paragraph_break)
    );
    Ok(())
}

#[test]
fn message_conversion_validates_roles_and_accepts_null_content() -> TestResult {
    for role in [
        MessageRole::User,
        MessageRole::Assistant,
        MessageRole::ToolResult,
    ] {
        let value = json!({"role": role.as_str(), "content": null});
        let message = Message::try_from(value.clone())?;
        assert_eq!(message, Message::new(role, ""));
        assert_eq!(
            serde_json::from_str::<Message>(&value.to_string())?,
            message
        );
        assert_eq!(
            json!(message),
            json!({"role": role.as_str(), "content": ""})
        );
    }
    for value in [
        json!({"role": "system", "content": "text"}),
        json!({"role": "user", "content": 1}),
        json!({"role": "user"}),
        json!(["user", "text"]),
    ] {
        assert!(Message::try_from(value).is_err());
    }
    Ok(())
}

#[tokio::test]
async fn summary_traits_share_the_named_agent_and_preserve_prompt_options() -> TestResult {
    use openrust::support::Str;
    use openrust_ai::{SummarizeAgent, Summarizes, SummarizesText, TextModelTier};

    assert!(
        SummarizeAgent::default()
            .instructions()
            .contains("3 sentences")
    );
    assert!(
        SummarizeAgent::new(0)
            .instructions()
            .contains("1 sentence.")
    );
    assert!(matches!(
        SummarizeAgent::new(2).model_tier(),
        TextModelTier::Cheapest
    ));

    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/summaries", || async {
                    let literal = "literal input".summarize().await.unwrap();
                    let fluent = Str::of("fluent input").summarize().await.unwrap();
                    let facade = Str::summarize_with(
                        "facade input",
                        1,
                        PromptOptions {
                            provider: Some("fixture-provider"),
                            model: Some("fixture-model"),
                            timeout: None,
                        },
                    )
                    .await
                    .unwrap();
                    Response::json(StatusCode::OK, json!([literal, fluent, facade]))
                })?;
                Ok(())
            }))
    })?;
    app.boot().await?;
    let manager = app.app().container().make::<AiManager>()?;
    let fake = manager.fake::<SummarizeAgent>(["first".into(), "second".into(), "third".into()]);
    assert_eq!(
        app.get("/summaries").await?.try_json::<Value>()?,
        json!(["first", "second", "third"])
    );
    fake.assert_prompted_times(3);
    fake.assert_prompted(|prompt| prompt.text == "literal input");
    fake.assert_prompted(|prompt| prompt.text == "fluent input");
    fake.assert_prompted(|prompt| {
        prompt.text == "facade input"
            && prompt.provider.as_deref() == Some("fixture-provider")
            && prompt.model.as_deref() == Some("fixture-model")
    });
    Ok(())
}

#[tokio::test]
async fn gemini_file_attachment_uses_owned_file_data() -> TestResult {
    assert_gemini_file_attachment(false).await?;
    assert_gemini_file_attachment(true).await
}

async fn assert_gemini_file_attachment(interactions: bool) -> TestResult {
    use openrust::http::client::{Factory, Response as ClientResponse};
    use openrust::support::facades::Config;
    use openrust_ai::{ConversationParticipant, RemembersConversations};
    use std::sync::atomic::{AtomicUsize, Ordering};

    let mut app = TestApp::create(|builder| {
        builder
            .with_migrations(FILE_CONVERSATION_MIGRATIONS)
            .with_providers(package_providers())
            .with_config(|path, env| {
                let mut config = support::config(path, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                ai["providers"]["gemini"]["gemini_interactions"] =
                    (env.get("GEMINI_FILE_TEST_INTERACTIONS") == Some("true")).into();
                ai["providers"]["other-gemini"] = ai["providers"]["gemini"].clone();
                ai["conversations"]["generate_title"] = false.into();
                config.insert("ai".into(), ai);
                config.insert(
                    "database".into(),
                    json!({"default":"sqlite","connections":{
                        "sqlite":{"driver":"sqlite","database":":memory:"}
                    }}),
                );
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/gemini-file", || async {
                    let file = openrust_ai::Files::get("report", Some("gemini"))
                        .await
                        .unwrap();
                    let attached = agent("").with_messages([Message::user_with_attachments(
                        "Read the report",
                        [file.attachment().unwrap()],
                    )]);
                    for (provider, allowed) in [("other-gemini", false), ("gemini", true)] {
                        let options = PromptOptions {
                            provider: Some(provider),
                            model: Some("fixture"),
                            ..Default::default()
                        };
                        let reply = attached.prompt_with("Continue", options).await;
                        if allowed {
                            assert_eq!(reply.unwrap().text, "ok");
                            let mut stream = attached
                                .stream_with("Continue", options)
                                .await
                                .unwrap()
                                .into_stream();
                            let mut text = String::new();
                            let mut completed = false;
                            while let Some(event) = stream.next().await {
                                match event.unwrap().data {
                                    StreamEventData::TextDelta { delta, .. } => {
                                        text.push_str(&delta)
                                    }
                                    StreamEventData::StreamEnd { .. } => completed = true,
                                    _ => {}
                                }
                            }
                            assert_eq!(text, "ok");
                            assert!(completed);
                        } else {
                            assert!(matches!(reply, Err(AiError::AttachmentsNotSupported)));
                            assert!(matches!(
                                attached.stream_with("Continue", options).await,
                                Err(AiError::AttachmentsNotSupported)
                            ));
                        }
                    }
                    let owner = ConversationParticipant::new("Reader", "owner");
                    let first = Box::pin(
                        FileConversation(vec![file.attachment().unwrap()])
                            .for_participant(owner.clone())
                            .prompt_with("Read the report", file_options("gemini")),
                    )
                    .await
                    .unwrap();
                    let agent = FileConversation(Vec::new());
                    let resume = || agent.r#continue(&first.conversation_id, owner.clone());
                    assert!(matches!(
                        Box::pin(resume().prompt_with("Follow up", file_options("other-gemini")))
                            .await,
                        Err(AiError::AttachmentsNotSupported)
                    ));
                    assert_eq!(
                        Box::pin(resume().prompt_with("Follow up", file_options("gemini")))
                            .await
                            .unwrap()
                            .response
                            .text,
                        "ok"
                    );
                    Config::set(
                        "ai.providers.gemini.key_env",
                        "GEMINI_FILE_ROTATED_KEY".into(),
                    )
                    .unwrap();
                    Ai::manager().unwrap().forget_instance("gemini");
                    let options = file_options("gemini");
                    assert!(matches!(
                        Box::pin(resume().prompt_with("Follow up", options)).await,
                        Err(AiError::AttachmentsNotSupported)
                    ));
                    assert!(matches!(
                        attached.stream_with("Continue", options).await,
                        Err(AiError::AttachmentsNotSupported)
                    ));
                    let refreshed = openrust_ai::Files::get("report", Some("gemini"))
                        .await
                        .unwrap();
                    let refreshed =
                        openrust_ai::agent("").with_messages([Message::user_with_attachments(
                            "Read the report",
                            [refreshed.attachment().unwrap()],
                        )]);
                    assert_eq!(
                        refreshed
                            .prompt_with("Continue", options)
                            .await
                            .unwrap()
                            .text,
                        "ok"
                    );
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "GEMINI_URL=https://gemini.fixture.invalid/v1beta\nGEMINI_API_KEY=fixture-key\nGEMINI_FILE_ROTATED_KEY=rotated-key\nGEMINI_FILE_TEST_INTERACTIONS={interactions}\n"
        ),
    )?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let factory = app.app().make::<Factory>().await?;
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    factory.fake(move |request| {
        let call = observed.fetch_add(1, Ordering::SeqCst);
        let key = if call < 5 { "fixture-key" } else { "rotated-key" };
        assert_eq!(request.headers()["x-goog-api-key"], key);
        assert_eq!(request.url().path() == "/v1beta/files/report", matches!(call, 0 | 5));
        let body = match request.url().path() {
            "/v1beta/files/report" => json!({"name":"files/report","mimeType":"application/pdf","state":"ACTIVE",
                "uri":"https://generativelanguage.googleapis.com/v1beta/files/report"}),
            "/v1beta/interactions" if interactions => {
                let body: Value = serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
                assert_eq!(body["input"][0]["content"][1], json!({
                    "type":"document","mime_type":"application/pdf",
                    "uri":"https://generativelanguage.googleapis.com/v1beta/files/report"
                }));
                assert_eq!(body["store"], false);
                if body["stream"] == true {
                    let mut headers = http::HeaderMap::new();
                    headers.insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("text/event-stream"));
                    let frames = [
                        json!({"event_type":"interaction.created","interaction":{"id":"fixture"}}),
                        json!({"event_type":"step.start","index":0,"step":{"type":"model_output"}}),
                        json!({"event_type":"step.delta","index":0,"delta":{"type":"text","text":"ok"}}),
                        json!({"event_type":"step.stop","index":0}),
                        json!({"event_type":"interaction.completed","interaction":{"id":"fixture","status":"completed"}}),
                    ];
                    let stream: String = frames.iter().map(|frame| format!("data: {frame}\n\n")).collect();
                    return Some(Ok(ClientResponse::new(StatusCode::OK, headers, stream)));
                }
                json!({"status":"completed","steps":[{"type":"model_output","content":[{"type":"text","text":"ok"}]}]})
            }
            endpoint @ ("/v1beta/models/fixture:generateContent" | "/v1beta/models/fixture:streamGenerateContent") => {
                let body: Value = serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
                assert_eq!(body["contents"][0]["parts"][1], json!({"fileData":{
                    "mimeType":"application/pdf","fileUri":"https://generativelanguage.googleapis.com/v1beta/files/report"
                }}));
                let response = json!({"candidates":[{"finishReason":"STOP","content":{"parts":[{"text":"ok"}]}}]});
                if endpoint.ends_with(":streamGenerateContent") {
                    let mut headers = http::HeaderMap::new();
                    headers.insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("text/event-stream"));
                    return Some(Ok(ClientResponse::new(StatusCode::OK, headers, format!("data: {response}\n\n"))));
                }
                response
            }
            path => panic!("意外请求路径 {path}"),
        };
        Some(Ok(ClientResponse::new(StatusCode::OK, http::HeaderMap::new(), body.to_string())))
    });
    app.get("/gemini-file").await?.assert_ok();
    assert_eq!(calls.load(Ordering::SeqCst), 7);
    Ok(())
}

#[path = "../database/migrations/2026_01_11_000001_create_agent_conversation_tables.rs"]
mod conversation_migration;

#[tokio::test]
async fn anthropic_messages_uses_files_from_the_original_connection() -> TestResult {
    use openrust::http::client::{Factory, Response as ClientResponse};
    use openrust_ai::{ConversationParticipant, Files, RemembersConversations};
    use std::sync::atomic::{AtomicUsize, Ordering};

    let mut app = TestApp::create(|builder| {
        builder
            .with_migrations(FILE_CONVERSATION_MIGRATIONS)
            .with_providers(package_providers())
            .with_config(|path, env| {
                let mut config = support::config(path, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                ai["providers"]["other-anthropic"] = ai["providers"]["anthropic"].clone();
                ai["providers"]["kimi-messages"] = json!({
                    "driver": "anthropic",
                    "auth": "bearer",
                    "key_env": "KIMI_MESSAGES_FIXTURE_KEY",
                    "url": "https://kimi.fixture.invalid/anthropic/v1"
                });
                ai["conversations"]["generate_title"] = false.into();
                config.insert("ai".into(), ai);
                config.insert(
                    "database".into(),
                    json!({"default":"sqlite","connections":{
                        "sqlite":{"driver":"sqlite","database":":memory:"}
                    }}),
                );
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/kimi-messages", || async {
                    let response = agent("")
                        .prompt_with("Read", file_options("kimi-messages"))
                        .await
                        .unwrap();
                    assert_eq!(response.text, "ok");
                    assert_eq!(response.usage.prompt_tokens, Some(2));
                    "verified"
                })?;
                Route::get("/anthropic-files", || async {
                    let options = file_options("anthropic");
                    let mut attachments = Vec::new();
                    for id in ["file_pdf", "file_image", "file_text"] {
                        let file = Files::get(id, Some("anthropic")).await.unwrap();
                        attachments.push(file.attachment().unwrap());
                    }
                    let unsupported = Files::get("file_zip", Some("anthropic"))
                        .await
                        .unwrap()
                        .attachment()
                        .unwrap();
                    assert!(matches!(
                        agent("")
                            .with_attachments([unsupported])
                            .prompt_with("Read", options)
                            .await,
                        Err(AiError::AttachmentsNotSupported)
                    ));
                    let owner = ConversationParticipant::new("Reader", "owner");
                    let original = FileConversation(attachments);
                    let first = Box::pin(
                        original
                            .for_participant(owner.clone())
                            .prompt_with("Read the report", options),
                    )
                    .await
                    .unwrap();
                    assert_eq!(first.response.text, "ok");
                    let continued = FileConversation(Vec::new());
                    let resume = || continued.r#continue(&first.conversation_id, owner.clone());
                    assert!(matches!(
                        Box::pin(resume().prompt_with("Continue", file_options("other-anthropic")))
                            .await,
                        Err(AiError::AttachmentsNotSupported)
                    ));
                    let stream = Box::pin(resume().stream_with("Continue", options))
                        .await
                        .unwrap();
                    let mut stream = stream.response.into_stream();
                    let mut text = String::new();
                    let mut completed = false;
                    while let Some(event) = stream.next().await {
                        match event.unwrap().data {
                            StreamEventData::TextDelta { delta, .. } => text.push_str(&delta),
                            StreamEventData::StreamEnd { .. } => completed = true,
                            _ => {}
                        }
                    }
                    assert_eq!(text, "ok");
                    assert!(completed);
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        "ANTHROPIC_URL=https://anthropic.fixture.invalid/v1\nANTHROPIC_API_KEY=fixture-key\nKIMI_MESSAGES_FIXTURE_KEY=kimi-fixture-key\n",
    )?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let factory = app.app().make::<Factory>().await?;
    factory.fake(move |request| {
        if request.url().host_str() == Some("kimi.fixture.invalid") {
            assert_eq!(request.url().path(), "/anthropic/v1/messages");
            assert_eq!(request.headers()["authorization"], "Bearer kimi-fixture-key");
            assert_eq!(request.headers()["anthropic-version"], "2023-06-01");
            assert!(!request.headers().contains_key("x-api-key"));
            return Some(Ok(ClientResponse::new(
                StatusCode::OK,
                http::HeaderMap::new(),
                json!({"model":"fixture","content":[{"type":"text","text":"ok"}],
                    "stop_reason":"end_turn","usage":{"input_tokens":2,"output_tokens":1}})
                    .to_string(),
            )));
        }
        assert_eq!(request.headers()["x-api-key"], "fixture-key");
        let call = observed.fetch_add(1, Ordering::SeqCst);
        let response = if let Some((id, mime)) = [
            ("file_pdf", "application/pdf"), ("file_image", "image/png"),
            ("file_text", "text/plain"), ("file_zip", "application/zip"),
        ].get(call) {
            assert_eq!(request.url().path(), format!("/v1/files/{id}"));
            json!({"id":id,"filename":"report","mime_type":mime,"downloadable":false})
        } else {
            assert!(matches!(call, 4 | 5));
            assert_eq!(request.url().path(), "/v1/messages");
            let body: Value = serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
            let blocks = body["messages"][0]["content"].as_array().unwrap();
            assert_eq!(blocks.len(), 4);
            for (block, (kind, id)) in blocks[1..].iter().zip([
                ("document", "file_pdf"), ("image", "file_image"), ("document", "file_text"),
            ]) {
                assert_eq!(*block, json!({"type":kind,"source":{"type":"file","file_id":id}}));
            }
            if call == 5 {
                assert_eq!(body["stream"], true);
                let mut headers = http::HeaderMap::new();
                headers.insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("text/event-stream"));
                return Some(Ok(ClientResponse::new(StatusCode::OK, headers, concat!(
                    "data: {\"type\":\"message_start\",\"message\":{\"model\":\"fixture\",\"usage\":{\"input_tokens\":2}}}\n\n",
                    "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
                    "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"ok\"}}\n\n",
                    "data: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
                    "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":1}}\n\n",
                    "data: {\"type\":\"message_stop\"}\n\n"
                ))));
            }
            json!({"model":"fixture","content":[{"type":"text","text":"ok"}],"stop_reason":"end_turn"})
        };
        Some(Ok(ClientResponse::new(StatusCode::OK, http::HeaderMap::new(), response.to_string())))
    });
    app.get("/anthropic-files").await?.assert_ok();
    app.get("/kimi-messages").await?.assert_ok();
    assert_eq!(calls.load(Ordering::SeqCst), 6);
    Ok(())
}

static FILE_CONVERSATION_MIGRATIONS: &[openrust::database::migrations::MigrationEntry] =
    &[openrust::database::migrations::MigrationEntry::new(
        "database/migrations/2026_01_11_000001_create_agent_conversation_tables.rs",
        &conversation_migration::Definition,
    )];

fn file_options(provider: &str) -> PromptOptions<'_> {
    PromptOptions {
        provider: Some(provider),
        model: Some("fixture"),
        ..Default::default()
    }
}

struct FileConversation(Vec<openrust_ai::Attachment>);

impl Agent for FileConversation {
    fn instructions(&self) -> &str {
        "Read the report."
    }

    fn attachments(&self) -> &[openrust_ai::Attachment] {
        &self.0
    }
}

impl openrust_ai::RemembersConversations for FileConversation {}

#[test]
fn responses_file_history_survives_process_restart() -> TestResult {
    verify_file_history_restart(
        "openai",
        &[
            "create",
            "resume",
            "resume-stream",
            "rotated",
            "changed-url",
            "changed-header",
        ],
    )
}

#[test]
fn azure_file_history_survives_process_restart() -> TestResult {
    verify_file_history_restart(
        "azure",
        &[
            "create",
            "resume",
            "resume-stream",
            "rotated",
            "changed-url",
        ],
    )
}

#[test]
fn gemini_file_history_survives_process_restart() -> TestResult {
    for protocol in ["gemini", "interactions"] {
        verify_file_history_restart(protocol, &["create", "resume", "resume-stream", "rotated"])?;
    }
    Ok(())
}

#[test]
fn anthropic_file_history_survives_process_restart() -> TestResult {
    verify_file_history_restart(
        "anthropic",
        &[
            "create",
            "resume",
            "resume-stream",
            "rotated",
            "changed-url",
            "changed-header",
        ],
    )
}

#[test]
fn xai_file_history_survives_process_restart() -> TestResult {
    verify_file_history_restart(
        "xai",
        &[
            "create",
            "resume",
            "resume-stream",
            "rotated",
            "changed-url",
        ],
    )
}

#[tokio::test]
async fn openrouter_workspace_files_are_not_prompt_attachments() -> TestResult {
    let (url, server) = upstream(
        "GET",
        "/private/v1/files/or_file_report",
        vec![(
            200,
            json!({"id":"or_file_report","filename":"report.pdf",
            "mime_type":"application/pdf","downloadable":false}),
        )],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/workspace-file", || async {
                    let file = openrust_ai::Files::get("or_file_report", Some("openrouter"))
                        .await
                        .unwrap();
                    assert_eq!(file.id(), "or_file_report");
                    assert_eq!(file.provider(), "openrouter");
                    assert!(matches!(
                        file.attachment(),
                        Err(AiError::AttachmentsNotSupported)
                    ));
                    Response::empty(StatusCode::NO_CONTENT)
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!("OPENROUTER_URL={url}\nOPENROUTER_API_KEY=local-fixture-key\n"),
    )?;
    assert_eq!(
        app.get("/workspace-file").await?.status(),
        StatusCode::NO_CONTENT
    );
    server.await?;
    Ok(())
}

fn file_history_provider(protocol: &str) -> &str {
    match protocol {
        "interactions" => "gemini",
        provider => provider,
    }
}

fn verify_file_history_restart(protocol: &str, phases: &[&str]) -> TestResult {
    let workspace = TestApp::create(|builder| builder)?;
    let database = workspace.root().join("file-history.sqlite");
    let conversation = workspace.root().join("conversation-id");
    for phase in phases {
        let output = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--ignored",
                "--exact",
                "responses_file_history_process_fixture",
            ])
            .env("AI_FILE_HISTORY_PHASE", phase)
            .env("AI_FILE_HISTORY_PROTOCOL", protocol)
            .env("AI_FILE_HISTORY_DATABASE", &database)
            .env("AI_FILE_HISTORY_CONVERSATION", &conversation)
            .output()?;
        assert!(
            output.status.success(),
            "{protocol}/{phase}: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
    }
    Ok(())
}

#[tokio::test]
#[ignore = "由文件历史跨进程验收启动"]
async fn responses_file_history_process_fixture() -> TestResult {
    use openrust::http::client::{Factory, Response as ClientResponse};
    use openrust_ai::{ConversationParticipant, RemembersConversations};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static MIGRATIONS: &[openrust::database::migrations::MigrationEntry] =
        &[openrust::database::migrations::MigrationEntry::new(
            "database/migrations/2026_01_11_000001_create_agent_conversation_tables.rs",
            &conversation_migration::Definition,
        )];
    let phase = std::env::var("AI_FILE_HISTORY_PHASE")?;
    let protocol = std::env::var("AI_FILE_HISTORY_PROTOCOL")?;
    let provider = file_history_provider(&protocol);
    let mut app = TestApp::create(|builder| {
        builder.with_migrations(MIGRATIONS).with_providers(package_providers())
            .with_config(|path, env| {
                let mut config = support::config(path, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                ai["conversations"]["generate_title"] = false.into();
                let project = if std::env::var("AI_FILE_HISTORY_PHASE").as_deref() == Ok("changed-header") {
                    "other-project"
                } else {
                    "original-project"
                };
                ai["providers"]["openai"]["headers"] = json!({"OpenAI-Project":project});
                ai["providers"]["anthropic"]["headers"] =
                    json!({"anthropic-workspace-id":project});
                ai["providers"]["gemini"]["gemini_interactions"] =
                    (std::env::var("AI_FILE_HISTORY_PROTOCOL").as_deref() == Ok("interactions")).into();
                config.insert("ai".into(), ai);
                config.insert("database".into(), json!({"default":"sqlite","connections":{
                    "sqlite":{"driver":"sqlite","database":std::env::var("AI_FILE_HISTORY_DATABASE").unwrap()}
                }}));
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/file-history", || async {
                    let phase = std::env::var("AI_FILE_HISTORY_PHASE").unwrap();
                    let path = std::env::var_os("AI_FILE_HISTORY_CONVERSATION").unwrap();
                    let owner = ConversationParticipant::new("Reader", "owner");
                    if phase == "create" {
                        let protocol = std::env::var("AI_FILE_HISTORY_PROTOCOL").unwrap();
                        let provider = file_history_provider(&protocol);
                        let id = if provider == "gemini" { "report" } else { "file-fixture" };
                        if provider == "xai" {
                            let page = openrust_ai::Files::list(None, 1, Some(provider)).await.unwrap();
                            assert_eq!(page.files[0].id(), id);
                            assert_eq!(page.next_cursor.as_deref(), Some("page-two"));
                            let last = openrust_ai::Files::list(page.next_cursor.as_deref(), 1, Some(provider))
                                .await.unwrap();
                            assert!(last.files.is_empty());
                            assert_eq!(last.next_cursor, None);
                        }
                        let file = openrust_ai::Files::get(id, Some(provider)).await.unwrap();
                        let first = Box::pin(FileConversation(vec![file.attachment().unwrap()])
                            .for_participant(owner).prompt("Read the report")).await.unwrap();
                        fs::write(path, first.conversation_id).unwrap();
                    } else if phase == "resume-stream" {
                        let id = fs::read_to_string(path).unwrap();
                        let resumed = Box::pin(FileConversation(Vec::new())
                            .r#continue(&id, owner).stream("Stream follow up")).await.unwrap();
                        assert_eq!(resumed.conversation_id, id);
                        let mut stream = resumed.response.into_stream();
                        let mut text = String::new();
                        let mut ended = false;
                        let xai = std::env::var("AI_FILE_HISTORY_PROTOCOL").as_deref() == Ok("xai");
                        let mut attachment_searches = 0;
                        while let Some(event) = stream.next().await {
                            match event.unwrap().data {
                                StreamEventData::TextDelta { delta, .. } => text.push_str(&delta),
                                StreamEventData::ProviderToolResult { result } if xai => {
                                    assert_xai_attachment_search(&result);
                                    attachment_searches += 1;
                                }
                                StreamEventData::StreamEnd { .. } => ended = true,
                                _ => {}
                            }
                        }
                        assert_eq!(text, "ok");
                        assert!(ended);
                        assert_eq!(attachment_searches, usize::from(xai));
                    } else {
                        let id = fs::read_to_string(path).unwrap();
                        let conversation = FileConversation(Vec::new());
                        let resume = || conversation.r#continue(&id, owner.clone());
                        let result = Box::pin(resume().prompt("Follow up")).await;
                        if matches!(phase.as_str(), "rotated" | "changed-url" | "changed-header") {
                            assert!(matches!(result, Err(AiError::AttachmentsNotSupported)));
                            let stream = Box::pin(resume().stream("Stream follow up")).await;
                            assert!(matches!(stream, Err(AiError::AttachmentsNotSupported)));
                        } else {
                            let response = result.unwrap().response;
                            assert_eq!(response.text, "ok");
                            if std::env::var("AI_FILE_HISTORY_PROTOCOL").as_deref() == Ok("xai") {
                                let tools = &response.steps[0].provider_tool_results;
                                assert_eq!(tools.len(), 1);
                                assert_xai_attachment_search(&tools[0]);
                                assert!(response.steps[0].tool_calls.is_empty());
                                assert_eq!(response.usage.server_tool_calls, None);
                            }
                        }
                    }
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    let key = if phase == "rotated" {
        "rotated-fixture-key"
    } else {
        "fixture-key"
    };
    let url = if phase == "changed-url" {
        "https://other-file.fixture.invalid/v1"
    } else {
        "https://file.fixture.invalid/v1"
    };
    let azure_url = url.trim_end_matches("/v1");
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER={provider}\nOPENAI_URL={url}\nOPENAI_API_KEY={key}\nOPENAI_MODEL=fixture\nXAI_URL={url}\nXAI_API_KEY={key}\nXAI_MODEL=fixture\nANTHROPIC_URL={url}\nANTHROPIC_API_KEY={key}\nANTHROPIC_MODEL=fixture\nGEMINI_URL=https://gemini.fixture.invalid/v1beta\nGEMINI_API_KEY={key}\nGEMINI_MODEL=fixture\nAZURE_OPENAI_URL={azure_url}\nAZURE_OPENAI_API_KEY={key}\nAZURE_OPENAI_DEPLOYMENT=vision-deployment\n",
        ),
    )?;
    if phase == "create" {
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
    } else {
        app.boot().await?;
    }
    let factory = app.app().make::<Factory>().await?;
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let streaming = phase == "resume-stream";
    let xai = protocol == "xai";
    factory.fake(move |request| {
        let sse = |frames: &[Value]| {
            let mut headers = http::HeaderMap::new();
            headers.insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("text/event-stream"));
            let body: String = frames.iter().map(|frame| format!("data: {frame}\n\n")).collect();
            Some(Ok(ClientResponse::new(StatusCode::OK, headers, body)))
        };
        observed.fetch_add(1, Ordering::SeqCst);
        match protocol.as_str() {
            "gemini" | "interactions" => assert_eq!(request.headers()["x-goog-api-key"], "fixture-key"),
            "azure" => assert_eq!(request.headers()["api-key"], "fixture-key"),
            "xai" => assert_eq!(request.headers()["authorization"], "Bearer fixture-key"),
            "anthropic" => {
                assert_eq!(request.headers()["x-api-key"], "fixture-key");
                assert_eq!(request.headers()["anthropic-workspace-id"], "original-project");
            }
            _ => assert_eq!(request.headers()["openai-project"], "original-project"),
        }
        let body = match request.url().path() {
            "/v1/files" if xai => {
                let page = request.url().query_pairs().into_owned().collect::<std::collections::HashMap<_, _>>();
                assert_eq!(page["limit"], "1");
                match page.get("pagination_token").map(String::as_str) {
                    None => json!({"data":[{"id":"file-fixture","filename":"report.pdf"}],"pagination_token":"page-two"}),
                    Some("page-two") => json!({"data":[],"pagination_token":"end"}),
                    _ => panic!("意外的 xAI 文件分页令牌"),
                }
            }
            "/v1/files/file-fixture" if protocol == "anthropic" =>
                json!({"id":"file-fixture","filename":"report.pdf","mime_type":"application/pdf","downloadable":false}),
            "/v1/files/file-fixture" | "/openai/v1/files/file-fixture" =>
                json!({"id":"file-fixture","filename":"report.pdf"}),
            "/v1beta/files/report" => json!({"name":"files/report","mimeType":"application/pdf","state":"ACTIVE",
                "uri":"https://generativelanguage.googleapis.com/v1beta/files/report"}),
            path @ ("/v1beta/models/fixture:generateContent" | "/v1beta/models/fixture:streamGenerateContent") if protocol == "gemini" => {
                assert_eq!(path.ends_with(":streamGenerateContent"), streaming);
                let body: Value = serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
                assert_eq!(body["contents"][0]["parts"][1], json!({"fileData":{
                    "mimeType":"application/pdf","fileUri":"https://generativelanguage.googleapis.com/v1beta/files/report"
                }}));
                let response = json!({"candidates":[{"finishReason":"STOP","content":{"parts":[{"text":"ok"}]}}]});
                if streaming {
                    return sse(&[response]);
                }
                response
            }
            "/v1beta/interactions" if protocol == "interactions" => {
                let body: Value = serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
                assert_eq!(body["input"][0]["content"][1], json!({
                    "type":"document","mime_type":"application/pdf",
                    "uri":"https://generativelanguage.googleapis.com/v1beta/files/report"
                }));
                assert_eq!(body["store"], false);
                assert_eq!(body["stream"] == true, streaming);
                if streaming {
                    return sse(&[
                        json!({"event_type":"interaction.created","interaction":{"id":"fixture"}}),
                        json!({"event_type":"step.start","index":0,"step":{"type":"model_output"}}),
                        json!({"event_type":"step.delta","index":0,"delta":{"type":"text","text":"ok"}}),
                        json!({"event_type":"step.stop","index":0}),
                        json!({"event_type":"interaction.completed","interaction":{"id":"fixture","status":"completed"}}),
                    ]);
                }
                json!({"status":"completed","steps":[{"type":"model_output","content":[{"type":"text","text":"ok"}]}]})
            }
            "/v1/messages" if protocol == "anthropic" => {
                let input: Value = serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
                assert_eq!(input["model"], "fixture");
                assert_eq!(input["messages"][0]["content"][1], json!({
                    "type":"document","source":{"type":"file","file_id":"file-fixture"}
                }));
                assert_eq!(input["stream"] == true, streaming);
                if streaming {
                    return sse(&[
                        json!({"type":"message_start","message":{"model":"fixture","usage":{"input_tokens":2}}}),
                        json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
                        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"ok"}}),
                        json!({"type":"content_block_stop","index":0}),
                        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":1}}),
                        json!({"type":"message_stop"}),
                    ]);
                }
                json!({"model":"fixture","content":[{"type":"text","text":"ok"}],"stop_reason":"end_turn"})
            }
            path @ ("/v1/responses" | "/openai/v1/responses") => {
                assert_eq!(path.starts_with("/openai/"), protocol == "azure");
                let input: Value = serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
                if protocol == "azure" {
                    assert_eq!(input["model"], "vision-deployment");
                }
                assert_eq!(input["input"][0]["content"][1], json!({"type":"input_file","file_id":"file-fixture"}));
                assert_eq!(input["stream"] == true, streaming);
                let mut output = vec![json!({"type":"message","content":[{"type":"output_text","text":"ok"}]})];
                if xai {
                    output.insert(0, json!({"type":"custom_tool_call","id":"ctc_fixture",
                        "call_id":"as_fixture","name":"pdf_search","input":"fixture","status":"completed"}));
                    output.insert(1, json!({"type":"custom_tool_call","call_id":"unrelated","name":"unrelated"}));
                }
                let completed = json!({"status":"completed","output":output});
                if streaming {
                    return sse(&[
                        json!({"type":"response.output_text.delta","delta":"ok"}),
                        json!({"type":"response.completed","response":completed}),
                    ]);
                }
                completed
            }
            path => panic!("意外请求路径 {path}"),
        };
        Some(Ok(ClientResponse::new(StatusCode::OK, http::HeaderMap::new(), body.to_string())))
    });
    app.get("/file-history").await?.assert_ok();
    assert_eq!(
        calls.load(Ordering::SeqCst),
        match phase.as_str() {
            "create" if xai => 4,
            "create" => 2,
            "resume" | "resume-stream" => 1,
            "rotated" | "changed-url" | "changed-header" => 0,
            _ => panic!("未知验收阶段"),
        }
    );
    Ok(())
}

fn assert_xai_attachment_search(result: &openrust_ai::ProviderToolResult) {
    assert_eq!(result.kind, "attachment_search_call");
    assert_eq!(result.id.as_deref(), Some("as_fixture"));
    assert_eq!(result.index, 0);
    assert_eq!(result.status.as_deref(), Some("completed"));
    assert!(result.output.is_none());
    assert!(result.search_results.is_none());
}

#[tokio::test]
async fn responses_file_attachment_stays_on_the_file_connection() -> TestResult {
    check_responses_file_attachment(false).await
}

#[tokio::test]
async fn azure_responses_file_attachment_stays_on_the_file_connection() -> TestResult {
    check_responses_file_attachment(true).await
}

#[tokio::test]
async fn azure_uploaded_pdf_id_can_be_used_in_responses() -> TestResult {
    check_uploaded_pdf_id("azure", "/openai/v1", "vision-deployment", "assistants").await
}

#[tokio::test]
async fn xai_uploaded_pdf_id_can_be_used_in_responses() -> TestResult {
    check_uploaded_pdf_id("xai", "/v1", "grok-fixture", "user_data").await
}

async fn check_uploaded_pdf_id(
    provider: &'static str,
    prefix: &'static str,
    model: &'static str,
    expected_purpose: &'static str,
) -> TestResult {
    const PDF: &[u8] = b"%PDF-1.7\nFile upload fixture\n%%EOF";
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let server = tokio::spawn(async move {
        for endpoint in ["files", "responses"] {
            let (socket, _) = timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            assert_eq!(
                line.trim_end(),
                format!("POST {prefix}/{endpoint} HTTP/1.1")
            );
            let mut headers = http::HeaderMap::new();
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                let (name, value) = line.split_once(':').unwrap();
                headers.insert(
                    http::header::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                    http::HeaderValue::from_str(value.trim()).unwrap(),
                );
            }
            if provider == "azure" {
                assert_eq!(headers["api-key"], "fixture-key");
                assert!(!headers.contains_key("authorization"));
            } else {
                assert_eq!(headers["authorization"], "Bearer fixture-key");
            }
            let length = headers["content-length"].to_str().unwrap().parse().unwrap();
            let mut body = vec![0; length];
            socket.read_exact(&mut body).await.unwrap();
            let response = if endpoint == "files" {
                let boundary = headers["content-type"]
                    .to_str()
                    .unwrap()
                    .strip_prefix("multipart/form-data; boundary=")
                    .unwrap();
                assert!(body.ends_with(format!("--{boundary}--\r\n").as_bytes()));
                let fields = String::from_utf8(body).unwrap();
                let parts: Vec<_> = fields
                    .split(&format!("--{boundary}"))
                    .filter_map(|part| part.split_once("\r\n\r\n"))
                    .collect();
                let (_, purpose) = parts
                    .iter()
                    .find(|(headers, _)| headers.contains("name=\"purpose\""))
                    .unwrap();
                assert_eq!(*purpose, format!("{expected_purpose}\r\n"));
                let (headers, file) = parts
                    .iter()
                    .find(|(headers, _)| headers.contains("name=\"file\"; filename=\"report.pdf\""))
                    .unwrap();
                assert!(headers.contains("application/pdf"));
                assert_eq!(file.strip_suffix("\r\n").unwrap().as_bytes(), PDF);
                json!({"id":"file-uploaded","filename":"report.pdf","purpose":expected_purpose})
            } else {
                let body: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(body["model"], model);
                assert_eq!(
                    body["input"][0]["content"][1],
                    json!({"type":"input_file","file_id":"file-uploaded"})
                );
                json!({"status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":"ok"}]}]})
            };
            let response = response.to_string();
            let wire = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                response.len(),
            );
            socket.get_mut().write_all(wire.as_bytes()).await.unwrap();
        }
    });
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/file-upload", || async {
                    let upload = openrust_ai::FileUpload::from_bytes(PDF, "report.pdf")
                        .unwrap()
                        .with_mime_type("application/pdf")
                        .unwrap();
                    let file = openrust_ai::Files::put(upload, None).await.unwrap();
                    let response = agent("")
                        .with_messages([Message::user_with_attachments(
                            "Read the report",
                            [file.attachment().unwrap()],
                        )])
                        .prompt("Summarize")
                        .await
                        .unwrap();
                    assert_eq!(response.text, "ok");
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER={provider}\nAI_FILE_PROVIDER={provider}\nAZURE_OPENAI_URL=http://{address}\nAZURE_OPENAI_API_KEY=fixture-key\nAZURE_OPENAI_DEPLOYMENT=vision-deployment\nXAI_URL=http://{address}/v1\nXAI_API_KEY=fixture-key\nXAI_MODEL=grok-fixture\n"
        ),
    )?;
    app.get("/file-upload").await?.assert_ok();
    server.await?;
    Ok(())
}

async fn check_responses_file_attachment(azure: bool) -> TestResult {
    use openrust::http::client::{Factory, Response as ClientResponse};
    use openrust::support::facades::Config;
    use openrust_ai::{ConversationParticipant, RemembersConversations};
    use std::sync::atomic::{AtomicUsize, Ordering};
    static MIGRATIONS: &[openrust::database::migrations::MigrationEntry] =
        &[openrust::database::migrations::MigrationEntry::new(
            "database/migrations/2026_01_11_000001_create_agent_conversation_tables.rs",
            &conversation_migration::Definition,
        )];
    let mut app = TestApp::create(|builder| {
        builder
            .with_migrations(MIGRATIONS)
            .with_providers(package_providers())
            .with_config(|path, env| {
                let mut config = support::config(path, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                let provider = env.get_utf8("FILE_TEST_PROVIDER")?.unwrap();
                let connection = ai["providers"][provider].clone();
                ai["providers"]["file-test"] = connection.clone();
                ai["providers"]["other"] = connection;
                ai["conversations"]["generate_title"] = false.into();
                config.insert("ai".into(), ai);
                config.insert(
                    "database".into(),
                    json!({"default":"sqlite","connections":{
                        "sqlite":{"driver":"sqlite","database":":memory:"}
                    }}),
                );
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/file-attachment", || async {
                    let file = openrust_ai::Files::get("file-fixture", Some("file-test"))
                        .await
                        .unwrap();
                    let agent = agent("").with_messages([Message::user_with_attachments(
                        "Read the report",
                        [file.attachment().unwrap()],
                    )]);
                    let options = |provider| PromptOptions {
                        provider: Some(provider),
                        model: Some("fixture"),
                        ..Default::default()
                    };
                    assert!(matches!(
                        agent.prompt_with("continue", options("other")).await,
                        Err(AiError::AttachmentsNotSupported)
                    ));
                    assert!(matches!(
                        agent.stream_with("continue", options("other")).await,
                        Err(AiError::AttachmentsNotSupported)
                    ));
                    assert_eq!(
                        agent
                            .prompt_with("continue", options("file-test"))
                            .await
                            .unwrap()
                            .text,
                        "ok"
                    );
                    let mut stream = agent
                        .stream_with("continue", options("file-test"))
                        .await
                        .unwrap()
                        .into_stream();
                    let mut text = String::new();
                    let mut completed = false;
                    while let Some(event) = stream.next().await {
                        match event.unwrap().data {
                            StreamEventData::TextDelta { delta, .. } => text.push_str(&delta),
                            StreamEventData::StreamEnd { .. } => completed = true,
                            _ => {}
                        }
                    }
                    assert_eq!(text, "ok");
                    assert!(completed);
                    let owner = ConversationParticipant::new("Reader", "owner");
                    let first = Box::pin(
                        FileConversation(vec![file.attachment().unwrap()])
                            .for_participant(owner.clone())
                            .prompt_with("Read the report", options("file-test")),
                    )
                    .await
                    .unwrap();
                    let agent = FileConversation(Vec::new());
                    let continued = || agent.r#continue(&first.conversation_id, owner.clone());
                    assert!(matches!(
                        Box::pin(continued().prompt_with("Follow up", options("other"))).await,
                        Err(AiError::AttachmentsNotSupported)
                    ));
                    assert_eq!(
                        Box::pin(continued().prompt_with("Follow up", options("file-test")))
                            .await
                            .unwrap()
                            .response
                            .text,
                        "ok"
                    );
                    Config::set(
                        "ai.providers.file-test.key_env",
                        "FILE_TEST_ROTATED_KEY".into(),
                    )
                    .unwrap();
                    Ai::manager().unwrap().forget_instance("file-test");
                    assert!(matches!(
                        Box::pin(continued().prompt_with("Follow up", options("file-test"))).await,
                        Err(AiError::AttachmentsNotSupported)
                    ));
                    let previous =
                        openrust_ai::agent("").with_attachments([file.attachment().unwrap()]);
                    assert!(matches!(
                        previous.stream_with("Continue", options("file-test")).await,
                        Err(AiError::AttachmentsNotSupported)
                    ));
                    let refreshed = openrust_ai::Files::get("file-fixture", Some("file-test"))
                        .await
                        .unwrap();
                    assert_eq!(
                        openrust_ai::agent("")
                            .with_messages([Message::user_with_attachments(
                                "Read the report",
                                [refreshed.attachment().unwrap()],
                            )])
                            .prompt_with("Continue", options("file-test"))
                            .await
                            .unwrap()
                            .text,
                        "ok"
                    );
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        if azure {
            "FILE_TEST_PROVIDER=azure\nAZURE_OPENAI_URL=https://file.fixture.invalid\nAZURE_OPENAI_API_KEY=fixture-key\nFILE_TEST_ROTATED_KEY=rotated-key\n"
        } else {
            "FILE_TEST_PROVIDER=openai\nOPENAI_URL=https://file.fixture.invalid/v1\nOPENAI_API_KEY=fixture-key\nFILE_TEST_ROTATED_KEY=rotated-key\n"
        },
    )?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let factory = app.app().make::<Factory>().await?;
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let prefix = if azure { "/openai/v1" } else { "/v1" };
    factory.fake(move |request| {
        let call = observed.fetch_add(1, Ordering::SeqCst);
        let key = if call < 5 { "fixture-key" } else { "rotated-key" };
        if azure {
            assert_eq!(request.headers()["api-key"], key);
            assert!(!request.headers().contains_key("authorization"));
        } else {
            assert_eq!(request.headers()["authorization"], format!("Bearer {key}"));
        }
        let body = match call {
            0 | 5 => {
                assert_eq!(request.url().path(), format!("{prefix}/files/file-fixture"));
                json!({"id":"file-fixture","filename":"report.pdf"})
            }
            1..=4 | 6 => {
                assert_eq!(request.url().path(), format!("{prefix}/responses"));
                let body: Value = serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
                assert_eq!(body["input"][0]["content"][1], json!({"type":"input_file","file_id":"file-fixture"}));
                if call == 2 {
                    assert_eq!(body["stream"], true);
                    let mut headers = http::HeaderMap::new();
                    headers.insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("text/event-stream"));
                    return Some(Ok(ClientResponse::new(StatusCode::OK, headers, concat!(
                        "data: {\"type\":\"response.output_text.delta\",\"delta\":\"ok\"}\n\n",
                        "data: {\"type\":\"response.completed\",\"response\":{\"status\":\"completed\"}}\n\n"
                    ))));
                }
                json!({"status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":"ok"}]}]})
            }
            _ => panic!("出现了意外的供应商请求"),
        };
        Some(Ok(ClientResponse::new(StatusCode::OK, http::HeaderMap::new(), body.to_string())))
    });
    app.get("/file-attachment").await?.assert_ok();
    assert_eq!(calls.load(Ordering::SeqCst), 7);
    Ok(())
}

#[tokio::test]
async fn openai_resource_errors_keep_their_classification() -> TestResult {
    let (url, server) = upstream(
        "GET",
        "/private/v1/files/file-fixture",
        vec![
            (401, json!({"error":{"message":"private resource detail"}})),
            (
                429,
                json!({"error":{"code":"rate_limit_exceeded","message":"private resource detail"}}),
            ),
            (
                429,
                json!({"error":{"code":"insufficient_quota","message":"private resource detail"}}),
            ),
            (503, json!({"error":{"message":"private resource detail"}})),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/file-errors", || async {
                    for expected in [
                        AiError::ProviderAuthenticationFailed,
                        AiError::ProviderRateLimited,
                        AiError::ProviderInsufficientCredits(429),
                        AiError::ProviderOverloaded(503),
                    ] {
                        let error = openrust_ai::Files::get("file-fixture", Some("openai"))
                            .await
                            .err()
                            .expect("文件夹具应该返回上游错误");
                        assert_eq!(error, expected);
                        assert!(!error.to_string().contains("private resource detail"));
                    }
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!("OPENAI_URL={url}\nOPENAI_API_KEY=local-fixture-key\n"),
    )?;
    app.get("/file-errors").await?.assert_ok();
    server.await?;
    Ok(())
}

#[cfg(feature = "bedrock")]
#[tokio::test]
async fn bedrock_converse_distinguishes_throttling_and_terminal_errors() -> TestResult {
    let (url, server) = upstream(
        "POST",
        "/private/v1/model/fixture-model/converse",
        vec![
            (
                429,
                json!({"__type":"ThrottlingException","message":"private AWS detail"}),
            ),
            (
                403,
                json!({"__type":"AccessDeniedException","message":"private AWS detail"}),
            ),
            (
                400,
                json!({"__type":"ValidationException","message":"private AWS detail"}),
            ),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/bedrock-errors", || async {
                    for expected in [
                        AiError::ProviderRateLimited,
                        AiError::ProviderStatus(403),
                        AiError::ProviderStatus(400),
                    ] {
                        let error = agent("")
                            .prompt_with(
                                "Fixture",
                                PromptOptions {
                                    provider: Some("bedrock"),
                                    model: Some("fixture-model"),
                                    timeout: None,
                                },
                            )
                            .await
                            .unwrap_err();
                        assert_eq!(error, expected);
                        assert!(!error.to_string().contains("private AWS detail"));
                    }
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!("BEDROCK_URL={url}\nAWS_BEARER_TOKEN_BEDROCK=local-fixture-key\n"),
    )?;
    app.get("/bedrock-errors").await?.assert_ok();
    assert_eq!(server.await?.len(), 3);
    Ok(())
}

async fn upstream(
    method: &'static str,
    path: &'static str,
    requests: Vec<(u16, Value)>,
) -> (String, JoinHandle<Vec<Value>>) {
    upstream_with_headers(method, path, requests, "").await
}

async fn upstream_with_headers(
    method: &'static str,
    path: &'static str,
    requests: Vec<(u16, Value)>,
    headers: &'static str,
) -> (String, JoinHandle<Vec<Value>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/private/v1/", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let mut bodies = Vec::new();
        for (status, response) in requests {
            let (socket, _) = timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let (mut socket, body) = read_request(socket, method, path).await;
            bodies.extend(body);
            let response = response.to_string();
            let wire = format!(
                "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{response}",
                response.len(),
            );
            socket.get_mut().write_all(wire.as_bytes()).await.unwrap();
        }
        bodies
    });
    (url, server)
}

async fn read_request(
    socket: TcpStream,
    method: &str,
    path: &str,
) -> (BufReader<TcpStream>, Option<Value>) {
    let mut socket = BufReader::new(socket);
    let mut line = String::new();
    socket.read_line(&mut line).await.unwrap();
    assert_eq!(line.trim_end(), format!("{method} {path} HTTP/1.1"));
    let mut length = None;
    let mut authorized = false;
    let mut fixture_scope = false;
    loop {
        line.clear();
        assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
        if line == "\r\n" {
            break;
        }
        let (key, value) = line.split_once(':').unwrap();
        if key.eq_ignore_ascii_case("content-length") {
            length = Some(value.trim().parse().unwrap());
        }
        if key.eq_ignore_ascii_case("x-fixture-scope") {
            fixture_scope = value.trim() == "gemini-media";
        }
        if key.eq_ignore_ascii_case("authorization") {
            authorized = value.trim() == "Bearer local-fixture-key";
        }
        if (path == "/private/v1/interactions" || path.ends_with(":batchEmbedContents"))
            && key.eq_ignore_ascii_case("x-goog-api-key")
        {
            authorized = value.trim() == "local-fixture-key";
        }
        if path == "/private/v1/messages" && key.eq_ignore_ascii_case("x-api-key") {
            authorized = value.trim() == "local-fixture-key";
        }
    }
    assert!(authorized);
    if path.ends_with("gemini-embedding-2:batchEmbedContents") {
        assert!(fixture_scope);
    }
    if let Some(length) = length.filter(|length| *length > 0) {
        let mut body = vec![0; length];
        socket.read_exact(&mut body).await.unwrap();
        return (socket, Some(serde_json::from_slice(&body).unwrap()));
    }
    (socket, None)
}

#[tokio::test]
async fn gemini_text_embeddings_send_provider_options_per_batch_entry() -> TestResult {
    use openrust_ai::Embeddings;

    let (url, requests) = upstream(
        "POST",
        "/private/v1/models/gemini-embedding-001:batchEmbedContents",
        vec![(
            200,
            json!({"embeddings":[{"values":[1.0,2.0]},{"values":[3.0,4.0]}]}),
        )],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/embedding-options", || async {
                    let response = Embeddings::r#for(["left", "right"])
                        .unwrap()
                        .dimensions(2)
                        .with_provider_options(
                            "gemini",
                            serde_json::from_value(json!({"taskType":"RETRIEVAL_QUERY"})).unwrap(),
                        )
                        .generate_with(Some("gemini"), Some("gemini-embedding-001"))
                        .await
                        .unwrap();
                    assert_eq!(response.embeddings, [[1.0, 2.0], [3.0, 4.0]]);
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!("GEMINI_URL={url}\nGEMINI_API_KEY=local-fixture-key\n"),
    )?;
    app.get("/embedding-options").await?.assert_ok();
    assert_eq!(
        requests.await?,
        [json!({"requests":[
            {"model":"models/gemini-embedding-001","taskType":"RETRIEVAL_QUERY","outputDimensionality":2,"content":{"parts":[{"text":"left"}]}},
            {"model":"models/gemini-embedding-001","taskType":"RETRIEVAL_QUERY","outputDimensionality":2,"content":{"parts":[{"text":"right"}]}}
        ]})]
    );
    Ok(())
}

#[tokio::test]
async fn gemini_multimodal_embeddings_preserve_parts_and_batch_order() -> TestResult {
    use openrust::support::Str;
    use openrust_ai::{
        EmbeddingPart, Embeddings, ImageAttachment, MultimodalEmbeddingsPrompt, TranscriptionAudio,
    };
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGPg2S9/4D8DAAjEAqoqtepMAAAAAElFTkSuQmCC";
    const WAV: &[u8] = b"RIFF\x28\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x80\x3e\x00\x00\x00\x7d\x00\x00\x02\x00\x10\x00data\x04\x00\x00\x00\x00\x00\x05\x00";
    const MP4: &[u8] = b"\x00\x00\x00\x14ftypisom\x00\x00\x00\x00isom";
    const MOV: &[u8] = b"\x00\x00\x00\x14ftypqt  \x00\x00\x00\x00qt  ";
    let (url, requests) = upstream(
        "POST",
        "/private/v1/models/gemini-embedding-2:batchEmbedContents",
        vec![(
            200,
            json!({"embeddings":[{"values":[1.0,2.0]},{"values":[3.0,4.0]}],
            "usageMetadata":{"promptTokenCount":7}}),
        )],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/multimodal-embeddings", || async {
                    let document =
                        DocumentAttachment::from_bytes("fixture.pdf", b"%PDF-1.4".as_slice())
                            .unwrap();
                    let image =
                        ImageAttachment::from_bytes(Str::from_base64(PNG).unwrap()).unwrap();
                    let audio = TranscriptionAudio::from_bytes(WAV).unwrap();
                    let mp4 = openrust::http::UploadedFile::from_bytes(
                        "sample.bin".into(),
                        None,
                        MP4.into(),
                    );
                    let mov = openrust::http::UploadedFile::from_bytes(
                        "sample.bin".into(),
                        None,
                        MOV.into(),
                    );
                    let first = [
                        EmbeddingPart::Text("caption"),
                        EmbeddingPart::Document(&document),
                        EmbeddingPart::Image(&image),
                        EmbeddingPart::Video(&mp4),
                    ];
                    let second = [
                        EmbeddingPart::Text("query"),
                        EmbeddingPart::Audio(&audio),
                        EmbeddingPart::Video(&mov),
                    ];
                    let prompt = MultimodalEmbeddingsPrompt {
                        inputs: &[&first, &second],
                        model: "models/gemini-embedding-2",
                        dimensions: Some(2),
                        timeout: Duration::from_secs(10),
                    };
                    let options = serde_json::from_value(json!({"fixtureOption": true})).unwrap();
                    let headers = std::collections::BTreeMap::from([(
                        "x-fixture-scope".into(),
                        "gemini-media".into(),
                    )]);
                    let result = Embeddings::generate_multimodal_with_headers(
                        Some("gemini"),
                        prompt,
                        Some(&options),
                        &headers,
                    )
                    .await
                    .unwrap();
                    assert_eq!(result.embeddings, [vec![1.0, 2.0], vec![3.0, 4.0]]);
                    assert_eq!(result.usage.prompt_tokens, Some(7));
                    assert_eq!(result.model, "gemini-embedding-2");
                    let invalid = serde_json::from_value(json!({
                        "embedContentConfig": {"outputDimensionality": 8}
                    }))
                    .unwrap();
                    assert_eq!(
                        Embeddings::generate_multimodal_with_options(
                            Some("gemini"),
                            prompt,
                            Some(&invalid),
                        )
                        .await
                        .unwrap_err(),
                        AiError::InvalidProviderOptions,
                    );
                    assert_eq!(
                        Embeddings::generate_multimodal(Some("openai"), prompt)
                            .await
                            .unwrap_err(),
                        AiError::EndpointNotSupported
                    );
                    let empty = MultimodalEmbeddingsPrompt {
                        inputs: &[&[]],
                        ..prompt
                    };
                    assert_eq!(
                        Embeddings::generate_multimodal(Some("gemini"), empty)
                            .await
                            .unwrap_err(),
                        AiError::InvalidPrompt
                    );
                    let fake = openrust::http::UploadedFile::from_bytes(
                        "fake.mp4".into(),
                        Some("video/mp4".into()),
                        WAV.into(),
                    );
                    assert_eq!(
                        Embeddings::generate_multimodal(
                            Some("gemini"),
                            MultimodalEmbeddingsPrompt {
                                inputs: &[&[EmbeddingPart::Video(&fake)]],
                                ..prompt
                            }
                        )
                        .await
                        .unwrap_err(),
                        AiError::InvalidPrompt
                    );
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!("GEMINI_URL={url}\nGEMINI_API_KEY=local-fixture-key\n"),
    )?;
    app.get("/multimodal-embeddings").await?.assert_ok();
    let bodies = requests.await?;
    assert_eq!(
        bodies,
        [json!({"requests":[
            {"model":"models/gemini-embedding-2","outputDimensionality":2,"fixtureOption":true,"content":{"parts":[
                {"text":"caption"},{"inlineData":{"mimeType":"application/pdf","data":"JVBERi0xLjQ="}},
                {"inlineData":{"mimeType":"image/png","data":PNG}},
                {"inlineData":{"mimeType":"video/mp4","data":Str::to_base64(MP4)}}
            ]}},
            {"model":"models/gemini-embedding-2","outputDimensionality":2,"fixtureOption":true,"content":{"parts":[
                {"text":"query"},{"inlineData":{"mimeType":"audio/wav","data":Str::to_base64(WAV)}},
                {"inlineData":{"mimeType":"video/quicktime","data":Str::to_base64(MOV)}}
            ]}}
        ]})]
    );
    Ok(())
}

#[tokio::test]
async fn groq_short_retry_precedes_provider_failover() -> TestResult {
    let capacity = json!({"error":{"message":"private capacity diagnostic"}});
    let recovered = json!({"model":"groq-fixture","choices":[{"message":{"content":"recovered"},"finish_reason":"stop"}]});
    let (groq, groq_requests) = upstream_with_headers(
        "POST",
        "/private/v1/chat/completions",
        vec![
            (498, capacity.clone()),
            (200, recovered),
            (498, capacity.clone()),
            (498, capacity),
        ],
        "Retry-After: 0\r\n",
    )
    .await;
    let (backup, backup_requests) = upstream(
        "POST",
        "/private/v1/chat/completions",
        vec![(200, json!({"model":"backup-fixture","choices":[{"message":{"content":"fallback"},"finish_reason":"stop"}]}))],
    ).await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/groq-short-retry", || async {
                    let agent = agent("").with_providers([
                        ProviderTarget::new("groq"),
                        ProviderTarget::new("deepseek"),
                    ]);
                    let recovered = agent.prompt("recover in Groq").await.unwrap();
                    assert_eq!(recovered.text, "recovered");
                    assert_eq!(recovered.provider, "groq");
                    let fallback = agent.prompt("exhaust the retry").await.unwrap();
                    assert_eq!(fallback.text, "fallback");
                    assert_eq!(fallback.provider, "deepseek");
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "GROQ_URL={groq}\nGROQ_API_KEY=local-fixture-key\nGROQ_MODEL=groq-fixture\nDEEPSEEK_URL={backup}\nDEEPSEEK_API_KEY=local-fixture-key\nDEEPSEEK_MODEL=backup-fixture\n"
        ),
    )?;
    app.get("/groq-short-retry").await?.assert_ok();
    let requests = groq_requests.await?;
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[0], requests[1]);
    assert_eq!(requests[2], requests[3]);
    assert_eq!(
        requests[0]["messages"].as_array().unwrap().last().unwrap()["content"],
        "recover in Groq"
    );
    let backup = backup_requests.await?;
    assert_eq!(backup.len(), 1);
    assert_eq!(backup[0]["messages"], requests[2]["messages"]);
    assert_eq!(backup[0]["model"], "backup-fixture");
    Ok(())
}

#[tokio::test]
async fn provider_specific_text_errors_keep_their_classification() -> TestResult {
    let (claude, claude_server) = upstream("POST", "/private/v1/messages", vec![
        (429, json!({"type":"error","error":{"type":"rate_limit_error","details":{"error_code":"enforced_spend_limit_reached"},"message":"private upstream detail"}})),
        (429, json!({"error":{"type":"rate_limit_error","message":"private upstream detail"}})),
        (529, json!({"error":{"type":"overloaded_error","message":"private upstream detail"}})),
    ]).await;
    let (groq, groq_server) = upstream(
        "POST",
        "/private/v1/chat/completions",
        vec![(
            498,
            json!({"error":{"code":"capacity_exceeded","message":"private upstream detail"}}),
        )],
    )
    .await;
    let (xai, xai_server) = upstream(
        "POST",
        "/private/v1/responses",
        vec![
            (
                400,
                json!({"error":"Incorrect API key: private upstream detail"}),
            ),
            (
                400,
                json!({"error":"Incorrect API key: private upstream detail"}),
            ),
            (
                400,
                json!({"error":"Invalid parameter: private upstream detail"}),
            ),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/provider-errors", || async {
                    for (provider, expected) in [
                        ("anthropic", AiError::ProviderInsufficientCredits(429)),
                        ("anthropic", AiError::ProviderRateLimited),
                        ("anthropic", AiError::ProviderOverloaded(529)),
                        ("groq", AiError::ProviderOverloaded(498)),
                        ("xai", AiError::ProviderAuthenticationFailed),
                    ] {
                        let error = agent("")
                            .prompt_with(
                                "Fixture",
                                PromptOptions {
                                    provider: Some(provider),
                                    model: Some("fixture-model"),
                                    timeout: None,
                                },
                            )
                            .await
                            .unwrap_err();
                        assert_eq!(error, expected);
                        assert!(!error.to_string().contains("private upstream detail"));
                    }
                    for expected in [
                        AiError::ProviderAuthenticationFailed,
                        AiError::ProviderStatus(400),
                    ] {
                        let result = agent("")
                            .with_providers([
                                ProviderTarget::new("xai"),
                                ProviderTarget::new("unconfigured"),
                            ])
                            .stream("Fixture")
                            .await;
                        let Err(error) = result else {
                            panic!("应在建立流之前返回上游错误");
                        };
                        assert_eq!(error, expected);
                        assert!(!error.to_string().contains("private upstream detail"));
                    }
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "ANTHROPIC_URL={claude}\nANTHROPIC_API_KEY=local-fixture-key\nGROQ_URL={groq}\nGROQ_API_KEY=local-fixture-key\nXAI_URL={xai}\nXAI_MODEL=grok-fixture\nXAI_API_KEY=local-fixture-key\n"
        ),
    )?;
    app.get("/provider-errors").await?.assert_ok();
    assert_eq!(claude_server.await?.len(), 3);
    assert_eq!(groq_server.await?.len(), 1);
    assert_eq!(xai_server.await?.len(), 3);
    Ok(())
}

#[tokio::test]
async fn application_routes_call_both_openai_protocols() -> TestResult {
    let (chat_url, chat_server) = upstream(
        "POST",
        "/private/v1/chat/completions",
        vec![
            (
                200,
                json!({
                    "model": "resolved-chat",
                    "choices": [{"message": {"content": "你好"}}],
                    "usage": {"prompt_tokens": 3, "completion_tokens": 5}
                }),
            ),
            (429, json!({"error":{"message":"secret service response"}})),
            (402, json!({"error":{"message":"private DeepSeek balance"}})),
            (
                402,
                json!({"error":{"code":402,"message":"private OpenRouter balance"}}),
            ),
            (
                401,
                json!({"error":{"message":"private credential detail"}}),
            ),
            (400, json!({"error":{"message":"private parameter detail"}})),
            (429, json!({"error":{"code":"slow_down"}})),
        ],
    )
    .await;
    let (response_url, response_server) = upstream(
        "POST",
        "/private/v1/responses",
        vec![
            (
                200,
                json!({
                    "status": "completed",
                    "model": "resolved-responses",
                    "output": [
                        {"type": "reasoning",
                            "summary":[{"type":"summary_text","text":"Public summary"}],
                            "content":[{"type":"reasoning_text","text":"Private trace"}]},
                        {"type":"web_search_call","id":"ws_fixture","status":"completed",
                            "action":{"sources":[{"type":"url","url":"https://example.test/source"}]}},
                        {"type":"file_search_call","id":"fs_fixture","status":"completed",
                            "results":[{"file_id":"file_fixture","text":"matching passage"}]},
                        {"type": "message", "content": [{"type": "output_text", "text": "OK",
                            "annotations":[
                                {"type":"url_citation","url":"https://example.test/source",
                                    "title":"Source","start_index":0,"end_index":2},
                                {"type":"file_citation","file_id":"ignored"}
                            ]}]}
                    ],
                    "usage": {"input_tokens": 7, "output_tokens": 2}
                }),
            ),
            (
                429,
                json!({"error":{"type":"insufficient_quota","message":"private billing detail"}}),
            ),
            (
                200,
                json!({"model":"resolved-backup","status":"completed","output":[
                    {"type":"message","content":[{"type":"output_text","text":"backup response"}]}
                ]}),
            ),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/chat", || async {
                    let result = agent("请使用中文")
                        .with_messages([
                            Message::try_from(json!({"role":"user","content":"之前的问题"}))
                                .unwrap(),
                            Message::assistant("之前的回答"),
                        ])
                        .prompt("回应")
                        .await
                        .unwrap();
                    assert_eq!(result.provider, "deepseek");
                    assert_eq!(result.model, "resolved-chat");
                    assert_eq!(result.usage.prompt_tokens, Some(3));
                    assert_eq!(result.usage.completion_tokens, Some(5));
                    Response::json(StatusCode::OK, json!({"output": result.text}))
                })?;
                Route::get("/responses", || async {
                    let report =
                        DocumentAttachment::from_bytes("report.pdf", b"%PDF-1.4".as_slice())
                            .unwrap();
                    let earlier = Message::user_with_attachments("Earlier", [report]);
                    assert_eq!(json!(earlier), json!({"role":"user","content":"Earlier"}));
                    let result = agent("Use English")
                        .with_messages([earlier, Message::assistant("Answer")])
                        .prompt_with(
                            "Respond",
                            PromptOptions {
                                provider: Some("openai"),
                                model: Some("explicit-model"),
                                timeout: None,
                            },
                        )
                        .await
                        .unwrap();
                    assert_eq!(result.provider, "openai");
                    assert_eq!(result.model, "resolved-responses");
                    assert_eq!(result.usage.prompt_tokens, Some(7));
                    assert_eq!(result.usage.completion_tokens, Some(2));
                    assert_eq!(result.reasoning, "Public summary");
                    let tools = &result.steps[0].provider_tool_results;
                    assert_eq!(tools.len(), 2);
                    assert_eq!(tools[0].id.as_deref(), Some("ws_fixture"));
                    assert_eq!(
                        tools[0].browser_results.as_ref().unwrap()[0]["url"],
                        result.citations[0].url
                    );
                    assert_eq!(
                        tools[1].search_results.as_ref().unwrap()[0]["text"],
                        "matching passage"
                    );
                    assert_eq!(result.usage.server_tool_calls, None);
                    assert_eq!(result.usage.cost_in_usd_ticks, None);
                    let mut calls = 0;
                    let result = result.then(|response| {
                        calls += 1;
                        assert_eq!(response.meta().model, "resolved-responses");
                        assert_eq!(response.usage.total_tokens(), Some(9));
                    });
                    assert_eq!(calls, 1);
                    Response::json(
                        StatusCode::OK,
                        json!({"output": result.to_string(), "meta": result.meta()}),
                    )
                })?;
                Route::get("/error", || async {
                    let error = agent("").prompt("Fail").await.unwrap_err();
                    assert_eq!(error, AiError::ProviderRateLimited);
                    assert!(!error.to_string().contains("secret service response"));
                    Response::json(StatusCode::OK, json!({"verified": true}))
                })?;
                Route::get("/quota-error", || async {
                    let error = agent("")
                        .prompt_with(
                            "Check quota",
                            PromptOptions {
                                provider: Some("openai"),
                                model: None,
                                timeout: None,
                            },
                        )
                        .await
                        .unwrap_err();
                    assert_eq!(error, AiError::ProviderInsufficientCredits(429));
                    assert!(!error.to_string().contains("private billing detail"));
                    "verified"
                })?;
                Route::get("/balance-error", || async {
                    for provider in ["deepseek", "openrouter"] {
                        let error = agent("")
                            .prompt_with(
                                "Check balance",
                                PromptOptions {
                                    provider: Some(provider),
                                    model: Some("fixture-model"),
                                    timeout: None,
                                },
                            )
                            .await
                            .unwrap_err();
                        assert_eq!(error, AiError::ProviderInsufficientCredits(402));
                        assert!(!error.to_string().contains("private"));
                    }
                    "verified"
                })?;
                Route::get("/terminal-error", || async {
                    for expected in [
                        AiError::ProviderAuthenticationFailed,
                        AiError::ProviderStatus(400),
                    ] {
                        let error = agent("")
                            .with_providers([
                                ProviderTarget::new("deepseek"),
                                ProviderTarget::new("unconfigured-fixture"),
                            ])
                            .prompt("Check error")
                            .await
                            .unwrap_err();
                        assert_eq!(error, expected);
                        assert!(!error.to_string().contains("private"));
                    }
                    "verified"
                })?;
                Route::get("/rate-limit-fallback", || async {
                    let response = agent("")
                        .with_providers([
                            ProviderTarget::new("deepseek"),
                            ProviderTarget::new("openai"),
                        ])
                        .prompt("Check fallback")
                        .await
                        .unwrap();
                    assert_eq!(response.provider, "openai");
                    assert_eq!(response.text, "backup response");
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=deepseek\nDEEPSEEK_URL={chat_url}\nDEEPSEEK_API_KEY=local-fixture-key\nDEEPSEEK_MODEL=shared-default\nOPENAI_URL={response_url}\nOPENAI_API_KEY=local-fixture-key\nOPENAI_MODEL=unused-default\nOPENROUTER_URL={chat_url}\nOPENROUTER_API_KEY=local-fixture-key\n"
        ),
    )?;
    assert_eq!(
        app.get("/chat").await?.try_json::<Value>()?,
        json!({"output":"你好"})
    );
    assert_eq!(
        app.get("/responses").await?.try_json::<Value>()?,
        json!({"output":"OK","meta":{"provider":"openai","model":"resolved-responses",
            "citations":[{"url":"https://example.test/source","title":"Source","start_index":0,"end_index":2}]}})
    );
    assert_eq!(
        app.get("/error").await?.try_json::<Value>()?,
        json!({"verified":true})
    );
    app.get("/quota-error").await?.assert_ok();
    app.get("/balance-error").await?.assert_ok();
    app.get("/terminal-error").await?.assert_ok();
    app.get("/rate-limit-fallback").await?.assert_ok();
    let chat = chat_server.await?;
    let responses = response_server.await?;
    assert_eq!(chat[0]["model"], "shared-default");
    assert_eq!(
        chat[0]["messages"],
        json!([
            {"role":"system","content":"请使用中文"},
            {"role":"user","content":"之前的问题"},
            {"role":"assistant","content":"之前的回答"},
            {"role":"user","content":"回应"}
        ])
    );
    assert_eq!(
        responses[0]["input"],
        json!([
            {"type":"message","role":"user","content":[
                {"type":"input_text","text":"Earlier"},
                {"type":"input_file","filename":"report.pdf","file_data":"data:application/pdf;base64,JVBERi0xLjQ="}
            ]},
            {"type":"message","role":"assistant","content":"Answer"},
            {"type":"message","role":"user","content":"Respond"}
        ])
    );
    assert_eq!(responses[0]["instructions"], "Use English");
    assert_eq!(responses[0]["store"], true);
    assert_eq!(responses[0]["model"], "explicit-model");
    Ok(())
}

struct Support;
impl Agent for Support {
    fn instructions(&self) -> &str {
        "回答问题"
    }

    fn messages(&self) -> &[Message] {
        static HISTORY: std::sync::LazyLock<Vec<Message>> = std::sync::LazyLock::new(|| {
            vec![Message::user("历史问题"), Message::assistant("历史回答")]
        });
        HISTORY.as_slice()
    }
}

#[tokio::test]
async fn fake_and_manager_are_application_local() -> TestResult {
    let configure = |builder: openrust::foundation::configuration::ApplicationBuilder| {
        builder
            .with_providers(package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/probe", || async {
                    let faked = Support::is_faked().unwrap();
                    let (value, reasoning) = match Support.prompt("测试问题").await {
                        Ok(response) => (response.to_string(), response.reasoning),
                        Err(AiError::DefaultNotConfigured) => ("no default".into(), String::new()),
                        Err(error) => panic!("{error}"),
                    };
                    Response::json(
                        StatusCode::OK,
                        json!({"result": value, "reasoning": reasoning, "faked": faked}),
                    )
                })?;
                Route::get("/probe-stream", || async {
                    Support.stream("流式问题").await.unwrap().to_response()
                })?;
                Ok(())
            }))
    };
    let mut first = TestApp::create(configure)?;
    let mut second = TestApp::create(configure)?;
    first.boot().await?;
    second.boot().await?;
    let manager = first.app().container().make::<AiManager>()?;
    let fake = manager.fake_responses::<Support>([
        AgentResponse::fake_with_reasoning("模拟摘要", "模拟答案\n第二行").into(),
        AgentResponse::fake_with_reasoning("流式摘要", "流式答案").into(),
    ]);
    fake.assert_never_prompted();
    assert_eq!(
        first.get("/probe").await?.try_json::<Value>()?,
        json!({"result":"模拟答案\n第二行","reasoning":"模拟摘要","faked":true})
    );
    assert_eq!(
        second.get("/probe").await?.try_json::<Value>()?,
        json!({"result":"no default","reasoning":"","faked":false})
    );
    fake.assert_prompted(|prompt| {
        prompt.text == "测试问题" && prompt.messages[0] == Message::user("历史问题")
    });
    fake.assert_not_prompted(|prompt| prompt.text == "其他问题");
    fake.assert_prompted_times(1);
    let streamed = first.get("/probe-stream").await?;
    streamed.assert_ok();
    let body = std::str::from_utf8(streamed.body())?;
    let summary = body.find("流式摘要").unwrap();
    assert!(body[..summary].contains("reasoning_delta"));
    assert!(summary < body.find("流式答案").unwrap());
    fake.assert_prompted_times(2);
    fake.prevent_stray_prompts(true);
    assert_eq!(
        manager
            .prompt(&Support, "另一个", PromptOptions::default())
            .await
            .unwrap_err(),
        AiError::FakeExhausted
    );
    let second_manager = second.app().container().make::<AiManager>()?;
    assert!(!Arc::ptr_eq(&manager, &second_manager));
    assert!(second_manager.text_fake::<Support>().is_none());
    assert!(matches!(Ai::manager(), Err(AiError::Unavailable)));
    Ok(())
}

#[tokio::test]
async fn artisan_catalog_merges_config_and_survives_missing_upstream_listing() -> TestResult {
    let (url, server) = upstream(
        "GET",
        "/private/v1/models",
        vec![
            (
                200,
                json!({
                    "data": [
                        {"id": "Local", "name": "已发现", "input_modalities": ["text"]},
                        {"id": "local"},
                        {"id": "Local"}
                    ]
                }),
            ),
            (404, json!({"error": {"message": "private path"}})),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(|_, env| {
                Ok([
                    (
                        "app".into(),
                        serde_json::json!({"locale":"en","fallback_locale":"en"}),
                    ),
                    (
                        "ai".into(),
                        json!({
                            "default": "test",
                            "providers": {"test": {
                                "driver": "openai-compatible",
                                "url": env.get_utf8("AI_FIXTURE_URL")?,
                                "key_env": "AI_FIXTURE_KEY",
                                "models": {"text": {"default": "Local", "ids": ["manual"]}}
                            }}
                        }),
                    ),
                ]
                .into())
            })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!("AI_FIXTURE_KEY=local-fixture-key\nAI_FIXTURE_URL={url}\n"),
    )?;
    let first = app.artisan(["ai:models", "test", "--json"]).await;
    first.assert_successful();
    let first: Value = serde_json::from_str(&first.stdout)?;
    let models = first["models"].as_array().unwrap();
    assert_eq!(models.len(), 3);
    assert_eq!(models[0]["id"], "Local");
    assert_eq!(models[0]["name"], "已发现");
    assert_eq!(models[0]["configured"], true);
    assert_eq!(models[0]["discovered"], true);
    assert_eq!(models[1]["id"], "local");
    assert_eq!(models[2]["id"], "manual");
    assert_eq!(models[2]["discovered"], false);

    let second = app.artisan(["ai:models", "test", "--json"]).await;
    second.assert_successful();
    let second: Value = serde_json::from_str(&second.stdout)?;
    assert_eq!(second["models"].as_array().unwrap().len(), 2);
    assert_eq!(second["models"][0]["id"], "Local");
    assert_eq!(second["models"][1]["id"], "manual");
    assert!(
        second["discovery_error"]
            .as_str()
            .unwrap()
            .contains("HTTP 404")
    );
    assert!(
        !second["discovery_error"]
            .as_str()
            .unwrap()
            .contains("private path")
    );
    server.await?;
    Ok(())
}

#[tokio::test]
async fn sdk_text_stream_reads_before_eof_and_keeps_upstream_usage() -> TestResult {
    assert_chat_stream_usage("deepseek", "fixture-model", false).await?;
    assert_chat_stream_usage("minimax", "MiniMax-M3.1-Flash", true).await
}

async fn assert_chat_stream_usage(
    provider: &str,
    model: &'static str,
    reasoning_split: bool,
) -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/private/v1", listener.local_addr()?);
    let (received_delta, finish) = oneshot::channel();
    let server = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.unwrap();
        let (mut socket, request) =
            read_request(socket, "POST", "/private/v1/chat/completions").await;
        let request = request.unwrap();
        assert_eq!(request["model"], model);
        assert_eq!(request["stream"], true);
        assert_eq!(request["stream_options"]["include_usage"], true);
        if reasoning_split {
            assert_eq!(request["reasoning_split"], true);
        } else {
            assert!(request.get("reasoning_split").is_none());
        }
        socket
            .get_mut()
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            )
            .await
            .unwrap();
        let frame = format!(
            "data: {}\r\n\r\n",
            json!({"model":model,"choices":[{"delta":{"content":"你好"}}]}),
        );
        let split = frame.find('你').unwrap() + 1;
        let bytes = frame.as_bytes();
        socket.get_mut().write_all(&bytes[..split]).await.unwrap();
        tokio::task::yield_now().await;
        socket.get_mut().write_all(&bytes[split..]).await.unwrap();
        finish.await.unwrap();
        socket.get_mut().write_all(b"data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":4,\"completion_tokens\":2}}\n\ndata: [DONE]\n\n").await.unwrap();
    });
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(|path, env| {
                let mut config = support::config(path, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                ai["providers"]["minimax"] = json!({
                    "driver":"openai-compatible",
                    "url":env.get_utf8("CHAT_FIXTURE_URL")?,
                    "key_env":"CHAT_FIXTURE_KEY",
                    "chat_stream_usage":true,
                });
                config.insert("ai".into(), ai);
                Ok(config)
            })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "DEEPSEEK_URL={url}\nDEEPSEEK_API_KEY=local-fixture-key\nCHAT_FIXTURE_URL={url}\nCHAT_FIXTURE_KEY=local-fixture-key\n"
        ),
    )?;
    app.boot().await?;
    let manager = app.app().container().make::<AiManager>()?;
    let mut target = agent("回答问题");
    if reasoning_split {
        target = target.with_provider_options(
            provider,
            [("reasoning_split".into(), Value::Bool(true))]
                .into_iter()
                .collect(),
        );
    }
    let mut stream = manager
        .stream(
            &target,
            "验证",
            PromptOptions {
                timeout: Some(Duration::from_secs(5)),
                provider: Some(provider),
                model: Some(model),
            },
        )
        .await?
        .into_stream();
    assert!(matches!(
        stream.next().await.transpose()?.unwrap().data,
        StreamEventData::StreamStart { .. }
    ));
    assert!(matches!(
        stream.next().await.transpose()?.unwrap().data,
        StreamEventData::TextStart { .. }
    ));
    let part = stream.next().await.transpose()?.unwrap();
    assert!(matches!(part.data, StreamEventData::TextDelta { delta, .. } if delta == "你好"));
    received_delta.send(()).unwrap();
    assert!(matches!(
        stream.next().await.transpose()?.unwrap().data,
        StreamEventData::TextEnd { .. }
    ));
    let end = stream.next().await.transpose()?.unwrap();
    assert!(
        matches!(end.data, StreamEventData::StreamEnd { reason, usage }
        if reason == "stop" && usage.prompt_tokens == Some(4) && usage.completion_tokens == Some(2))
    );
    assert!(stream.next().await.is_none());
    server.await?;
    Ok(())
}

#[tokio::test]
async fn responses_stream_is_exposed_as_server_sent_events() -> TestResult {
    use openrust::json_schema::{JsonSchema, JsonSchemaTypeFactory, types::ObjectType};
    use openrust_ai::HasStructuredOutput;

    struct Notice;

    impl Agent for Notice {
        fn instructions(&self) -> &str {
            "Return a notice."
        }
    }

    impl HasStructuredOutput for Notice {
        fn schema(&self, schema: JsonSchemaTypeFactory) -> ObjectType {
            schema.object([("ok", schema.boolean().required(true).into())])
        }

        fn strict_schema(&self) -> bool {
            true
        }
    }

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/private/v1", listener.local_addr()?);
    let server = tokio::spawn(async move {
        let response = concat!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
            "data: {\"type\":\"response.created\",\"response\":{\"model\":\"local\"}}\n\n",
            "data: {\"type\":\"response.output_text.delta\",\"delta\":\"{\\\"ok\\\":true}\"}\n\n",
            "data: {\"type\":\"response.output_text.done\"}\n\n",
            "data: {\"type\":\"response.completed\",\"response\":{\"output\":[{\"type\":\"code_interpreter_call\",\"id\":\"ci_fixture\",\"status\":\"completed\",\"outputs\":[{\"type\":\"logs\",\"logs\":\"4\"}]}],\"usage\":{\"input_tokens\":2,\"output_tokens\":3}}}\n\n"
        );
        for (model, strict) in [
            ("local", false),
            ("named-model", true),
            ("anonymous-model", true),
        ] {
            let (socket, _) = timeout(Duration::from_secs(10), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let (mut socket, request) = read_request(socket, "POST", "/private/v1/responses").await;
            let request = request.unwrap();
            assert_eq!(request["model"], model);
            assert_eq!(request["stream"], true);
            let format = &request["text"]["format"];
            assert_eq!(format["type"], "json_schema");
            assert_eq!(format["strict"], strict);
            assert_eq!(format["schema"]["properties"]["ok"]["type"], "boolean");
            if strict {
                assert_eq!(format["schema"]["required"], json!(["ok"]));
            }
            socket
                .get_mut()
                .write_all(response.as_bytes())
                .await
                .unwrap();
        }
    });
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/stream", || async {
                    let schema = JsonSchema::object([("ok", JsonSchema::boolean().into())]);
                    agent("")
                        .with_schema(schema)
                        .stream("test")
                        .await
                        .unwrap()
                        .to_response()
                })?;
                Route::get("/named-stream", || async {
                    Notice
                        .stream_structured(
                            "test",
                            PromptOptions {
                                provider: Some("openai"),
                                model: Some("named-model"),
                                timeout: Some(Duration::from_secs(10)),
                            },
                        )
                        .await
                        .unwrap()
                        .to_response()
                })?;
                Route::get("/explicit-stream", || async {
                    let schema =
                        JsonSchema::object([("ok", JsonSchema::boolean().required(true).into())]);
                    agent("Return a notice.")
                        .with_schema(schema)
                        .strict()
                        .stream_with(
                            "test",
                            PromptOptions {
                                provider: Some("openai"),
                                model: Some("anonymous-model"),
                                timeout: Some(Duration::from_secs(10)),
                            },
                        )
                        .await
                        .unwrap()
                        .to_response()
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=openai\nOPENAI_URL={url}\nOPENAI_API_KEY=local-fixture-key\nOPENAI_MODEL=local\n"
        ),
    )?;
    for path in ["/stream", "/named-stream", "/explicit-stream"] {
        let response = app.get(path).await?;
        response.assert_ok();
        let body = std::str::from_utf8(response.body())?;
        let event = body
            .lines()
            .filter_map(|line| line.strip_prefix("data: "))
            .take_while(|line| *line != "[DONE]")
            .map(serde_json::from_str::<Value>)
            .collect::<Result<Vec<_>, _>>()?;
        assert_eq!(event.len(), 6);
        assert_eq!(event[2]["type"], "text_delta");
        assert_eq!(event[2]["delta"], r#"{"ok":true}"#);
        assert_eq!(event[4]["type"], "provider_tool_result");
        assert_eq!(event[4]["result"]["id"], "ci_fixture");
        assert_eq!(event[4]["result"]["code_results"][0]["logs"], "4");
        assert_eq!(event[5]["usage"]["prompt_tokens"], 2);
        assert!(event[5]["usage"].get("server_tool_calls").is_none());
        assert!(body.ends_with("data: [DONE]\n\n"));
    }
    server.await?;
    Ok(())
}

#[tokio::test]
async fn gemini_interactions_returns_structured_text_and_reported_usage() -> TestResult {
    use openrust::json_schema::JsonSchema;

    let completed = |text: &str| {
        json!({
            "status":"completed","model":"resolved-gemini",
            "steps":[{"type":"model_output","content":[{"type":"text","text":text}]}],
            "usage":{"total_input_tokens":8,"total_output_tokens":3,"total_thought_tokens":2}
        })
    };
    let (url, server) = upstream(
        "POST",
        "/private/v1/interactions",
        vec![
            (200, completed(r#"{"name":"pear"}"#)),
            (200, completed("invalid JSON")),
            (200, json!({"status":"requires_action","steps":[]})),
            (200, completed("History received")),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(|base, env| {
                let mut config = support::config(base, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                ai["providers"]["gemini"]["gemini_interactions"] = true.into();
                config.insert("ai".into(), ai);
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/gemini-interactions", || async {
                    let schema =
                        JsonSchema::object([("name", JsonSchema::string().required(true).into())]);
                    let prompt = agent("Extract the fruit.").with_schema(schema);
                    let output = prompt.prompt("A pear").await.unwrap();
                    assert_eq!(output.structured["name"], "pear");
                    assert_eq!(output.response.model, "resolved-gemini");
                    assert_eq!(output.response.usage.prompt_tokens, Some(8));
                    assert_eq!(output.response.usage.completion_tokens, Some(5));
                    assert_eq!(
                        prompt.prompt("Malformed").await.unwrap_err(),
                        AiError::InvalidStructuredResponse
                    );
                    assert_eq!(
                        prompt.prompt("Pending").await.unwrap_err(),
                        AiError::InvalidResponse
                    );
                    let pdf = DocumentAttachment::from_bytes("sample.pdf", b"%PDF-1.4".as_slice())
                        .unwrap();
                    let output = agent("")
                        .with_messages([
                            Message::user_with_attachments("Earlier", [pdf]),
                            Message::assistant("Understood"),
                        ])
                        .prompt("Continue")
                        .await
                        .unwrap();
                    assert_eq!(output.text, "History received");
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=gemini\nGEMINI_URL={url}\nGEMINI_API_KEY=local-fixture-key\nGEMINI_MODEL=fixture\n"
        ),
    )?;
    app.get("/gemini-interactions").await?.assert_ok();
    let calls = server.await?;
    assert_eq!(calls.len(), 4);
    assert_eq!(
        calls[0],
        json!({"model":"fixture","input":"A pear","store":false,
            "system_instruction":"Extract the fruit.","response_format":{
                "type":"text","mime_type":"application/json",
                "schema":calls[0]["response_format"]["schema"]
            }
        })
    );
    assert_eq!(
        calls[0]["response_format"]["schema"]["properties"]["name"]["type"],
        "string"
    );
    assert_eq!(
        calls[0]["response_format"]["schema"]["required"],
        json!(["name"])
    );
    assert_eq!(
        calls[3],
        json!({"model":"fixture","store":false,"input":[
            {"type":"user_input","content":[{"type":"text","text":"Earlier"},{"type":"document","mime_type":"application/pdf","data":"JVBERi0xLjQ="}]},
            {"type":"model_output","content":[{"type":"text","text":"Understood"}]},
            {"type":"user_input","content":[{"type":"text","text":"Continue"}]}
        ]})
    );
    Ok(())
}

#[tokio::test]
async fn structured_prompt_sends_nested_schema_and_rejects_invalid_results() -> TestResult {
    use openrust::json_schema::JsonSchema;

    #[derive(serde::Deserialize)]
    struct NoticeRow {
        name: String,
    }

    #[derive(serde::Deserialize)]
    struct NoticeRows {
        rows: Vec<NoticeRow>,
    }

    let nested = JsonSchema::object([("name", JsonSchema::string().required(true).into())])
        .without_additional_properties();
    let schema = JsonSchema::object([(
        "rows",
        JsonSchema::array().items(nested).required(true).into(),
    )])
    .without_additional_properties();
    let expected = json!({"rows":[{"name":"sample"}]});
    let (chat_url, chat_server) = upstream(
        "POST",
        "/private/v1/chat/completions",
        vec![
            (
                200,
                json!({"choices":[{"message":{"content":expected.to_string()}}]}),
            ),
            (
                200,
                json!({"choices":[{"message":{"content":"literal answer"}}]}),
            ),
            (200, json!({"choices":[{"message":{"refusal":"refused"}}]})),
        ],
    )
    .await;
    let (responses_url, response_server) = upstream("POST", "/private/v1/responses", vec![
        (200, json!({"status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":expected.to_string()}]}]})),
    ]).await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/structured", || async {
                    let nested =
                        JsonSchema::object([("name", JsonSchema::string().required(true).into())]);
                    let schema = JsonSchema::object([(
                        "rows",
                        JsonSchema::array().items(nested).required(true).into(),
                    )]);
                    let agent = agent("Return rows.").with_schema(schema).strict();
                    let mut calls = 0;
                    let good = agent.prompt("A row").await.unwrap().then(|response| {
                        calls += 1;
                        let decoded = response.decode::<NoticeRows>().unwrap();
                        assert_eq!(decoded.rows[0].name, "sample");
                        assert_eq!(response.meta().provider, "deepseek");
                    });
                    assert_eq!(calls, 1);
                    assert_eq!(good.structured["rows"][0]["name"], "sample");
                    assert_eq!(good.to_string(), r#"{"rows":[{"name":"sample"}]}"#);
                    let mut edited = good.clone();
                    edited
                        .structured
                        .insert("note".into(), json!("引文 \"示例\"\n末行"));
                    assert_eq!(
                        serde_json::from_str::<Value>(&edited.to_string()).unwrap(),
                        json!({"rows":[{"name":"sample"}],"note":"引文 \"示例\"\n末行"})
                    );
                    let decoded = good.decode::<NoticeRows>().unwrap();
                    assert_eq!(decoded.rows[0].name, "sample");
                    assert!(matches!(
                        good.decode::<NoticeRow>(),
                        Err(AiError::InvalidStructuredResponse)
                    ));
                    assert_eq!(
                        good.decode::<Value>().unwrap(),
                        json!({"rows":[{"name":"sample"}]})
                    );
                    assert_eq!(
                        agent.prompt("Malformed").await.unwrap_err(),
                        AiError::InvalidStructuredResponse
                    );
                    assert_eq!(agent.prompt("Refused").await.unwrap_err(), AiError::Refused);
                    let response = agent
                        .prompt_with(
                            "explicit provider",
                            PromptOptions {
                                provider: Some("openai"),
                                model: Some("schema-model"),
                                timeout: None,
                            },
                        )
                        .await
                        .unwrap();
                    Response::json(StatusCode::OK, response)
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=deepseek\nDEEPSEEK_URL={chat_url}\nDEEPSEEK_API_KEY=local-fixture-key\nDEEPSEEK_MODEL=fixture\nOPENAI_URL={responses_url}\nOPENAI_API_KEY=local-fixture-key\n"
        ),
    )?;
    assert_eq!(app.get("/structured").await?.try_json::<Value>()?, expected);
    let expected_schema = openrust::json_schema::Type::from(schema).to_array()?;
    for request in chat_server.await? {
        assert_eq!(request["response_format"]["type"], "json_schema");
        assert_eq!(
            request["response_format"]["json_schema"]["schema"],
            expected_schema
        );
        assert_eq!(request["response_format"]["json_schema"]["strict"], true);
    }
    let requests = response_server.await?;
    assert_eq!(requests[0]["text"]["format"]["type"], "json_schema");
    assert_eq!(requests[0]["text"]["format"]["schema"], expected_schema);
    assert_eq!(requests[0]["text"]["format"]["strict"], true);
    Ok(())
}

#[tokio::test]
async fn structured_agent_queue_preserves_schema_and_options() -> TestResult {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use openrust::{
        json_schema::{JsonSchema, JsonSchemaTypeFactory, types::ObjectType},
        queue::QueueError,
        support::facades::Queue,
    };
    use openrust_ai::{AgentQueueCatch, AgentQueueThen, HasStructuredOutput, QueueableAgent};

    static COMPLETED: AtomicUsize = AtomicUsize::new(0);
    static FAILED: AtomicUsize = AtomicUsize::new(0);

    #[derive(serde::Serialize, serde::Deserialize)]
    struct Notice;

    impl Agent for Notice {
        fn instructions(&self) -> &str {
            "Return the notice."
        }
    }

    impl QueueableAgent for Notice {
        const QUEUE_JOB: &'static str = "ai.test.notice";

        fn queued_then(name: &str) -> Option<AgentQueueThen<Self>> {
            (name == "completed").then_some(|_, response| {
                Box::pin(async move {
                    assert_eq!(response.model, "named-model");
                    assert_eq!(
                        serde_json::from_str::<Value>(&response.text).unwrap(),
                        json!({"notice":"open"})
                    );
                    COMPLETED.fetch_add(1, Ordering::Relaxed);
                    Ok(())
                })
            })
        }

        fn queued_catch(name: &str) -> Option<AgentQueueCatch<Self>> {
            (name == "failed").then_some(|_, error| {
                Box::pin(async move {
                    let QueueError::Execution { source } = error else {
                        panic!("应返回生成失败");
                    };
                    assert_eq!(
                        source.downcast_ref::<AiError>(),
                        Some(&AiError::InvalidStructuredResponse)
                    );
                    FAILED.fetch_add(1, Ordering::Relaxed);
                    Ok(())
                })
            })
        }
    }

    impl HasStructuredOutput for Notice {
        fn schema(&self, schema: JsonSchemaTypeFactory) -> ObjectType {
            schema.object([("notice", schema.string().required(true).into())])
        }

        fn strict_schema(&self) -> bool {
            true
        }
    }

    let output = json!({"status":"completed","output":[{"type":"message","content":[
        {"type":"output_text","text":"{\"notice\":\"open\"}"}
    ]}]});
    let (url, server) = upstream(
        "POST",
        "/private/v1/responses",
        vec![(200, output.clone()), (200, output)],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(package_providers())
            .with_config(|base, env| {
                let mut cfg = support::config(base, env)?;
                cfg.insert(
                    "queue".into(),
                    json!({"default":"sync","connections":{"sync":{"driver":"sync"}}}),
                );
                Ok(cfg)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/structured-queue", || async {
                    Notice::register_queue(Queue::manager().unwrap().as_ref()).unwrap();
                    let options = |model| PromptOptions {
                        provider: Some("openai"),
                        model: Some(model),
                        timeout: None,
                    };
                    Notice
                        .queue_structured_with("Named notice", options("named-model"))
                        .unwrap()
                        .then("completed")
                        .catch("failed")
                        .dispatch()
                        .await
                        .unwrap();
                    agent("Return the notice.")
                        .with_schema(JsonSchema::object([(
                            "notice",
                            JsonSchema::string().required(true).into(),
                        )]))
                        .strict()
                        .queue_with("Anonymous notice", options("anonymous-model"))
                        .unwrap()
                        .dispatch()
                        .await
                        .unwrap();

                    let fake = Notice::fake([r#"{"notice":"test"}"#.to_owned()]).unwrap();
                    fake.assert_never_queued();
                    assert!(
                        Notice
                            .queue_structured(" ")
                            .unwrap()
                            .dispatch()
                            .await
                            .is_err()
                    );
                    fake.assert_never_queued();
                    let timeout = Duration::from_secs(7);
                    Notice
                        .queue_structured_with(
                            "Queued fixture",
                            PromptOptions {
                                timeout: Some(timeout),
                                ..options("fake-model")
                            },
                        )
                        .unwrap()
                        .dispatch()
                        .await
                        .unwrap();
                    fake.assert_queued(|queued| {
                        queued.text == "Queued fixture"
                            && queued.provider.as_deref() == Some("openai")
                            && queued.model.as_deref() == Some("fake-model")
                            && queued.timeout == Some(timeout)
                            && !queued.broadcast
                    });
                    fake.assert_not_queued(|queued| queued.text == " ");
                    assert_eq!(fake.recorded_queued().len(), 1);
                    fake.assert_prompted_times(1);
                    let invoked = fake.recorded();
                    assert_eq!(invoked[0].text, "Queued fixture");
                    assert_eq!(
                        invoked[0].schema.as_ref().unwrap()["required"],
                        json!(["notice"])
                    );
                    Notice::fake(["invalid JSON".to_owned()]).unwrap();
                    let failed = Notice
                        .queue_structured_with("Invalid notice", options("fake-model"))
                        .unwrap()
                        .then("completed")
                        .catch("failed")
                        .dispatch()
                        .await;
                    assert!(matches!(
                        failed,
                        Err(QueueError::Execution { source })
                            if source.downcast_ref::<AiError>() == Some(&AiError::InvalidStructuredResponse)
                    ));
                    assert_eq!(COMPLETED.load(Ordering::Relaxed), 1);
                    assert_eq!(FAILED.load(Ordering::Relaxed), 1);
                    Response::empty(StatusCode::OK)
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!("OPENAI_URL={url}\nOPENAI_API_KEY=local-fixture-key\n"),
    )?;
    app.get("/structured-queue").await?.assert_ok();
    let requests = server.await?;
    for (request, model) in requests.iter().zip(["named-model", "anonymous-model"]) {
        assert_eq!(request["model"], model);
        let format = &request["text"]["format"];
        assert_eq!(format["type"], "json_schema");
        assert_eq!(format["strict"], true);
        assert_eq!(format["schema"]["required"], json!(["notice"]));
        assert_eq!(format["schema"]["properties"]["notice"]["type"], "string");
    }
    Ok(())
}

#[test]
fn bedrock_default_connection_follows_the_compiled_driver() {
    let env = openrust::config::Environment::from_iter([("BEDROCK_URL", "http://127.0.0.1:1234")]);
    let config = openrust_ai::default_config(&env).unwrap();
    let connection = config["providers"].get("bedrock");
    assert_eq!(connection.is_some(), cfg!(feature = "bedrock"));
    if let Some(value) = connection {
        assert_eq!(value["url"], "http://127.0.0.1:1234");
    }
}
