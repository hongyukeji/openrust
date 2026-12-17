mod support;

use std::{
    error::Error,
    fs,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use openrust::{
    database::migrations::MigrationEntry,
    foundation::configuration::Routing,
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    json_schema::{JsonSchemaTypeFactory, types::ObjectType},
    support::facades::Route,
    testing::TestApp,
    validation::RuleSet,
};
use openrust_ai::{
    Agent, AiError, AiResult, ConversationParticipant, FinishReason, PromptOptions, ProviderTarget,
    ProviderTool, RemembersConversations, StreamEventData, Tool, ToolRequest, ToolResult, agent,
};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    task::JoinHandle,
    time::timeout,
};

type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

#[tokio::test]
async fn similarity_search_can_require_and_remove_approval() -> TestResult {
    use openrust_ai::SimilaritySearch;

    let call = json!({"choices":[{"message":{"content":null,"tool_calls":[{
        "id":"call_search","type":"function",
        "function":{"name":"SimilaritySearch","arguments":"{\"query\":\"policy\"}"}
    }]}}]});
    let (url, requests) = fixture(
        "chat/completions",
        vec![
            call.clone(),
            call,
            json!({"choices":[{"message":{"content":"完成"}}]}),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/search-approval", || async {
                    let executions = Arc::new(AtomicUsize::new(0));
                    let search = || {
                        let executions = executions.clone();
                        SimilaritySearch::using(move |query| {
                            executions.fetch_add(1, Ordering::Relaxed);
                            Box::pin(async move { Ok(vec![json!({"title":query})]) })
                        })
                        .require_approval(Some("审核检索".into()))
                    };
                    let options = PromptOptions {
                        provider: Some("deepseek"),
                        model: Some("fixture"),
                        timeout: None,
                    };
                    let error = agent("")
                        .with_tools(vec![Arc::new(search())])
                        .prompt_with("检索", options)
                        .await
                        .unwrap_err();
                    assert!(matches!(error, AiError::ApprovalNotResumable { pending }
                        if pending.len() == 1 && pending[0].id == "call_search"
                            && pending[0].reason.as_deref() == Some("审核检索")));
                    assert_eq!(executions.load(Ordering::Relaxed), 0);
                    let response = agent("")
                        .with_tools(vec![Arc::new(search().without_approval())])
                        .prompt_with("检索", options)
                        .await
                        .unwrap();
                    assert_eq!(response.text, "完成");
                    assert_eq!(executions.load(Ordering::Relaxed), 1);
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!("DEEPSEEK_URL={url}\nDEEPSEEK_API_KEY=fixture-key\n"),
    )?;
    app.get("/search-approval").await?.assert_ok();
    let requests = requests.await?;
    assert_eq!(requests.len(), 3);
    let messages = requests[2]["messages"].as_array().unwrap();
    let result = messages.last().unwrap();
    assert_eq!(result["tool_call_id"], "call_search");
    assert!(result["content"].as_str().unwrap().contains("policy"));
    Ok(())
}

#[tokio::test]
async fn mcp_client_preserves_parameters_when_references_cannot_be_resolved() -> TestResult {
    use openrust::json_schema::Serializer;
    use openrust_ai::{McpServerTool, McpTool};
    use rmcp::{RoleClient, service::serve_directly};

    let (transport, _server) = tokio::io::duplex(4096);
    let client = serve_directly::<RoleClient, _, _, _, _>((), transport, None);
    let definition: rmcp::model::Tool = serde_json::from_value(json!({
        "name": "lookup",
        "inputSchema": {
            "type": "object",
            "properties": {
                "sku": {"$ref": "#/$defs/missing"},
                "quantity": {"$ref": "https://example.invalid/schema", "type": "integer", "minimum": 1},
                "note": {"$ref": "#/$defs/cycle", "description": "Optional note"},
                "active": {"$ref": "#/$defs/%61ctive~1flag", "description": "Override"}
            },
            "$defs": {
                "cycle": {"$ref": "#/$defs/cycle"},
                "active/flag": {"type": "boolean", "description": "Original"}
            },
            "required": ["sku", "active"]
        }
    }))?;
    let tool = McpTool::new(client.peer().clone(), definition.clone())?;
    assert_eq!(tool.name(), "mcp_tools_lookup");
    let schema = Serializer::serialize(tool.schema(JsonSchemaTypeFactory))?;
    assert_eq!(
        schema["properties"],
        json!({
            "active": {"type": "boolean", "description": "Override"},
            "note": {"type": "string", "description": "Optional note"},
            "quantity": {"type": "integer", "minimum": 1},
            "sku": {"type": "string"}
        })
    );
    assert_eq!(schema["type"], "object");
    let required = schema["required"].as_array().unwrap();
    assert_eq!(required.len(), 2);
    assert!(required.contains(&json!("active")) && required.contains(&json!("sku")));
    assert!(matches!(
        McpServerTool::new(definition, |_| async { unreachable!() }),
        Err(AiError::InvalidSchema)
    ));

    let definition = serde_json::from_value(json!({
        "name": "lookup",
        "inputSchema": {"type": "array", "items": {"type": "string"}}
    }))?;
    let tool = McpTool::new(client.peer().clone(), definition)?;
    let schema = Serializer::serialize(tool.schema(JsonSchemaTypeFactory))?;
    assert_eq!(schema, json!({"type": "object"}));
    client.cancel().await?;
    Ok(())
}

#[tokio::test]
async fn mcp_client_merges_all_of_parameters_recursively() -> TestResult {
    use openrust::json_schema::Serializer;
    use openrust_ai::McpTool;
    use rmcp::{RoleClient, service::serve_directly};

    let (transport, _server) = tokio::io::duplex(4096);
    let client = serve_directly::<RoleClient, _, _, _, _>((), transport, None);
    let definition = serde_json::from_value(json!({
        "name": "lookup",
        "inputSchema": {
            "$defs": {"base": {
                "type": "object",
                "properties": {"filter": {"type":"object", "properties": {
                    "sku": {"type":"string", "minLength":1}
                }, "required":["sku"]}},
                "required":["filter"]
            }},
            "allOf": [
                {"$ref": "#/$defs/base"},
                {"allOf": [{"properties": {"limit": {"type":"integer", "minimum":1}},
                    "required":["limit"]}]}
            ],
            "properties":{"filter":{"properties":{
                "sku":{"description":"Stock ID"},
                "active":{"type":"boolean"}
            }}},
            "required":["filter"],
            "additionalProperties":false
        }
    }))?;
    let tool = McpTool::new(client.peer().clone(), definition)?;
    let schema = Serializer::serialize(tool.schema(JsonSchemaTypeFactory))?;
    assert_eq!(schema["type"], "object");
    assert_eq!(
        schema["properties"],
        json!({
            "filter": {"type":"object", "properties": {
                "sku": {"type":"string", "minLength":1, "description":"Stock ID"},
                "active": {"type":"boolean"}
            }, "required":["sku"]},
            "limit": {"type":"integer", "minimum":1}
        })
    );
    let required = schema["required"].as_array().unwrap();
    assert_eq!(required.len(), 2);
    assert!(required.contains(&json!("filter")) && required.contains(&json!("limit")));
    assert_eq!(schema["additionalProperties"], false);
    client.cancel().await?;
    Ok(())
}

#[tokio::test]
async fn mcp_client_merges_object_one_of_parameters() -> TestResult {
    use openrust::json_schema::Serializer;
    use openrust_ai::McpTool;
    use rmcp::{RoleClient, service::serve_directly};

    let (transport, _server) = tokio::io::duplex(4096);
    let client = serve_directly::<RoleClient, _, _, _, _>((), transport, None);
    let definition = serde_json::from_value(json!({
        "name": "lookup",
        "inputSchema": {
            "oneOf": [
                {"type":"object", "additionalProperties":false, "properties": {
                    "id":{"type":"string", "minLength":1},
                    "filter":{"type":"object", "properties":{"sku":{"type":"string"}}}
                }, "required":["id", "filter"]},
                {"type":"object", "additionalProperties":false, "properties": {
                    "id":{"type":"integer", "minimum":1},
                    "filter":{"type":"object", "properties":{"active":{"type":"boolean"}}},
                    "limit":{"type":"integer"}
                }, "required":["id", "limit"]},
                {"type":"string"}
            ],
            "properties":{"tenant":{"type":"string"}},
            "required":["tenant"]
        }
    }))?;
    let tool = McpTool::new(client.peer().clone(), definition)?;
    let schema = Serializer::serialize(tool.schema(JsonSchemaTypeFactory))?;
    assert_eq!(schema["type"], "object");
    assert_eq!(
        schema["properties"]["id"],
        json!({"type":["string","integer"]})
    );
    assert_eq!(
        schema["properties"]["filter"]["properties"],
        json!({
            "active":{"type":"boolean"}, "sku":{"type":"string"}
        })
    );
    assert_eq!(schema["properties"]["limit"], json!({"type":"integer"}));
    let required = schema["required"].as_array().unwrap();
    assert_eq!(required.len(), 2);
    assert!(required.contains(&json!("id")) && required.contains(&json!("tenant")));
    assert_eq!(schema["additionalProperties"], false);
    client.cancel().await?;
    Ok(())
}

#[tokio::test]
async fn mcp_client_normalizes_scalar_one_of_any_of_and_const() -> TestResult {
    use openrust::json_schema::Serializer;
    use openrust_ai::McpTool;
    use rmcp::{RoleClient, service::serve_directly};

    let (transport, _server) = tokio::io::duplex(4096);
    let client = serve_directly::<RoleClient, _, _, _, _>((), transport, None);
    let definition = serde_json::from_value(json!({
        "name": "lookup",
        "inputSchema": {"type":"object", "properties":{
            "id":{"description":"Stock ID", "minLength":1, "oneOf":[
                {"type":"string"}, {"type":"integer"}, {"type":"null"}
            ]},
            "code":{"minLength":2, "oneOf":[{"type":"string"},{"type":"string"}]},
            "query":{"description":"Stock query", "properties":{"tenant":{"type":"string"}},
                "required":["tenant"], "anyOf":[
                    {"type":"object", "properties":{"sku":{"const":"demo"}}, "required":["sku"]},
                    {"type":"object", "properties":{"count":{"const":3,"default":null}}, "required":["count"]},
                    {"type":"null"}
                ]
            },
            "active":{"const":false, "enum":[true]}
        }}
    }))?;
    let tool = McpTool::new(client.peer().clone(), definition)?;
    let schema = Serializer::serialize(tool.schema(JsonSchemaTypeFactory))?;
    let properties = &schema["properties"];
    assert_eq!(
        properties["id"],
        json!({"description":"Stock ID","type":["string","integer","null"]})
    );
    assert_eq!(
        properties["active"],
        json!({"type":"boolean","enum":[false]})
    );
    assert_eq!(properties["code"], json!({"type":"string","minLength":2}));
    let query = &properties["query"];
    assert_eq!(query["description"], "Stock query");
    let variants = query["anyOf"].as_array().unwrap();
    assert_eq!(variants.len(), 3);
    for (branch, (name, expected)) in variants.iter().zip([
        ("sku", json!({"type":"string","enum":["demo"]})),
        ("count", json!({"type":"integer","enum":[3]})),
    ]) {
        assert_eq!(branch["properties"][name], expected);
        assert_eq!(branch["properties"]["tenant"], json!({"type":"string"}));
        let required = branch["required"].as_array().unwrap();
        assert_eq!(required.len(), 2);
        assert!(required.contains(&json!(name)) && required.contains(&json!("tenant")));
    }
    assert_eq!(variants[2], json!({"type":"null"}));
    client.cancel().await?;
    Ok(())
}

#[path = "../database/migrations/2026_01_11_000001_create_agent_conversation_tables.rs"]
mod migration;

static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
    "database/migrations/2026_01_11_000001_create_agent_conversation_tables.rs",
    &migration::Definition,
)];

#[test]
fn tool_result_preserves_denial_and_execution_failure_separately() -> TestResult {
    let legacy: ToolResult = serde_json::from_value(json!({
        "id": "old", "name": "lookup", "result": "tool failed", "failed": true
    }))?;
    assert!(legacy.failed && !legacy.denied);
    assert!(legacy.arguments.is_empty());
    assert_eq!(legacy.error(), Some("tool failed"));

    let mut denied = ToolResult::new("new", "lookup", "not approved");
    assert!(denied.successful());
    denied.denied = true;
    assert!(!denied.successful());
    assert_eq!(denied.error(), Some("not approved"));
    assert_eq!(serde_json::from_value::<ToolResult>(json!(denied))?, denied);
    assert!(json!(denied)["denied"].as_bool().unwrap());
    assert!(!json!(denied)["failed"].as_bool().unwrap());
    Ok(())
}

struct Lookup(AtomicUsize);

impl Tool for Lookup {
    fn name(&self) -> &str {
        "lookup"
    }

    fn description(&self) -> &str {
        "Look up a product in the local catalog"
    }

    fn schema(&self, schema: JsonSchemaTypeFactory) -> ObjectType {
        schema.object([("sku", schema.string().required(true).into())])
    }

    fn handle<'a>(&'a self, request: ToolRequest<'a>) -> HttpFuture<'a, AiResult<String>> {
        Box::pin(async move {
            #[derive(Deserialize)]
            struct Arguments {
                sku: String,
            }
            request
                .validate(RuleSet::parse([("sku", "required|string")]).unwrap())
                .await
                .map_err(|_| openrust_ai::AiError::InvalidToolArguments)?;
            let args = request.decode::<Arguments>()?;
            assert_eq!(args.sku, "demo");
            assert!(matches!(
                request.tool_call_id(),
                "call_fixture" | "fc_fixture"
            ));
            assert_eq!(request.tool_invocation_id().len(), 26);
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(json!({"sku":args.sku,"quantity":4}).to_string())
        })
    }
}

async fn fixture(path: &'static str, replies: Vec<Value>) -> (String, JoinHandle<Vec<Value>>) {
    native_fixture("v1", path, "authorization", "Bearer fixture-key", replies).await
}

async fn native_fixture(
    version: &'static str,
    path: &'static str,
    auth_header: &'static str,
    auth_value: &'static str,
    replies: Vec<Value>,
) -> (String, JoinHandle<Vec<Value>>) {
    let replies = replies
        .into_iter()
        .map(|value| ("application/json", value.to_string()))
        .collect();
    http_fixture(version, path, auth_header, auth_value, replies).await
}

#[tokio::test]
async fn ollama_replays_thinking_and_named_results_in_persisted_history() -> TestResult {
    check_ollama_history::<false>().await
}

#[tokio::test]
async fn ollama_replays_streamed_thinking_and_named_results_in_persisted_history() -> TestResult {
    check_ollama_history::<true>().await
}

async fn check_ollama_history<const STREAM: bool>() -> TestResult {
    use futures_util::StreamExt;

    struct Catalog {
        declared: Arc<Lookup>,
        replacement: Arc<Lookup>,
        resolutions: AtomicUsize,
    }

    impl Agent for Catalog {
        fn instructions(&self) -> &str {
            ""
        }

        fn tools(&self) -> Vec<Arc<dyn Tool>> {
            vec![self.declared.clone()]
        }

        fn resolve_tools(&self, declared: Vec<Arc<dyn Tool>>) -> Vec<Arc<dyn Tool>> {
            assert_eq!(declared[0].name(), "lookup");
            self.resolutions.fetch_add(1, Ordering::Relaxed);
            vec![self.replacement.clone()]
        }
    }

    impl RemembersConversations for Catalog {}

    let call = json!({
        "id":"call_fixture","function":{"name":"lookup","arguments":{"sku":"demo"}}
    });
    let available = json!({"done":true,"done_reason":"stop","message":{"content":"available"}});
    let mut replies = if STREAM {
        let frames = [
            json!({"done":false,"message":{"thinking":"Check "}}),
            json!({"done":false,"message":{"thinking":"stock first."}}),
            json!({"done":false,"message":{"tool_calls":[call]}}),
            json!({"done":true,"done_reason":"stop","message":{}}),
        ];
        vec![
            (
                "application/x-ndjson",
                frames.iter().map(|frame| format!("{frame}\n")).collect(),
            ),
            ("application/x-ndjson", format!("{available}\n")),
        ]
    } else {
        vec![
            ("application/json", json!({"done":true,"message":{"content":"","thinking":"Check stock first.","tool_calls":[call]}}).to_string()),
            ("application/json", available.to_string()),
        ]
    };
    replies.extend(["confirmed", "confirmed again"].map(|content| {
        (
            "application/json",
            json!({"done":true,"done_reason":"stop","message":{"content":content}}).to_string(),
        )
    }));
    let (url, requests) = http_fixture(
        "proxy",
        "api/chat",
        "authorization",
        "Bearer fixture-key",
        replies,
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_migrations(MIGRATIONS)
            .with_config(|base, env| {
                let mut config = support::config(base, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                ai["conversations"]["generate_title"] = false.into();
                config.insert("ai".into(), ai);
                config.insert(
                    "database".into(),
                    json!({
                        "default":"sqlite",
                        "connections":{"sqlite":{"driver":"sqlite","database":":memory:"}},
                        "migrations":{"table":"migrations"},
                    }),
                );
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/ollama", || async {
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let catalog = Catalog {
                        declared: Arc::new(Lookup(AtomicUsize::new(0))),
                        replacement: tool.clone(),
                        resolutions: AtomicUsize::new(0),
                    };
                    let owner = ConversationParticipant::new("Customer", "account-a");
                    let session = catalog.for_participant(owner.clone());
                    let id = if STREAM {
                        let first = session.stream("Check demo.").await.unwrap();
                        let mut events = first
                            .response
                            .then(|completed| {
                                assert_eq!(completed.response.text, "available");
                                assert_eq!(
                                    completed.response.tool_results[0].result_id.as_deref(),
                                    Some("call_fixture")
                                );
                            })
                            .into_stream();
                        let mut completed = false;
                        while let Some(event) = events.next().await {
                            completed |=
                                matches!(event.unwrap().data, StreamEventData::StreamEnd { .. });
                        }
                        assert!(completed);
                        first.conversation_id
                    } else {
                        let first = session.prompt("Check demo.").await.unwrap();
                        assert_eq!(
                            first.response.tool_results[0].result_id.as_deref(),
                            Some("call_fixture")
                        );
                        assert_eq!(first.response.text, "available");
                        first.conversation_id
                    };
                    let next = catalog
                        .r#continue(&id, owner.clone())
                        .prompt("Confirm stock.")
                        .await
                        .unwrap();
                    assert_eq!(next.response.text, "confirmed");
                    let other_model = catalog
                        .r#continue(&id, owner)
                        .prompt_with(
                            "Confirm with another model.",
                            PromptOptions {
                                model: Some("other-model"),
                                ..PromptOptions::default()
                            },
                        )
                        .await
                        .unwrap();
                    assert_eq!(other_model.response.text, "confirmed again");
                    assert_eq!(tool.0.load(Ordering::Relaxed), 1);
                    assert_eq!(catalog.declared.0.load(Ordering::Relaxed), 0);
                    assert_eq!(catalog.resolutions.load(Ordering::Relaxed), 3);
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=ollama\nOLLAMA_URL={url}\nOLLAMA_API_KEY=fixture-key\nOLLAMA_MODEL=fixture\n"
        ),
    )?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    assert_eq!(app.get("/ollama").await?.status(), StatusCode::OK);
    let requests = requests.await?;
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[0]["stream"], STREAM);
    assert_eq!(requests[1]["stream"], STREAM);
    assert_eq!(requests[2]["stream"], false);
    assert_eq!(
        requests[1]["messages"][1]["tool_calls"],
        json!([{
            "function":{"name":"lookup","arguments":{"sku":"demo"}}
        }])
    );
    let assistant = &requests[1]["messages"][1];
    let result = &requests[1]["messages"][2];
    assert_eq!(assistant["thinking"], "Check stock first.");
    assert_eq!(result["tool_name"], "lookup");
    assert_eq!(
        serde_json::from_str::<Value>(result["content"].as_str().unwrap())?,
        json!({"sku":"demo","quantity":4})
    );
    assert_eq!(requests[2]["messages"][1], *assistant);
    assert_eq!(requests[2]["messages"][2], *result);
    assert_eq!(requests[3]["model"], "other-model");
    assert!(requests[3]["messages"][1].get("thinking").is_none());
    assert_eq!(
        requests[3]["messages"][1]["tool_calls"],
        assistant["tool_calls"]
    );
    assert_eq!(requests[3]["messages"][2], *result);
    Ok(())
}

#[tokio::test]
async fn ollama_truncated_stream_never_executes_tools() -> TestResult {
    verify_ollama_interrupted_stream("").await
}

#[tokio::test]
async fn ollama_stream_error_stops_before_a_late_success_and_never_executes_tools() -> TestResult {
    verify_ollama_interrupted_stream(
        "\n{\"error\":\"private upstream detail\"}\n{\"done\":true,\"done_reason\":\"stop\"}\n",
    )
    .await
}

async fn verify_ollama_interrupted_stream(tail: &str) -> TestResult {
    let (url, requests) = http_fixture(
        "proxy",
        "api/chat",
        "authorization",
        "Bearer fixture-key",
        vec![(
            "application/x-ndjson",
            json!({"done":false,"message":{"content":"checking","tool_calls":[{
                "id":"call_fixture","function":{"name":"lookup","arguments":{"sku":"demo"}}
            }]}})
            .to_string()
                + tail,
        )],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/ollama-truncated", || async {
                    use futures_util::StreamExt;
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let replacement = tool.clone();
                    let agent = agent("").with_tool_resolver(move |declared| {
                        assert!(declared.is_empty());
                        vec![replacement.clone()]
                    });
                    assert!(serde_json::to_value(&agent).is_err());
                    let mut events = agent.stream("Check demo.").await.unwrap().into_stream();
                    assert!(matches!(
                        events.next().await,
                        Some(Ok(event)) if matches!(event.data, StreamEventData::StreamStart { .. })
                    ));
                    let mut saw_text = false;
                    loop {
                        match events.next().await {
                            Some(Ok(event)) => match event.data {
                                StreamEventData::TextStart { .. } => {}
                                StreamEventData::TextDelta { delta, .. } => {
                                    assert_eq!(delta, "checking");
                                    saw_text = true;
                                }
                                other => panic!("unexpected event: {other:?}"),
                            },
                            Some(Err(AiError::InvalidResponse)) => break,
                            other => panic!("unexpected stream item: {other:?}"),
                        }
                    }
                    assert!(saw_text);
                    assert!(events.next().await.is_none());
                    assert_eq!(tool.0.load(Ordering::Relaxed), 0);
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=ollama\nOLLAMA_URL={url}\nOLLAMA_API_KEY=fixture-key\nOLLAMA_MODEL=fixture\n"
        ),
    )?;
    assert_eq!(app.get("/ollama-truncated").await?.status(), StatusCode::OK);
    let requests = requests.await?;
    assert_eq!(requests[0]["stream"], true);
    assert_eq!(requests[0]["tools"][0]["function"]["name"], "lookup");
    Ok(())
}

#[tokio::test]
async fn mistral_stream_separates_nested_reasoning_from_answer_text() -> TestResult {
    let frames = [
        json!({"choices":[{"delta":{"content":[
            {"type":"thinking","thinking":[{"type":"text","text":"inspect"}]},
            {"type":"text","text":"available"}
        ]}}]}),
        json!({"choices":[{"delta":{},"finish_reason":"model_length"}],
            "usage":{"prompt_tokens":4,"completion_tokens":2}}),
    ];
    let mut body: String = frames
        .iter()
        .map(|frame| format!("data: {frame}\n\n"))
        .collect();
    body.push_str("data: [DONE]\n\n");
    let (url, requests) = http_fixture(
        "proxy",
        "chat/completions",
        "authorization",
        "Bearer fixture-key",
        vec![("text/event-stream", body)],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/mistral", || async {
                    Ok::<_, HttpError>(agent("").stream("Check demo.").await.unwrap().to_response())
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=mistral\nMISTRAL_URL={url}\nMISTRAL_API_KEY=fixture-key\nMISTRAL_MODEL=fixture\n"
        ),
    )?;
    let response = app.get("/mistral").await?;
    assert_eq!(response.status(), StatusCode::OK);
    let events: Vec<Value> = std::str::from_utf8(response.streamed_content())?
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .take_while(|data| *data != "[DONE]")
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    for (kind, expected) in [("reasoning_delta", "inspect"), ("text_delta", "available")] {
        let deltas: Vec<_> = events
            .iter()
            .filter(|event| event["type"] == kind)
            .filter_map(|event| event["delta"].as_str())
            .collect();
        assert_eq!(deltas, [expected]);
    }
    assert_eq!(events.last().unwrap()["reason"], "length");
    let requests = requests.await?;
    assert_eq!(requests[0]["stream"], true);
    assert!(requests[0].get("stream_options").is_none());
    Ok(())
}

async fn http_fixture(
    version: &'static str,
    path: &'static str,
    auth_header: &'static str,
    auth_value: &'static str,
    replies: Vec<(&'static str, String)>,
) -> (String, JoinHandle<Vec<Value>>) {
    let replies = replies
        .into_iter()
        .map(|(content_type, payload)| (200, content_type, payload))
        .collect();
    http_fixture_with_status(version, path, auth_header, auth_value, replies).await
}

async fn http_fixture_with_status(
    version: &'static str,
    path: &'static str,
    auth_header: &'static str,
    auth_value: &'static str,
    replies: Vec<(u16, &'static str, String)>,
) -> (String, JoinHandle<Vec<Value>>) {
    http_fixture_sequence(
        version,
        auth_header,
        auth_value,
        replies
            .into_iter()
            .map(|(status, content_type, payload)| (path, status, content_type, payload))
            .collect(),
    )
    .await
}

async fn http_fixture_sequence(
    version: &'static str,
    auth_header: &'static str,
    auth_value: &'static str,
    replies: Vec<(&'static str, u16, &'static str, String)>,
) -> (String, JoinHandle<Vec<Value>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/{}", listener.local_addr().unwrap(), version);
    let server = tokio::spawn(async move {
        let mut requests = Vec::new();
        for (path, status, content_type, payload) in replies {
            let (socket, _) = timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            assert_eq!(line.trim_end(), format!("POST /{version}/{path} HTTP/1.1"));
            let mut size = 0;
            let mut authorized = false;
            let mut usage_context = serde_json::Map::new();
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
                if key.eq_ignore_ascii_case(auth_header) {
                    authorized = value.trim() == auth_value;
                }
                for name in [
                    openrust_ai::INVOCATION_HEADER,
                    openrust_ai::MODEL_TURN_HEADER,
                    openrust_ai::PARENT_INVOCATION_HEADER,
                    openrust_ai::PARENT_MODEL_TURN_HEADER,
                    openrust_ai::PARENT_TOOL_INVOCATION_HEADER,
                ] {
                    if key.eq_ignore_ascii_case(name) {
                        usage_context.insert(name.into(), value.trim().into());
                    }
                }
            }
            assert!(authorized);
            let mut body = vec![0; size];
            socket.read_exact(&mut body).await.unwrap();
            let mut request: Value = serde_json::from_slice(&body).unwrap();
            if !usage_context.is_empty() {
                request["fixture_usage_context"] = usage_context.into();
            }
            requests.push(request);
            let header = format!(
                "HTTP/1.1 {status} Fixture\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            socket.get_mut().write_all(header.as_bytes()).await.unwrap();
            socket
                .get_mut()
                .write_all(payload.as_bytes())
                .await
                .unwrap();
        }
        requests
    });
    (url, server)
}

struct ChatCatalog(Arc<Lookup>);

impl Agent for ChatCatalog {
    fn instructions(&self) -> &str {
        ""
    }

    fn tools(&self) -> Vec<Arc<dyn Tool>> {
        vec![self.0.clone()]
    }
}

impl RemembersConversations for ChatCatalog {}

#[tokio::test]
async fn sdk_tools_roundtrip_through_chat_and_responses() -> TestResult {
    let arguments = json!({"sku":"demo"}).to_string();
    let call = json!({
        "model":"chat-fixture","choices":[{"message":{"content":null,"reasoning_content":"private fixture round","tool_calls":[
            {"id":"call_fixture","type":"function","function":{"name":"lookup","arguments":arguments}}
        ]}}],"usage":{"prompt_tokens":5,"completion_tokens":1}
    });
    let (chat, chat_calls) = fixture("chat/completions", vec![
        call.clone(),
        json!({"choices":[{"message":{"content":"four remaining","reasoning_content":"Read the quantity from the result."}}],"usage":{"prompt_tokens":6,"completion_tokens":2}}),
        json!({"choices":[{"message":{"content":"confirmed","reasoning_content":"The quantity has not changed."}}]}),
        json!({"choices":[{"message":{"content":"still confirmed"}}]}),
        call,
    ]).await;
    let (responses, response_calls) = fixture("responses", vec![
        json!({"status":"completed","output":[
            {"type":"message","content":[{"type":"output_text","text":"Checking",
                "annotations":[{"type":"url_citation","url":"https://example.test/first"}]}]},
            {"type":"function_call","call_id":"call_fixture","name":"lookup","arguments":arguments}
        ],"usage":{"input_tokens":5,"output_tokens":1}}),
        json!({"status":"completed","output":[{"type":"message","content":[{"type":"output_text",
            "text":"four remaining","annotations":[{"type":"url_citation","url":"https://example.test/final"}]}]}],
            "usage":{"input_tokens":6,"output_tokens":2}}),
    ]).await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_migrations(MIGRATIONS)
            .with_config(|base, env| {
                let mut config = support::config(base, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                ai["conversations"]["generate_title"] = false.into();
                config.insert("ai".into(), ai);
                config.insert(
                    "database".into(),
                    json!({
                        "default":"sqlite",
                        "connections":{"sqlite":{"driver":"sqlite","database":":memory:"}},
                        "migrations":{"table":"migrations"},
                    }),
                );
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/chat", || async {
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let catalog = ChatCatalog(tool.clone());
                    let owner = ConversationParticipant::new("Customer", "account-a");
                    let first = catalog
                        .for_participant(owner.clone())
                        .prompt("Check demo.")
                        .await
                        .unwrap();
                    assert_eq!(first.response.text, "four remaining");
                    assert_eq!(first.response.tool_results.len(), 1);
                    let next = catalog
                        .r#continue(&first.conversation_id, owner.clone())
                        .prompt("Confirm demo.")
                        .await
                        .unwrap();
                    assert_eq!(next.response.text, "confirmed");
                    let last = catalog
                        .r#continue(&first.conversation_id, owner)
                        .prompt("Confirm again.")
                        .await
                        .unwrap();
                    assert_eq!(last.response.text, "still confirmed");
                    assert_eq!(tool.0.load(Ordering::Relaxed), 1);
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Route::get("/responses", || async {
                    check_tools("openai").await;
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Route::get("/step-limit", || async {
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let response = agent("")
                        .with_tools(vec![tool.clone()])
                        .with_max_steps(1)
                        .prompt("Check demo.")
                        .await
                        .unwrap();
                    assert_eq!(tool.0.load(Ordering::Relaxed), 0);
                    assert!(response.tool_results[0].failed);
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=deepseek\nDEEPSEEK_URL={chat}\nDEEPSEEK_MODEL=chat-fixture\nDEEPSEEK_API_KEY=fixture-key\nOPENAI_URL={responses}\nOPENAI_API_KEY=fixture-key\nOPENAI_MODEL=response-fixture\n"
        ),
    )?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    assert_eq!(app.get("/chat").await?.status(), StatusCode::OK);
    assert_eq!(app.get("/responses").await?.status(), StatusCode::OK);
    assert_eq!(app.get("/step-limit").await?.status(), StatusCode::OK);

    let chat = chat_calls.await?;
    assert_eq!(
        chat[0]["tools"][0]["function"]["parameters"]["required"],
        json!(["sku"])
    );
    assert_eq!(
        chat[1]["messages"][1]["tool_calls"][0]["id"],
        "call_fixture"
    );
    assert!(chat[0]["messages"][0].get("reasoning_content").is_none());
    assert_eq!(
        chat[1]["messages"][1]["reasoning_content"],
        "private fixture round"
    );
    let result = &chat[1]["messages"][2];
    assert_eq!(result["tool_call_id"], "call_fixture");
    assert_eq!(
        serde_json::from_str::<Value>(result["content"].as_str().unwrap())?["quantity"],
        4
    );
    for key in ["role", "tool_calls", "reasoning_content"] {
        assert_eq!(chat[2]["messages"][1][key], chat[1]["messages"][1][key]);
    }
    assert_eq!(chat[2]["messages"][2], *result);
    assert_eq!(
        chat[2]["messages"][3]["reasoning_content"],
        "Read the quantity from the result."
    );
    assert_eq!(chat[3]["messages"][3], chat[2]["messages"][3]);
    assert_eq!(
        chat[3]["messages"][5]["reasoning_content"],
        "The quantity has not changed."
    );
    let responses = response_calls.await?;
    assert!(
        chat.iter()
            .chain(&responses)
            .all(|request| request.get("fixture_usage_context").is_none())
    );
    assert_eq!(responses[0]["tools"][0]["name"], "lookup");
    assert!(!responses[1]["input"].to_string().contains("annotations"));
    assert_eq!(responses[1]["input"][1]["content"], "Checking");
    assert_eq!(responses[1]["input"][2]["call_id"], "call_fixture");
    assert_eq!(responses[1]["input"][3]["type"], "function_call_output");
    assert_eq!(responses[1]["input"][3]["call_id"], "call_fixture");
    Ok(())
}

#[tokio::test]
async fn groq_builtin_tools_are_model_scoped_and_coexist_with_local_functions() -> TestResult {
    let completed = json!({"model":"openai/gpt-oss-120b","usage":{"prompt_tokens":12,"completion_tokens":3},
    "choices":[{"index":0,"finish_reason":"stop",
    "message":{"role":"assistant","content":"four remaining","executed_tools":[
        {"index":0,"type":"browser_search","arguments":"{}","browser_results":[
            {"url":"https://example.com/docs","title":"Docs"},
            {"url":"file:///private","title":"Invalid"}
        ],"search_results":{"results":[{"url":"https://example.com/docs","title":"Duplicate"}]}},
        {"index":1,"type":"code_interpreter","arguments":"{}","code_results":[{"text":"4"}]}
    ]}}]});
    let local_call = json!({"model":"openai/gpt-oss-120b","usage":{"prompt_tokens":5,"completion_tokens":2},
    "choices":[{"index":0,"finish_reason":"tool_calls",
        "message":{"role":"assistant","content":null,"tool_calls":[{"id":"call_fixture","type":"function",
            "function":{"name":"lookup","arguments":"{\"sku\":\"demo\"}"}}]}}]});
    let (url, requests) = fixture(
        "chat/completions",
        vec![completed.clone(), local_call, completed],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/groq-builtins", || async {
                    let builtin = || {
                        agent("").with_provider_options(
                            "groq",
                            ProviderTool::options([
                                ProviderTool::WebSearch {
                                    allowed_domains: Vec::new(),
                                },
                                ProviderTool::CodeExecution,
                            ]),
                        )
                    };
                    let bad_model = builtin()
                        .prompt_with(
                            "check",
                            PromptOptions {
                                model: Some("llama-3.3-70b-versatile"),
                                ..PromptOptions::default()
                            },
                        )
                        .await;
                    assert!(matches!(bad_model, Err(AiError::EndpointNotSupported)));
                    let domains = agent("")
                        .with_provider_options(
                            "groq",
                            ProviderTool::options([ProviderTool::WebSearch {
                                allowed_domains: vec!["example.com".into()],
                            }]),
                        )
                        .prompt("check")
                        .await;
                    assert!(matches!(domains, Err(AiError::InvalidProviderOptions)));
                    let response = builtin().prompt("check").await.unwrap();
                    assert_eq!(response.text, "four remaining");
                    assert_eq!(response.citations.len(), 1);
                    assert_eq!(response.citations[0].url, "https://example.com/docs");
                    assert_eq!(response.citations[0].title.as_deref(), Some("Docs"));
                    assert_eq!(response.usage.prompt_tokens, Some(12));
                    assert_eq!(response.usage.completion_tokens, Some(3));
                    assert_eq!(response.usage.server_tool_calls, None);
                    assert_eq!(response.usage.cost_in_usd_ticks, None);
                    let results = &response.steps[0].provider_tool_results;
                    assert_eq!(results.len(), 2);
                    assert_eq!(results[0].index, 0);
                    assert_eq!(results[0].kind, "browser_search");
                    assert_eq!(results[1].index, 1);
                    assert_eq!(results[1].kind, "code_interpreter");
                    assert_eq!(results[1].code_results.as_ref().unwrap()[0]["text"], "4");
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let mixed = builtin()
                        .with_tools(vec![tool.clone()])
                        .prompt("check")
                        .await
                        .unwrap();
                    assert_eq!(mixed.text, "four remaining");
                    assert!(mixed.steps[0].provider_tool_results.is_empty());
                    assert_eq!(mixed.steps[1].provider_tool_results, *results);
                    assert_eq!(mixed.usage.prompt_tokens, Some(17));
                    assert_eq!(mixed.usage.completion_tokens, Some(5));
                    assert_eq!(mixed.usage.server_tool_calls, None);
                    assert_eq!(mixed.usage.cost_in_usd_ticks, None);
                    assert_eq!(tool.0.load(Ordering::Relaxed), 1);
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=groq\nGROQ_URL={url}\nGROQ_MODEL=openai/gpt-oss-120b\nGROQ_API_KEY=fixture-key\n"
        ),
    )?;
    app.get("/groq-builtins").await?.assert_ok();
    let requests = requests.await?;
    let builtins = json!([{"type":"browser_search"},{"type":"code_interpreter"}]);
    assert_eq!(requests[0]["tools"], builtins);
    for request in &requests[1..] {
        assert_eq!(
            &request["tools"].as_array().unwrap()[..2],
            builtins.as_array().unwrap()
        );
        assert_eq!(request["tools"][2]["function"]["name"], "lookup");
    }
    assert_eq!(
        requests[2]["messages"].as_array().unwrap().last().unwrap()["tool_call_id"],
        "call_fixture"
    );
    Ok(())
}

#[tokio::test]
async fn groq_builtin_stream_keeps_server_executions_out_of_local_tool_events() -> TestResult {
    use futures_util::StreamExt;

    let frames = [
        json!({"choices":[{"index":0,"delta":{"executed_tools":[
            {"index":0,"type":"browser_search","arguments":"{}",
                "browser_results":[{"url":"https://example.com/docs","title":"Docs"}]},
            {"index":1,"type":"code_interpreter","arguments":"{}",
                "code_results":[{"text":"4"}]}
        ]}}]}),
        json!({"choices":[{"index":0,"delta":{"content":"four"},"finish_reason":"stop"}],
            "x_groq":{"usage":{"prompt_tokens":12,"completion_tokens":3}}}),
    ];
    let successful = frames
        .iter()
        .map(|frame| format!("data: {frame}\n\n"))
        .collect::<String>()
        + "data: [DONE]\n\n";
    let failure = format!(
        "data: {}\n\ndata: {}\n\nevent: error\ndata: {}\n\n",
        frames[0],
        json!({"choices":[{"index":0,"delta":{"content":"partial"}}]}),
        json!({"error":{"message":"private tool failure","code":498}})
    );
    let (url, requests) = http_fixture(
        "openai/v1",
        "chat/completions",
        "authorization",
        "Bearer fixture-key",
        vec![
            ("text/event-stream", successful),
            ("text/event-stream", failure),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/groq-builtin-stream", || async {
                    let agent = agent("").with_provider_options(
                        "groq",
                        ProviderTool::options([
                            ProviderTool::WebSearch {
                                allowed_domains: Vec::new(),
                            },
                            ProviderTool::CodeExecution,
                        ]),
                    );
                    for succeeds in [true, false] {
                        let stream = agent.stream("check").await;
                        let mut events = match stream {
                            Ok(stream) => stream.into_stream(),
                            Err(error) => {
                                assert!(!succeeds);
                                assert_eq!(error, AiError::ProviderOverloaded(498));
                                assert!(!error.to_string().contains("private tool failure"));
                                continue;
                            }
                        };
                        let mut text = String::new();
                        let mut completed = false;
                        let mut failed = false;
                        let mut citations = Vec::new();
                        let mut provider_results = Vec::new();
                        while let Some(event) = events.next().await {
                            match event {
                                Ok(event) => match event.data {
                                    StreamEventData::TextDelta { delta, .. } => {
                                        text.push_str(&delta)
                                    }
                                    StreamEventData::Citation { citation, .. } => {
                                        citations.push(citation.url)
                                    }
                                    StreamEventData::ProviderToolResult { result } => {
                                        provider_results.push(result)
                                    }
                                    StreamEventData::StreamEnd { reason, usage } => {
                                        assert_eq!(reason, "stop");
                                        assert_eq!(usage.prompt_tokens, Some(12));
                                        assert_eq!(usage.completion_tokens, Some(3));
                                        assert_eq!(usage.server_tool_calls, None);
                                        assert_eq!(usage.cost_in_usd_ticks, None);
                                        completed = true;
                                    }
                                    StreamEventData::ToolCall { .. }
                                    | StreamEventData::ToolResult { .. } => {
                                        panic!("供应商已执行的工具不可进入本地工具事件")
                                    }
                                    _ => {}
                                },
                                Err(error) => {
                                    assert_eq!(error, AiError::ProviderOverloaded(498));
                                    assert!(!error.to_string().contains("private tool failure"));
                                    failed = true;
                                }
                            }
                        }
                        assert_eq!(completed, succeeds);
                        assert_eq!(failed, !succeeds);
                        if succeeds {
                            assert_eq!(provider_results.len(), 2);
                            assert_eq!(provider_results[0].index, 0);
                            assert_eq!(provider_results[0].kind, "browser_search");
                            assert_eq!(provider_results[1].index, 1);
                            assert_eq!(provider_results[1].kind, "code_interpreter");
                            assert_eq!(
                                provider_results[0].browser_results.as_ref().unwrap()[0]["title"],
                                "Docs"
                            );
                            assert_eq!(
                                provider_results[1].code_results.as_ref().unwrap()[0]["text"],
                                "4"
                            );
                        } else {
                            assert!(provider_results.is_empty());
                        }
                        assert_eq!(text, if succeeds { "four" } else { "partial" });
                        assert_eq!(
                            citations,
                            if succeeds {
                                vec!["https://example.com/docs"]
                            } else {
                                vec![]
                            }
                        );
                    }
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=groq\nGROQ_URL={url}\nGROQ_MODEL=openai/gpt-oss-20b\nGROQ_API_KEY=fixture-key\n",
        ),
    )?;
    app.get("/groq-builtin-stream").await?.assert_ok();
    let requests = requests.await?;
    assert_eq!(requests.len(), 2);
    for request in requests {
        assert_eq!(request["stream"], true);
        assert_eq!(
            request["tools"],
            json!([{"type":"browser_search"},{"type":"code_interpreter"}])
        );
    }
    Ok(())
}

#[tokio::test]
async fn parent_stream_delivers_child_activity_before_tool_result() -> TestResult {
    use futures_util::StreamExt;
    use openrust_ai::{AgentTool, ChildAgentActivity};

    struct Child;
    impl Agent for Child {
        fn instructions(&self) -> &str {
            "独立处理子任务"
        }
    }
    impl openrust_ai::HasStructuredOutput for Child {
        fn schema(&self, schema: JsonSchemaTypeFactory) -> ObjectType {
            schema.object([("answer", schema.string().required(true).into())])
        }
    }

    struct CancelledChild(Arc<AtomicUsize>);
    impl Agent for CancelledChild {
        fn instructions(&self) -> &str {
            "等待取消"
        }

        fn stream<'a>(
            &'a self,
            _: &'a str,
        ) -> HttpFuture<'a, AiResult<openrust_ai::StreamableAgentResponse>> {
            struct Pending<'a>(&'a AtomicUsize);
            impl Drop for Pending<'_> {
                fn drop(&mut self) {
                    self.0.store(2, Ordering::SeqCst);
                }
            }
            Box::pin(async move {
                self.0.store(1, Ordering::SeqCst);
                let _pending = Pending(&self.0);
                std::future::pending().await
            })
        }
    }

    let frames = |delta: Value, reason| {
        format!(
            "data: {}\n\ndata: [DONE]\n\n",
            json!({"choices":[{"delta":delta,"finish_reason":reason}]})
        )
    };
    let delegate = frames(
        json!({"tool_calls":[{"index":0,"id":"child-call","type":"function",
        "function":{"name":"Child","arguments":"{\"task\":\"check\"}"}}]}),
        "tool_calls",
    );
    let (url, requests) = http_fixture(
        "v1",
        "chat/completions",
        "authorization",
        "Bearer fixture-key",
        vec![
            ("text/event-stream", delegate.clone()),
            (
                "text/event-stream",
                frames(json!({"content":"child answer"}), "stop"),
            ),
            (
                "text/event-stream",
                frames(json!({"content":"parent answer"}), "stop"),
            ),
            ("text/event-stream", delegate.clone()),
            (
                "text/event-stream",
                "data: {\"error\":{\"message\":\"private failure\"}}\n\n".into(),
            ),
            (
                "text/event-stream",
                frames(json!({"content":"parent recovered"}), "stop"),
            ),
            ("text/event-stream", delegate),
            (
                "text/event-stream",
                frames(json!({"content":"{\"answer\":\"four\"}"}), "stop"),
            ),
            (
                "text/event-stream",
                frames(json!({"content":"parent structured"}), "stop"),
            ),
            (
                "text/event-stream",
                frames(
                    json!({"tool_calls":[{"index":0,"id":"cancel-call","type":"function",
                "function":{"name":"CancelledChild","arguments":"{\"task\":\"wait\"}"}}]}),
                    "tool_calls",
                ),
            ),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|base, env| {
                let mut config = support::config(base, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                ai["providers"]["deepseek"]["forward_usage_context"] = true.into();
                config.insert("ai".into(), ai);
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/child-stream", || async {
                    for (success, structured) in [(true, false), (false, false), (true, true)] {
                        let child = AgentTool::new(Child);
                        let child = if structured {
                            child.with_structured_output()
                        } else {
                            child
                        };
                        let answer = if structured {
                            r#"{"answer":"four"}"#
                        } else {
                            "child answer"
                        };
                        let mut stream = agent("")
                            .with_tools(vec![Arc::new(child)])
                            .stream("delegate")
                            .await
                            .unwrap()
                            .into_stream();
                        let mut order = Vec::new();
                        while let Some(event) = stream.next().await {
                            let event = event.unwrap();
                            match event.data {
                                StreamEventData::ToolCall { .. } => order.push("call"),
                                StreamEventData::ChildAgent {
                                    tool_call_id,
                                    activity,
                                } => {
                                    assert_eq!(tool_call_id, "child-call");
                                    match activity {
                                        ChildAgentActivity::Event { event: child } => {
                                            assert_ne!(child.invocation_id, event.invocation_id);
                                            if let StreamEventData::TextDelta { delta, .. } =
                                                child.data
                                            {
                                                assert_eq!(delta, answer);
                                                order.push("delta");
                                            }
                                        }
                                        ChildAgentActivity::Finished => order.push("finished"),
                                        ChildAgentActivity::Failed => order.push("failed"),
                                    }
                                }
                                StreamEventData::ToolResult { result } => {
                                    assert_eq!(result.failed, !success);
                                    if success {
                                        assert_eq!(result.text(), answer);
                                    }
                                    order.push("result");
                                }
                                _ => {}
                            }
                        }
                        assert_eq!(
                            order,
                            if success {
                                vec!["call", "delta", "finished", "result"]
                            } else {
                                vec!["call", "failed", "result"]
                            }
                        );
                    }
                    let state = Arc::new(AtomicUsize::new(0));
                    let mut stream = agent("")
                        .with_tools(vec![Arc::new(AgentTool::new(CancelledChild(
                            state.clone(),
                        )))])
                        .stream("delegate")
                        .await
                        .unwrap()
                        .into_stream();
                    loop {
                        let event = stream.next().await.unwrap().unwrap();
                        if matches!(event.data, StreamEventData::ToolCall { .. }) {
                            break;
                        }
                    }
                    assert!(
                        timeout(Duration::from_millis(50), stream.next())
                            .await
                            .is_err()
                    );
                    assert_eq!(state.load(Ordering::SeqCst), 1);
                    drop(stream);
                    assert_eq!(state.load(Ordering::SeqCst), 2);
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=deepseek\nDEEPSEEK_URL={url}\nDEEPSEEK_MODEL=fixture\nDEEPSEEK_API_KEY=fixture-key\n"
        ),
    )?;
    app.get("/child-stream").await?.assert_ok();
    let requests = requests.await?;
    assert_eq!(requests.len(), 10);
    for requests in requests[..9].as_chunks::<3>().0.iter() {
        use openrust_ai::{
            INVOCATION_HEADER, MODEL_TURN_HEADER, PARENT_INVOCATION_HEADER,
            PARENT_MODEL_TURN_HEADER, PARENT_TOOL_INVOCATION_HEADER,
        };
        let parent = &requests[0]["fixture_usage_context"];
        let child = &requests[1]["fixture_usage_context"];
        let resumed = &requests[2]["fixture_usage_context"];
        assert_eq!(parent[MODEL_TURN_HEADER], "0");
        assert_eq!(child[MODEL_TURN_HEADER], "0");
        assert_eq!(child[PARENT_INVOCATION_HEADER], parent[INVOCATION_HEADER]);
        assert_eq!(child[PARENT_MODEL_TURN_HEADER], parent[MODEL_TURN_HEADER]);
        assert_ne!(child[INVOCATION_HEADER], parent[INVOCATION_HEADER]);
        assert!(openrust::support::Str::is_ulid(
            child[PARENT_TOOL_INVOCATION_HEADER].as_str().unwrap()
        ));
        assert_eq!(resumed[INVOCATION_HEADER], parent[INVOCATION_HEADER]);
        assert_eq!(resumed[MODEL_TURN_HEADER], "1");
        assert!(resumed.get(PARENT_INVOCATION_HEADER).is_none());
    }
    assert_eq!(requests[7]["response_format"]["type"], "json_schema");
    assert_eq!(
        requests[8]["messages"].as_array().unwrap().last().unwrap()["content"],
        r#"{"answer":"four"}"#
    );
    assert_eq!(
        requests[2]["messages"].as_array().unwrap().last().unwrap()["content"],
        "child answer"
    );
    assert_eq!(
        requests[5]["messages"].as_array().unwrap().last().unwrap()["tool_call_id"],
        "child-call"
    );
    Ok(())
}

#[tokio::test]
async fn anthropic_reports_web_search_results_and_usage() -> TestResult {
    use futures_util::StreamExt;

    let search = json!({"type":"web_search_tool_result","tool_use_id":"srvtoolu_fixture",
        "content":[{"type":"web_search_result","url":"https://example.com/docs",
            "title":"Docs","encrypted_content":"private-fixture"}]});
    let answer = json!({"type":"text","text":"Answer","citations":[
        {"type":"web_search_result_location","url":"https://example.com/docs","title":"Docs"}]});
    let frames = [
        json!({"type":"message_start","message":{"model":"fixture","usage":{"input_tokens":8}}}),
        json!({"type":"content_block_start","index":0,"content_block":search}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"content_block_start","index":1,"content_block":answer}),
        json!({"type":"content_block_stop","index":1}),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{
            "output_tokens":2,"server_tool_use":{"web_search_requests":2}}}),
        json!({"type":"message_stop"}),
    ];
    let response = json!({"model":"fixture","stop_reason":"end_turn","content":[search,answer],
        "usage":{"input_tokens":8,"output_tokens":2,"server_tool_use":{"web_search_requests":2}}});
    let mixed = [
        frames[0].clone(),
        json!({"type":"content_block_start","index":0,"content_block":{
            "type":"server_tool_use","id":"srvtoolu_fixture","name":"web_search","input":{}}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"query\":"}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"\"docs\"}"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"content_block_start","index":1,"content_block":search}),
        json!({"type":"content_block_stop","index":1}),
        json!({"type":"content_block_start","index":2,"content_block":{
            "type":"tool_use","id":"call_fixture","name":"lookup","input":{"sku":"demo"}}}),
        json!({"type":"content_block_stop","index":2}),
        json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},
            "usage":{"output_tokens":2,"server_tool_use":{"web_search_requests":1}}}),
        frames[6].clone(),
    ];
    let final_frames = [
        frames[0].clone(),
        frames[3].clone(),
        frames[4].clone(),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},
            "usage":{"output_tokens":2,"server_tool_use":{"web_search_requests":0}}}),
        frames[6].clone(),
    ];
    let encode = |frames: &[Value]| {
        frames
            .iter()
            .map(|frame| format!("data: {frame}\n\n"))
            .collect()
    };
    let mut final_frames = final_frames;
    final_frames[1]["index"] = 0.into();
    final_frames[2]["index"] = 0.into();
    let (url, requests) = http_fixture(
        "v1",
        "messages",
        "x-api-key",
        "fixture-key",
        vec![
            ("application/json", response.to_string()),
            ("text/event-stream", encode(&frames)),
            ("text/event-stream", encode(&mixed)),
            ("text/event-stream", encode(&final_frames)),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/claude-search-result", || async {
                    let agent = agent("").with_provider_options(
                        "anthropic",
                        ProviderTool::options([ProviderTool::WebSearch {
                            allowed_domains: vec!["example.com".into()],
                        }]),
                    );
                    let response = agent.prompt("check").await.unwrap();
                    let result = &response.steps[0].provider_tool_results[0];
                    assert_eq!(result.id.as_deref(), Some("srvtoolu_fixture"));
                    assert_eq!(
                        result.browser_results.as_ref().unwrap()[0]["url"],
                        response.citations[0].url
                    );
                    assert!(
                        !serde_json::to_string(result)
                            .unwrap()
                            .contains("private-fixture")
                    );
                    assert_eq!(response.usage.server_tool_calls, Some(2));
                    assert_eq!(response.usage.cost_in_usd_ticks, None);
                    let mut stream = agent.stream("check").await.unwrap().into_stream();
                    let mut seen = false;
                    let mut ended = false;
                    while let Some(event) = stream.next().await {
                        match event.unwrap().data {
                            StreamEventData::ProviderToolResult { result: streamed } => {
                                assert_eq!(&streamed, result);
                                seen = true;
                            }
                            StreamEventData::StreamEnd { usage, .. } => {
                                assert!(seen);
                                assert_eq!(usage.server_tool_calls, Some(2));
                                ended = true;
                            }
                            _ => {}
                        }
                    }
                    assert!(ended);
                    let lookup = Arc::new(Lookup(AtomicUsize::new(0)));
                    let mut mixed = agent
                        .with_tools(vec![lookup.clone()])
                        .stream("check")
                        .await
                        .unwrap()
                        .into_stream();
                    let mut order = Vec::new();
                    let mut calls = Vec::new();
                    while let Some(event) = mixed.next().await {
                        match event.unwrap().data {
                            StreamEventData::ProviderToolResult { result } => {
                                assert_eq!(result.id.as_deref(), Some("srvtoolu_fixture"));
                                order.push("search");
                            }
                            StreamEventData::ToolCall { call } => {
                                assert_eq!(call.id, "call_fixture");
                                order.push("call");
                            }
                            StreamEventData::ToolResult { result } => {
                                assert_eq!(result.id, "call_fixture");
                                order.push("result");
                            }
                            StreamEventData::StreamEnd { usage, .. } => {
                                calls.push(usage.server_tool_calls)
                            }
                            _ => {}
                        }
                    }
                    assert_eq!(order, ["search", "call", "result"]);
                    assert_eq!(calls, [Some(1), Some(0)]);
                    assert_eq!(lookup.0.load(Ordering::Relaxed), 1);
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=anthropic\nANTHROPIC_URL={url}\nANTHROPIC_MODEL=fixture\nANTHROPIC_API_KEY=fixture-key\n",
        ),
    )?;
    app.get("/claude-search-result").await?.assert_ok();
    let requests = requests.await?;
    assert_eq!(requests.len(), 4);
    for request in &requests[..2] {
        assert_eq!(
            request["tools"],
            json!([{
                "type":"web_search_20250305","name":"web_search","allowed_domains":["example.com"]
            }])
        );
    }
    assert_eq!(requests[2]["tools"], requests[3]["tools"]);
    assert_eq!(
        requests[3]["messages"][1]["content"][0]["input"],
        json!({"query":"docs"})
    );
    assert_eq!(requests[3]["messages"][1]["content"][1], search);
    assert_eq!(
        requests[3]["messages"][2]["content"][0]["tool_use_id"],
        "call_fixture"
    );
    Ok(())
}

#[tokio::test]
async fn xai_provider_tools_coexist_with_local_functions_and_replay() -> TestResult {
    use futures_util::StreamExt;

    let native =
        json!({"type":"file_search_call","id":"fs_fixture","status":"completed","results":null});
    let reasoning = json!({"type":"reasoning","id":"rs_fixture","encrypted_content":"fixture",
        "status":"completed","summary":[]});
    let function = json!({"type":"function_call","call_id":"call_fixture","name":"lookup",
        "arguments":json!({"sku":"demo"}).to_string()});
    let final_output = json!({"status":"completed","output":[
        {"type":"web_search_call","id":"ws_fixture","status":"completed",
            "action":{"sources":[{"url":"https://example.com/docs","type":"url"}]},
            "encrypted_content":"private-replay-fixture"},
        {"type":"code_interpreter_call","id":"ci_fixture","status":"completed",
            "outputs":[{"type":"logs","logs":"4"}]},
        {"type":"message","content":[{"type":"output_text","text":"four remaining",
            "annotations":[{"type":"url_citation","url":"https://example.com/docs"}]}]}
    ],"usage":{"input_tokens":10,"output_tokens":7,"num_server_side_tools_used":2,"cost_in_usd_ticks":67890,
        "server_side_tool_usage_details":{"document_search_calls":0,"x_search_calls":1,
            "x_posts_fetched":5,"x_users_fetched":-1}}});
    let frames = [
        json!({"type":"response.output_text.delta","delta":"four remaining"}),
        json!({"type":"response.completed","response":final_output}),
    ];
    let incomplete = [
        json!({"type":"response.output_text.delta","delta":"partial"}),
        json!({"type":"response.incomplete","response":{
            "status":"incomplete","incomplete_details":{"reason":"max_output_tokens"},
            "output":[{"type":"function_call","call_id":"partial_call","name":"lookup",
                "arguments":"{\"sku\":\"demo\"}"},
                {"type":"web_search_call","id":"pending_search","status":"in_progress"},
                {"type":"web_search_call","id":"completed_search","status":"completed",
                    "action":{"sources":[{"type":"url","url":"https://example.com/fixture"}]}}],
            "usage":{"input_tokens":10,"output_tokens":4,"num_server_side_tools_used":1,
                "cost_in_usd_ticks":32100,"server_side_tool_usage_details":{
                    "document_search_calls":1,"x_search_calls":0,"x_posts_fetched":0}}
        }}),
    ];
    let citation = json!({"type":"url_citation","url":"https://example.com/fixture",
        "title":"Fixture","start_index":0,"end_index":4});
    let mut terminal_text = incomplete[1].clone();
    terminal_text["response"]["output"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type":"message","id":"msg_terminal","content":[
            {"type":"output_text","text":"terminal text","annotations":[citation]}
        ]}));
    let second_citation = json!({"type":"url_citation","url":"https://example.com/fixture",
        "title":"Fixture","start_index":4,"end_index":7});
    let mut annotated = incomplete[1].clone();
    annotated["response"]["output"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "type":"message","id":"msg_fixture","content":[{"type":"output_text","text":"partial",
                "annotations":[citation,second_citation]}]
        }));
    let annotated = [
        json!({"type":"response.output_text.delta","item_id":"msg_fixture","content_index":0,"delta":"partial"}),
        json!({"type":"response.output_text.annotation.added","item_id":"msg_fixture","content_index":0,"annotation":citation}),
        annotated,
    ];
    let replies = [
            json!({"status":"completed","output":[reasoning,native,function],
                "usage":{"input_tokens":10,"output_tokens":3,"total_tokens":17,"cost_in_usd_ticks":12345,
                    "num_server_side_tools_used":3,
                    "server_side_tool_usage_details":{"document_search_calls":2,"x_posts_fetched":3,"x_users_fetched":1},
                    "output_tokens_details":{"reasoning_tokens":4}}}),
            json!({"status":"completed","output":[{"type":"message","content":[
                {"type":"output_text","text":"four remaining"}
            ]}],"usage":{"input_tokens":10,"output_tokens":7,"total_tokens":17,"cost_in_usd_ticks":67890,
                    "num_server_side_tools_used":0,
                    "server_side_tool_usage_details":{"document_search_calls":0,"x_posts_fetched":2},
                "output_tokens_details":{"reasoning_tokens":4}}}),
            final_output,
        ].into_iter().map(|response| ("application/json", response.to_string()))
        .chain([frames.as_slice(), annotated.as_slice(), annotated.as_slice(), &incomplete[1..],
            std::slice::from_ref(&terminal_text), std::slice::from_ref(&terminal_text)].into_iter().map(|frames| (
            "text/event-stream",
            frames.iter().map(|frame| format!("data: {frame}\n\n")).collect(),
        )))
        .collect();
    let (url, requests) = http_fixture(
        "openai/v1",
        "responses",
        "authorization",
        "Bearer fixture-key",
        replies,
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/xai", || async {
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let response = agent("")
                        .with_provider_options(
                            "xai",
                            ProviderTool::options([ProviderTool::FileSearch {
                                vector_store_ids: vec!["collection-example".into()],
                                max_num_results: Some(10),
                            }]),
                        )
                        .with_tools(vec![tool.clone()])
                        .prompt("Check demo.")
                        .await
                        .unwrap();
                    assert_eq!(response.text, "four remaining");
                    assert_eq!(response.usage.prompt_tokens, Some(20));
                    assert_eq!(response.usage.completion_tokens, Some(14));
                    assert_eq!(response.usage.reasoning_tokens, Some(8));
                    assert_eq!(response.usage.total_tokens(), Some(34));
                    assert_eq!(response.usage.cost_in_usd_ticks, Some(80235));
                    assert_eq!(response.usage.server_tool_calls, Some(3));
                    assert_eq!(response.usage.xai_search_usage, Some(openrust_ai::XaiSearchUsage {
                        document_search_calls: Some(2), x_posts_fetched: Some(5),
                        ..Default::default()
                    }));
                    assert_eq!(response.steps[0].usage.xai_search_usage.as_ref().unwrap().x_users_fetched, Some(1));
                    assert_eq!(response.steps[0].usage.server_tool_calls, Some(3));
                    assert_eq!(response.steps[0].usage.cost_in_usd_ticks, Some(12345));
                    assert_eq!(
                        response.steps[0].provider_tool_results[0].id.as_deref(),
                        Some("fs_fixture")
                    );
                    assert_eq!(response.steps[1].usage.server_tool_calls, Some(0));
                    assert_eq!(response.steps[1].usage.cost_in_usd_ticks, Some(67890));
                    let earlier = &response.steps[0].usage;
                    let combined = response.steps[1].usage.clone().combine(earlier);
                    assert_eq!(combined, response.usage);
                    assert_eq!(tool.0.load(Ordering::Relaxed), 1);
                    let plain = agent("").prompt("check").await.unwrap();
                    let search = plain.usage.xai_search_usage.as_ref().unwrap();
                    assert_eq!(search.document_search_calls, Some(0));
                    assert_eq!(search.x_search_calls, Some(1));
                    assert_eq!(search.x_posts_fetched, Some(5));
                    assert_eq!(search.x_users_fetched, None);
                    let results = &plain.steps[0].provider_tool_results;
                    assert_eq!(results.len(), 2);
                    assert_eq!(
                        results[0].browser_results.as_ref().unwrap()[0]["url"],
                        plain.citations[0].url
                    );
                    assert_eq!(results[1].code_results.as_ref().unwrap()[0]["logs"], "4");
                    assert!(
                        !serde_json::to_string(&plain.steps[0])
                            .unwrap()
                            .contains("private-replay-fixture")
                    );
                    let mut stream = agent("").stream("check").await.unwrap().into_stream();
                    let mut streamed = Vec::new();
                    let mut ended = false;
                    while let Some(event) = stream.next().await {
                        match event.unwrap().data {
                            StreamEventData::ProviderToolResult { result } => streamed.push(result),
                            StreamEventData::StreamEnd { usage, .. } => {
                                assert_eq!(usage.server_tool_calls, Some(2));
                                assert_eq!(usage.xai_search_usage.as_ref(), Some(search));
                                assert_eq!(usage.cost_in_usd_ticks, Some(67890));
                                ended = true;
                            }
                            _ => {}
                        }
                    }
                    assert!(ended);
                    assert_eq!(&streamed, results);
                    for (tools, expected_text) in [
                        (Vec::new(), "partial"),
                        (vec![tool.clone() as Arc<dyn Tool>], "partial"),
                        (vec![tool.clone() as Arc<dyn Tool>], ""),
                        (Vec::new(), "terminal text"),
                        (vec![tool.clone() as Arc<dyn Tool>], "terminal text"),
                    ] {
                        let mut agent = agent("").with_tools(tools);
                        if expected_text.is_empty() {
                            agent = agent.with_tool_choice(openrust_ai::ToolChoice::Required);
                        }
                        let mut truncated = agent.stream("truncate").await.unwrap().into_stream();
                        let mut partial = String::new();
                        let mut ends = 0;
                        let mut results = 0;
                        let mut text_id = None;
                        let mut citation_spans = Vec::new();
                        while let Some(event) = truncated.next().await {
                            match event.unwrap().data {
                                StreamEventData::TextDelta { message_id, delta } => {
                                    text_id = Some(message_id);
                                    partial.push_str(&delta);
                                }
                                StreamEventData::Citation { message_id, citation } => {
                                    assert_eq!(Some(&message_id), text_id.as_ref());
                                    assert_eq!(citation.url, "https://example.com/fixture");
                                    citation_spans.push((citation.start_index, citation.end_index));
                                }
                                StreamEventData::ToolCall { .. } | StreamEventData::ToolResult { .. } =>
                                    panic!("截断的调用不能执行"),
                                StreamEventData::ProviderToolResult { result } => {
                                    assert_eq!(ends, 0);
                                    assert_eq!(result.index, 2);
                                    assert_eq!(result.kind, "web_search_call");
                                    assert_eq!(result.id.as_deref(), Some("completed_search"));
                                    assert_eq!(result.status.as_deref(), Some("completed"));
                                    assert_eq!(result.browser_results, Some(vec![
                                        json!({"type":"url","url":"https://example.com/fixture"})
                                    ]));
                                    results += 1;
                                }
                                StreamEventData::StreamEnd { reason, usage, .. } => {
                                    assert_eq!(reason, "max_output_tokens");
                                    assert_eq!(usage.completion_tokens, Some(4));
                                    assert_eq!(usage.server_tool_calls, Some(1));
                                    assert_eq!(usage.cost_in_usd_ticks, Some(32100));
                                    assert_eq!(usage.xai_search_usage, Some(openrust_ai::XaiSearchUsage {
                                        document_search_calls: Some(1),
                                        x_search_calls: Some(0),
                                        x_posts_fetched: Some(0),
                                        x_users_fetched: None,
                                    }));
                                    ends += 1;
                                }
                                _ => {}
                            }
                        }
                        assert_eq!(partial, expected_text);
                        assert_eq!(citation_spans.as_slice(), match expected_text {
                            "partial" => &[(Some(0), Some(4)), (Some(4), Some(7))][..],
                            "terminal text" => &[(Some(0), Some(4))],
                            _ => &[],
                        });
                        assert_eq!(results, 1);
                        assert_eq!(ends, 1);
                    }
                    assert_eq!(tool.0.load(Ordering::Relaxed), 1);
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=xai\nXAI_URL={url}\nXAI_MODEL=grok-fixture\nXAI_API_KEY=fixture-key\n"
        ),
    )?;
    assert_eq!(app.get("/xai").await?.status(), StatusCode::OK);
    let requests = requests.await?;
    assert_eq!(requests[0]["tools"], requests[1]["tools"]);
    assert_eq!(
        requests[0]["tools"][0],
        json!({
            "type":"file_search","vector_store_ids":["collection-example"],"max_num_results":10,
        })
    );
    assert_eq!(requests[0]["tools"][1]["name"], "lookup");
    assert_eq!(
        &requests[1]["input"].as_array().unwrap()[1..4],
        &[reasoning, native, function]
    );
    assert_eq!(requests[1]["input"][4]["type"], "function_call_output");
    assert_eq!(requests[1]["input"][4]["call_id"], "call_fixture");
    assert_eq!(requests[requests.len() - 3]["tool_choice"], "required");
    Ok(())
}

#[tokio::test]
async fn xai_responses_classifies_failures_before_and_after_text() -> TestResult {
    use futures_util::StreamExt;

    let failed = |error: Value| json!({"type":"response.failed","response":{"error":error}});
    let rate_limit = failed(json!({"type":"too_many_requests","message":"private xAI detail"}));
    let sse = |frames: &[Value]| {
        (
            "text/event-stream",
            frames
                .iter()
                .map(|frame| format!("data: {frame}\n\n"))
                .collect(),
        )
    };
    let failures = [
        (
            json!({"code":"insufficient_quota"}),
            AiError::ProviderInsufficientCredits(429),
        ),
        (
            json!({"code":"invalid_api_key"}),
            AiError::ProviderAuthenticationFailed,
        ),
        (
            json!({"type":"invalid_request"}),
            AiError::ProviderStatus(400),
        ),
        (json!({"code":503}), AiError::ProviderOverloaded(503)),
    ];
    let visible = json!({"type":"response.output_text.delta","delta":"visible"});
    let mut replies = vec![sse(std::slice::from_ref(&rate_limit)), sse(&[rate_limit])];
    let bare = ("text/event-stream", "event: error\ndata: {\"code\":\"rate_limit_exceeded\",\"message\":\"private xAI detail\"}\n\n".to_owned());
    replies.extend([bare.clone(), bare]);
    for (error, _) in &failures {
        let mut error = error.clone();
        error["message"] = "private xAI detail".into();
        let response = sse(&[visible.clone(), failed(error)]);
        replies.extend([response.clone(), response]);
    }
    let conflict = sse(&[
        visible,
        json!({"type":"response.completed","response":{
            "status":"completed","error":{"code":"invalid_api_key","message":"private xAI detail"},
            "output":[{"type":"function_call","call_id":"call_fixture","name":"lookup","arguments":"{\"sku\":\"demo\"}"}]
        }}),
    ]);
    replies.extend([conflict.clone(), conflict]);
    replies.push((
        "application/json",
        json!({
            "status":"failed","error":{"type":"invalid_request","message":"private xAI detail"}
        })
        .to_string(),
    ));
    let (url, requests) = http_fixture(
        "openai/v1",
        "responses",
        "authorization",
        "Bearer fixture-key",
        replies,
    )
    .await;
    let backup = ("text/event-stream", "data: {\"choices\":[{\"delta\":{\"content\":\"backup\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".into());
    let (backup_url, backup_requests) = http_fixture(
        "v1",
        "chat/completions",
        "authorization",
        "Bearer fixture-key",
        vec![backup; 4],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/xai-errors", || async {
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    for with_tools in [false, true, false, true] {
                        let mut prompt = agent("").with_providers([
                            ProviderTarget::new("xai"),
                            ProviderTarget::new("deepseek"),
                        ]);
                        if with_tools {
                            prompt = prompt.with_tools(vec![tool.clone()]);
                        }
                        let mut events = prompt.stream("recover").await.unwrap().into_stream();
                        let mut text = String::new();
                        while let Some(event) = events.next().await {
                            if let StreamEventData::TextDelta { delta, .. } = event.unwrap().data {
                                text.push_str(&delta);
                            }
                        }
                        assert_eq!(text, "backup");
                    }
                    for expected in [
                        AiError::ProviderInsufficientCredits(429),
                        AiError::ProviderAuthenticationFailed,
                        AiError::ProviderStatus(400),
                        AiError::ProviderOverloaded(503),
                        AiError::ProviderAuthenticationFailed,
                    ] {
                        for with_tools in [false, true] {
                            let mut prompt = agent("").with_providers([
                                ProviderTarget::new("xai"),
                                ProviderTarget::new("deepseek"),
                            ]);
                            if with_tools {
                                prompt = prompt.with_tools(vec![tool.clone()]);
                            }
                            let mut events = prompt.stream("fail").await.unwrap().into_stream();
                            let mut text = String::new();
                            let error = loop {
                                match events.next().await.unwrap() {
                                    Ok(event) => match event.data {
                                        StreamEventData::TextDelta { delta, .. } => {
                                            text.push_str(&delta)
                                        }
                                        StreamEventData::StreamEnd { .. } => {
                                            panic!("错误流不可成功终止")
                                        }
                                        _ => {}
                                    },
                                    Err(error) => break error,
                                }
                            };
                            assert_eq!(text, "visible");
                            assert_eq!(error, expected);
                            assert!(!error.to_string().contains("private xAI detail"));
                            assert!(events.next().await.is_none());
                        }
                    }
                    assert_eq!(tool.0.load(Ordering::Relaxed), 0);
                    let error = agent("").prompt("buffered").await.unwrap_err();
                    assert_eq!(error, AiError::ProviderStatus(400));
                    assert!(!error.to_string().contains("private xAI detail"));
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=xai\nXAI_URL={url}\nXAI_MODEL=grok-fixture\nXAI_API_KEY=fixture-key\nDEEPSEEK_URL={backup_url}\nDEEPSEEK_MODEL=fixture\nDEEPSEEK_API_KEY=fixture-key\n"
        ),
    )?;
    app.get("/xai-errors").await?.assert_ok();
    assert_eq!(requests.await?.len(), 15);
    assert_eq!(backup_requests.await?.len(), 4);
    Ok(())
}

#[tokio::test]
async fn xai_replays_completed_reasoning_from_conversation_history() -> TestResult {
    use futures_util::StreamExt;

    struct Catalog;
    impl Agent for Catalog {
        fn instructions(&self) -> &str {
            ""
        }
    }
    impl RemembersConversations for Catalog {}

    let output = |token, text, call_id, name| {
        json!([
            {"type":"reasoning","id":token,"encrypted_content":token,"summary":[]},
            {"type":"custom_tool_call","id":format!("ctc_{text}"),"call_id":call_id,
                "name":name,"input":"fixture input","status":"completed"},
            {"type":"message","role":"assistant","content":[{"type":"output_text","text":text}]}
        ])
    };
    let mut first = output("encrypted-buffered", "buffered", "as_fixture", "pdf_search");
    first.as_array_mut().unwrap().insert(
        2,
        json!({
            "type":"custom_tool_call","id":"ctc_buffered_x","call_id":"xs_buffered",
            "name":"x_keyword_search","input":"fixture input","status":"completed"
        }),
    );
    let second = output(
        "encrypted-streamed",
        "streamed",
        "xs_fixture",
        "x_keyword_search",
    );
    let plain = json!({"status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":"done"}]}]}).to_string();
    let stream = [
        json!({"type":"response.output_text.delta","delta":"streamed"}),
        json!({"type":"response.completed","response":{"status":"completed","output":second}}),
    ]
    .iter()
    .map(|frame| format!("data: {frame}\n\n"))
    .collect();
    let (url, requests) = http_fixture(
        "openai/v1",
        "responses",
        "authorization",
        "Bearer fixture-key",
        vec![
            (
                "application/json",
                json!({"status":"completed","output":first}).to_string(),
            ),
            ("text/event-stream", stream),
            ("application/json", plain.clone()),
            ("application/json", plain.clone()),
            ("application/json", plain),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder.with_migrations(MIGRATIONS)
            .with_providers(openrust_ai::package_providers())
            .with_config(|base, env| {
                let mut config = support::config(base, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                ai["conversations"]["generate_title"] = false.into();
                ai["providers"]["xai"]["store"] = false.into();
                ai["providers"]["other-xai"] = ai["providers"]["xai"].clone();
                config.insert("ai".into(), ai);
                config.insert("database".into(), json!({
                    "default":"sqlite","connections":{"sqlite":{"driver":"sqlite","database":":memory:"}},
                    "migrations":{"table":"migrations"},
                }));
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/xai-history", || async {
                    let owner = ConversationParticipant::new("Customer", "account-a");
                    let first = Catalog.for_participant(owner.clone()).prompt("first").await.unwrap();
                    assert_eq!(first.response.text, "buffered");
                    let results = &first.response.steps[0].provider_tool_results;
                    assert_eq!(results.len(), 2);
                    assert_eq!(results[0].kind, "attachment_search_call");
                    let result = &results[1];
                    assert_eq!(result.kind, "x_search_call");
                    assert_eq!(result.id.as_deref(), Some("xs_buffered"));
                    assert_eq!(result.status.as_deref(), Some("completed"));
                    assert_eq!(result.index, 2);
                    assert!(result.search_results.is_none());
                    assert!(first.response.steps[0].tool_calls.is_empty());
                    assert_eq!(first.response.usage.server_tool_calls, None);
                    let streamed = Catalog.r#continue(&first.conversation_id, owner.clone())
                        .stream("second").await.unwrap();
                    let mut events = streamed.response.into_stream();
                    let mut completed = false;
                    let mut x_searches = 0;
                    while let Some(event) = events.next().await {
                        match event.unwrap().data {
                            StreamEventData::ProviderToolResult { result } => {
                                assert_eq!(result.kind, "x_search_call");
                                assert_eq!(result.id.as_deref(), Some("xs_fixture"));
                                assert_eq!(result.status.as_deref(), Some("completed"));
                                assert_eq!(result.index, 1);
                                assert!(result.search_results.is_none());
                                x_searches += 1;
                            }
                            StreamEventData::StreamEnd { usage, .. } => {
                                assert_eq!(usage.server_tool_calls, None);
                                completed = true;
                            }
                            _ => {}
                        }
                    }
                    assert!(completed);
                    assert_eq!(x_searches, 1);
                    Catalog.r#continue(&first.conversation_id, owner.clone()).prompt("third").await.unwrap();
                    Catalog.r#continue(&first.conversation_id, owner.clone()).prompt_with("other model", PromptOptions {
                        provider: Some("xai"), model: Some("grok-other"), ..Default::default()
                    }).await.unwrap();
                    Catalog.r#continue(&first.conversation_id, owner).prompt_with("other connection", PromptOptions {
                        provider: Some("other-xai"), ..Default::default()
                    }).await.unwrap();
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=xai\nXAI_URL={url}\nXAI_MODEL=grok-fixture\nXAI_API_KEY=fixture-key\n"
        ),
    )?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.get("/xai-history").await?.assert_ok();
    let requests = requests.await?;
    for request in &requests {
        assert_eq!(request["store"], false);
        assert_eq!(request["include"], json!(["reasoning.encrypted_content"]));
    }
    assert_eq!(
        &requests[1]["input"].as_array().unwrap()[1..5],
        first.as_array().unwrap()
    );
    let resumed = requests[2]["input"].as_array().unwrap();
    assert_eq!(&resumed[1..5], first.as_array().unwrap());
    assert_eq!(&resumed[6..9], second.as_array().unwrap());
    assert!(
        resumed
            .iter()
            .all(|item| item["type"] != "custom_tool_call_output")
    );
    assert_eq!(requests[3]["model"], "grok-other");
    assert_eq!(requests[4]["model"], "grok-fixture");
    for request in &requests[3..] {
        let input = request["input"].as_array().unwrap();
        assert!(input.iter().all(|item| !matches!(
            item["type"].as_str(),
            Some("reasoning" | "custom_tool_call")
        )));
        assert_eq!(input[1]["content"], "buffered");
        assert_eq!(input[3]["content"], "streamed");
    }
    Ok(())
}

#[tokio::test]
async fn anthropic_replays_signed_search_blocks_from_conversation_history() -> TestResult {
    use futures_util::StreamExt;

    struct Catalog;
    impl Agent for Catalog {
        fn instructions(&self) -> &str {
            ""
        }
    }
    impl RemembersConversations for Catalog {}

    let signed = json!([
        {"type":"thinking","thinking":"fixture","signature":"opaque-signature"},
        {"type":"server_tool_use","id":"search_fixture","name":"web_search","input":{"query":"fixture"}},
        {"type":"web_search_tool_result","tool_use_id":"search_fixture","content":[
            {"type":"web_search_result","url":"https://example.test","title":"Source","encrypted_content":"opaque-search"}
        ]},
        {"type":"text","text":"grounded"}
    ]);
    let plain = json!({"stop_reason":"end_turn","content":[{"type":"text","text":"done"}]});
    let frames = [
        json!({"type":"message_start","message":{"content":[],"usage":{"input_tokens":4}}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"fixture stream"}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"opaque-"}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"stream"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"content_block_start","index":1,"content_block":{"type":"redacted_thinking","data":"opaque-redacted"}}),
        json!({"type":"content_block_stop","index":1}),
        json!({"type":"content_block_start","index":2,"content_block":{"type":"text","text":""}}),
        json!({"type":"content_block_delta","index":2,"delta":{"type":"text_delta","text":"streamed"}}),
        json!({"type":"content_block_stop","index":2}),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":2}}),
        json!({"type":"message_stop"}),
    ];
    let (url, requests) = http_fixture(
        "v1",
        "messages",
        "x-api-key",
        "fixture-key",
        vec![
            (
                "application/json",
                json!({"stop_reason":"end_turn","content":signed}).to_string(),
            ),
            (
                "text/event-stream",
                frames
                    .iter()
                    .map(|frame| format!("data: {frame}\n\n"))
                    .collect(),
            ),
            ("application/json", plain.to_string()),
            ("application/json", plain.to_string()),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder.with_migrations(MIGRATIONS)
            .with_providers(openrust_ai::package_providers())
            .with_config(|base, env| {
                let mut config = support::config(base, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                ai["conversations"]["generate_title"] = false.into();
                ai["providers"]["other-anthropic"] = ai["providers"]["anthropic"].clone();
                config.insert("ai".into(), ai);
                config.insert("database".into(), json!({
                    "default":"sqlite","connections":{"sqlite":{"driver":"sqlite","database":":memory:"}},
                    "migrations":{"table":"migrations"},
                }));
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/anthropic-history", || async {
                    let owner = ConversationParticipant::new("Customer", "account-a");
                    let response = Catalog.for_participant(owner.clone()).prompt("first").await.unwrap();
                    assert_eq!(response.response.text, "grounded");
                    let streamed = Catalog.r#continue(&response.conversation_id, owner.clone()).stream("second").await.unwrap();
                    let mut events = streamed.response.into_stream();
                    let mut completed = false;
                    while let Some(event) = events.next().await {
                        completed |= matches!(event.unwrap().data, StreamEventData::StreamEnd { .. });
                    }
                    assert!(completed);
                    Catalog.r#continue(&response.conversation_id, owner.clone()).prompt("third").await.unwrap();
                    Catalog.r#continue(&response.conversation_id, owner).prompt_with("fourth", PromptOptions {
                        provider: Some("other-anthropic"), ..Default::default()
                    }).await.unwrap();
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=anthropic\nANTHROPIC_URL={url}\nANTHROPIC_MODEL=claude-fixture\nANTHROPIC_API_KEY=fixture-key\n"
        ),
    )?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.get("/anthropic-history").await?.assert_ok();
    let requests = requests.await?;
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[1]["messages"][1]["content"], signed);
    assert_eq!(
        requests[2]["messages"][3]["content"],
        json!([
            {"type":"thinking","thinking":"fixture stream","signature":"opaque-stream"},
            {"type":"redacted_thinking","data":"opaque-redacted"},
            {"type":"text","text":"streamed"}
        ])
    );
    let switched = requests[3]["messages"].to_string();
    assert!(switched.contains("grounded"));
    assert!(switched.contains("streamed"));
    assert!(!switched.contains("opaque-"));
    Ok(())
}

async fn check_tools(provider: &str) {
    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
    let response = agent("")
        .with_tools(vec![tool.clone()])
        .prompt_with(
            "Check demo.",
            PromptOptions {
                provider: Some(provider),
                ..PromptOptions::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(tool.0.load(Ordering::Relaxed), 1);
    assert_eq!(response.text, "four remaining");
    assert_eq!(response.tool_calls[0].id, response.tool_results[0].id);
    assert_eq!(
        response.tool_results[0].arguments,
        response.tool_calls[0].arguments
    );
    assert!(!response.tool_results[0].failed);
    assert_eq!(response.usage.prompt_tokens, Some(11));
    assert_eq!(response.usage.completion_tokens, Some(3));
    assert_eq!(response.steps.len(), 2);
    let [first, last] = response.steps.as_slice() else {
        unreachable!()
    };
    assert_eq!(first.finish_reason, FinishReason::ToolCalls);
    assert_eq!(first.usage.prompt_tokens, Some(5));
    assert_eq!(last.usage.prompt_tokens, Some(6));
    assert_eq!(first.tool_calls, response.tool_calls);
    assert_eq!(first.tool_results, response.tool_results);
    assert!(last.tool_results.is_empty());
    let citation = match provider {
        "openai" => Some("https://example.test/final"),
        "anthropic" => Some("https://example.test/anthropic"),
        "gemini" => Some("https://example.test/gemini"),
        _ => None,
    };
    if let Some(url) = citation {
        assert_eq!(response.meta().citations.len(), 1);
        assert_eq!(response.meta().citations[0].url, url);
    }
}

#[tokio::test]
async fn cohere_compatibility_preset_supports_chat_and_streaming() -> TestResult {
    let answer = json!({"model":"command-fixture","choices":[{"message":{"content":"ready"},"finish_reason":"stop"}],
        "usage":{"prompt_tokens":5,"completion_tokens":1}});
    let event = json!({"model":"command-fixture","choices":[{"delta":{"content":"ready"},"finish_reason":"stop"}]});
    let (url, requests) = http_fixture(
        "compatibility/v1",
        "chat/completions",
        "authorization",
        "Bearer fixture-key",
        vec![
            ("application/json", answer.to_string()),
            (
                "text/event-stream",
                format!("data: {event}\n\ndata: [DONE]\n\n"),
            ),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/cohere", || async {
                    let prompt = agent("Reply briefly.");
                    let result = prompt.prompt("Fixture").await.unwrap();
                    assert_eq!(result.text, "ready");
                    assert_eq!(result.usage.prompt_tokens, Some(5));
                    prompt.stream("Fixture").await.unwrap().to_response()
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=cohere-chat\nCOHERE_CHAT_URL={url}\nCOHERE_CHAT_MODEL=command-fixture\nCOHERE_API_KEY=fixture-key\n"
        ),
    )?;
    let response = app.get("/cohere").await?;
    response.assert_ok();
    let stream = std::str::from_utf8(response.streamed_content())?;
    assert!(stream.contains("ready"));
    assert!(stream.contains("stream_end"));
    let requests = requests.await?;
    assert_eq!(requests.len(), 2);
    for request in &requests {
        assert_eq!(request["model"], "command-fixture");
        assert_eq!(request["messages"][1]["content"], "Fixture");
        assert!(request.get("stream_options").is_none());
    }
    assert_eq!(requests[1]["stream"], true);
    Ok(())
}

#[tokio::test]
async fn openrouter_chat_rejects_failed_http_success_bodies() -> TestResult {
    let top_level = json!({"error":{"code":401,"message":"private upstream detail"}});
    let partial = json!({
        "model":"fixture",
        "choices":[{
            "message":{"content":"partial","tool_calls":[{
                "id":"call_partial","type":"function",
                "function":{"name":"lookup","arguments":"{}"}
            }]},
            "finish_reason":"error",
            "error":{"code":400,"message":"private upstream detail"}
        }]
    });
    let mut unclassified = partial.clone();
    unclassified["choices"][0]["error"] = Value::Null;
    let invalid_key =
        json!({"error":{"code":"invalid_api_key","message":"private upstream detail"}});
    let replies = [top_level, partial, unclassified, invalid_key]
        .into_iter()
        .flat_map(|body| {
            let reply = ("application/json", body.to_string());
            [reply.clone(), reply]
        })
        .collect();
    let (url, requests) = http_fixture(
        "v1",
        "chat/completions",
        "authorization",
        "Bearer fixture-key",
        replies,
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/openrouter-body-error", || async {
                    for expected in [
                        AiError::ProviderAuthenticationFailed,
                        AiError::ProviderStatus(400),
                        AiError::InvalidResponse,
                        AiError::ProviderAuthenticationFailed,
                    ] {
                        for with_tools in [false, true] {
                            let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                            let mut prompt = agent("").with_providers([
                                ProviderTarget::new("openrouter"),
                                ProviderTarget::new("unconfigured"),
                            ]);
                            if with_tools {
                                prompt = prompt.with_tools(vec![tool.clone()]);
                            }
                            let error = prompt.prompt("Fixture").await.unwrap_err();
                            assert_eq!(error, expected);
                            assert!(!error.to_string().contains("private upstream detail"));
                            assert_eq!(tool.0.load(Ordering::Relaxed), 0);
                        }
                    }
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!("OPENROUTER_URL={url}\nOPENROUTER_MODEL=fixture\nOPENROUTER_API_KEY=fixture-key\n"),
    )?;
    app.get("/openrouter-body-error").await?.assert_ok();
    let requests = requests.await?;
    assert_eq!(requests.len(), 8);
    for (index, request) in requests.iter().enumerate() {
        assert_eq!(request.get("tools").is_some(), index % 2 == 1);
    }
    Ok(())
}

#[tokio::test]
async fn chat_error_event_with_done_payload_cannot_commit_a_pending_tool() -> TestResult {
    use futures_util::StreamExt;

    let delta = json!({"model":"fixture","choices":[{"index":0,"delta":{"content":"partial",
        "tool_calls":[{"index":0,"id":"call_fixture","type":"function",
            "function":{"name":"lookup","arguments":"{\"sku\":\"demo\"}"}}]}}]});
    let end = json!({"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]});
    let body = format!("data: {delta}\n\ndata: {end}\n\nevent: error\ndata: [DONE]\n\n");
    let (url, requests) = http_fixture(
        "v1",
        "chat/completions",
        "authorization",
        "Bearer fixture-key",
        vec![("text/event-stream", body)],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/invalid-done", || async {
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let mut events = agent("")
                        .with_tools(vec![tool.clone()])
                        .stream("Fixture")
                        .await
                        .unwrap()
                        .into_stream();
                    let mut text = String::new();
                    loop {
                        match events.next().await {
                            Some(Ok(event)) => match event.data {
                                StreamEventData::TextDelta { delta, .. } => text.push_str(&delta),
                                StreamEventData::StreamStart { .. }
                                | StreamEventData::TextStart { .. } => {}
                                other => panic!("意外的流事件 {other:?}"),
                            },
                            Some(Err(AiError::InvalidResponse)) => break,
                            other => panic!("未收到预期错误 {other:?}"),
                        }
                    }
                    assert_eq!(text, "partial");
                    assert!(events.next().await.is_none());
                    assert_eq!(tool.0.load(Ordering::Relaxed), 0);
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=openrouter\nOPENROUTER_URL={url}\nOPENROUTER_MODEL=fixture\nOPENROUTER_API_KEY=fixture-key\n"
        ),
    )?;
    app.get("/invalid-done").await?.assert_ok();
    assert_eq!(requests.await?[0]["tools"][0]["function"]["name"], "lookup");
    Ok(())
}

#[tokio::test]
async fn openrouter_chat_stream_classifies_errors_after_visible_output() -> TestResult {
    use futures_util::StreamExt;

    fn cases() -> [(Value, AiError); 10] {
        [
            (json!(429), AiError::ProviderRateLimited),
            (json!(503), AiError::ProviderOverloaded(503)),
            (json!(402), AiError::ProviderInsufficientCredits(402)),
            (json!(401), AiError::ProviderAuthenticationFailed),
            (json!(400), AiError::ProviderStatus(400)),
            (json!("rate_limit_exceeded"), AiError::ProviderRateLimited),
            (
                json!("insufficient_quota"),
                AiError::ProviderInsufficientCredits(429),
            ),
            (
                json!("invalid_api_key"),
                AiError::ProviderAuthenticationFailed,
            ),
            (json!("invalid_request_error"), AiError::ProviderStatus(400)),
            (json!("unknown_fixture_error"), AiError::InvalidResponse),
        ]
    }
    let replies = cases()
        .iter()
        .flat_map(|(code, _)| {
            let output =
                json!({"model":"fixture","choices":[{"index":0,"delta":{"content":"partial"}}]});
            let error = json!({"code":code,"message":"private upstream detail"});
            let choice = json!({"index":0,"delta":{"content":""},"finish_reason":"error"});
            let top = json!({"model":"fixture","error":error,"choices":[choice]});
            let nested = json!({"model":"fixture","choices":[{"index":0,"delta":{"content":""},
                "finish_reason":"error","error":error}]});
            [("", top), ("", nested), ("event: error\n", error)]
                .into_iter()
                .flat_map(move |(event, failure)| {
                    let body =
                        format!("data: {output}\n\n{event}data: {failure}\n\ndata: [DONE]\n\n");
                    [
                        ("text/event-stream", body.clone()),
                        ("text/event-stream", body),
                    ]
                })
        })
        .collect();
    let (url, server) = http_fixture(
        "v1",
        "chat/completions",
        "authorization",
        "Bearer fixture-key",
        replies,
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/openrouter-stream-error", || async {
                    for (_, expected) in cases() {
                        for with_tools in [false, true].into_iter().cycle().take(6) {
                            let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                            let mut prompt = agent("").with_providers([
                                ProviderTarget::new("openrouter"),
                                ProviderTarget::new("unconfigured"),
                            ]);
                            if with_tools {
                                prompt = prompt.with_tools(vec![tool.clone()]);
                            }
                            let mut events = prompt.stream("Fixture").await.unwrap().into_stream();
                            let mut output = String::new();
                            let error = loop {
                                match events.next().await.expect("应收到流式错误") {
                                    Ok(event) => {
                                        if let StreamEventData::TextDelta { delta, .. } = event.data
                                        {
                                            output.push_str(&delta);
                                        }
                                    }
                                    Err(error) => break error,
                                }
                            };
                            assert_eq!(output, "partial");
                            assert_eq!(error, expected);
                            assert!(!error.to_string().contains("private upstream detail"));
                            assert!(events.next().await.is_none());
                            assert_eq!(tool.0.load(Ordering::Relaxed), 0);
                        }
                    }
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!("OPENROUTER_URL={url}\nOPENROUTER_MODEL=fixture\nOPENROUTER_API_KEY=fixture-key\n"),
    )?;
    app.get("/openrouter-stream-error").await?.assert_ok();
    let requests = server.await?;
    assert_eq!(requests.len(), cases().len() * 6);
    for (index, request) in requests.iter().enumerate() {
        assert_eq!(request["stream"], true);
        assert_eq!(request.get("tools").is_some(), index % 2 == 1);
    }
    Ok(())
}

#[tokio::test]
async fn anthropic_stream_classifies_errors_after_visible_output() -> TestResult {
    use futures_util::StreamExt;

    let start = concat!(
        "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"content\":[],\"model\":\"fixture\"}}\n\n",
        "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"partial\"}}\n\n",
    );
    const CASES: [(&str, Option<&str>, AiError); 11] = [
        ("overloaded_error", None, AiError::ProviderOverloaded(529)),
        (
            "billing_error",
            None,
            AiError::ProviderInsufficientCredits(402),
        ),
        ("permission_error", None, AiError::ProviderStatus(403)),
        ("not_found_error", None, AiError::ProviderStatus(404)),
        ("api_error", None, AiError::ProviderStatus(500)),
        ("timeout_error", None, AiError::ProviderOverloaded(504)),
        ("rate_limit_error", None, AiError::ProviderRateLimited),
        (
            "rate_limit_error",
            Some("enforced_spend_limit_reached"),
            AiError::ProviderInsufficientCredits(429),
        ),
        (
            "authentication_error",
            None,
            AiError::ProviderAuthenticationFailed,
        ),
        ("invalid_request_error", None, AiError::ProviderStatus(400)),
        ("unknown_fixture_error", None, AiError::InvalidResponse),
    ];
    let replies = CASES.iter().flat_map(|(kind, code, _)| {
        let frame = json!({"type":"error","error":{"type":kind,"details":{"error_code":code},"message":"private upstream detail"}});
        let reply = ("text/event-stream", format!("{start}event: error\ndata: {frame}\n\n"));
        [reply.clone(), reply]
    }).collect();
    let (url, server) = http_fixture("v1", "messages", "x-api-key", "fixture-key", replies).await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/claude-stream-error", || async move {
                    for (_, _, expected) in CASES {
                        for with_tools in [false, true] {
                            let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                            let mut prompt = agent("").with_providers([
                                ProviderTarget::new("anthropic"),
                                ProviderTarget::new("unconfigured"),
                            ]);
                            if with_tools {
                                prompt = prompt.with_tools(vec![tool.clone()]);
                            }
                            let mut events = prompt.stream("Fixture").await.unwrap().into_stream();
                            let mut text = String::new();
                            let error = loop {
                                match events.next().await.expect("应收到流式错误") {
                                    Ok(event) => {
                                        if let StreamEventData::TextDelta { delta, .. } = event.data
                                        {
                                            text.push_str(&delta);
                                        }
                                    }
                                    Err(error) => break error,
                                }
                            };
                            assert_eq!(text, "partial");
                            assert_eq!(error, expected);
                            assert!(!error.to_string().contains("private upstream detail"));
                            assert!(events.next().await.is_none());
                            assert_eq!(tool.0.load(Ordering::Relaxed), 0);
                        }
                    }
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!("ANTHROPIC_URL={url}\nANTHROPIC_MODEL=fixture\nANTHROPIC_API_KEY=fixture-key\n"),
    )?;
    app.get("/claude-stream-error").await?.assert_ok();
    let requests = server.await?;
    assert_eq!(requests.len(), CASES.len() * 2);
    for (index, request) in requests.iter().enumerate() {
        assert_eq!(request["stream"], true);
        assert_eq!(request.get("tools").is_some(), index % 2 == 1);
    }
    Ok(())
}

#[tokio::test]
async fn anthropic_tool_stream_only_fails_over_before_execution() -> TestResult {
    use futures_util::StreamExt;

    const OVERLOAD: &str = "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"private upstream detail\"}}\n\n";
    const BILLING: &str =
        "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"billing_error\"}}\n\n";
    const TIMEOUT: &str =
        "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"timeout_error\"}}\n\n";
    let tool_stream = concat!(
        "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"content\":[],\"model\":\"fixture\"}}\n\n",
        "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"tool_use\",\"id\":\"call_fixture\",\"name\":\"lookup\",\"input\":{\"sku\":\"demo\"}}}\n\n",
        "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
        "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"}}\n\n",
        "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
    );
    let (claude, requests) = http_fixture(
        "v1",
        "messages",
        "x-api-key",
        "fixture-key",
        vec![
            ("text/event-stream", OVERLOAD.into()),
            ("text/event-stream", BILLING.into()),
            ("text/event-stream", TIMEOUT.into()),
            ("text/event-stream", tool_stream.into()),
            ("text/event-stream", OVERLOAD.into()),
        ],
    )
    .await;
    let (backup, backup_requests) = http_fixture("v1", "chat/completions", "authorization", "Bearer fixture-key",
        vec![("text/event-stream", "data: {\"choices\":[{\"delta\":{\"content\":\"backup\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".into()); 3]).await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/claude-tool-overload", || async {
                    for committed in [false, false, false, true] {
                        let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                        let mut events = agent("")
                            .with_tools(vec![tool.clone()])
                            .with_providers([
                                ProviderTarget::new("anthropic"),
                                ProviderTarget::new("deepseek"),
                            ])
                            .stream("Fixture")
                            .await
                            .unwrap()
                            .into_stream();
                        let mut text = String::new();
                        let mut terminal_error = None;
                        while let Some(event) = events.next().await {
                            match event {
                                Ok(event) => {
                                    if let StreamEventData::TextDelta { delta, .. } = event.data {
                                        text.push_str(&delta);
                                    }
                                }
                                Err(error) => {
                                    assert!(!error.to_string().contains("private upstream detail"));
                                    terminal_error = Some(error);
                                    break;
                                }
                            }
                        }
                        if committed {
                            assert_eq!(terminal_error, Some(AiError::ProviderOverloaded(529)));
                            assert_eq!(tool.0.load(Ordering::Relaxed), 1);
                        } else {
                            assert_eq!(terminal_error, None);
                            assert_eq!(text, "backup");
                            assert_eq!(tool.0.load(Ordering::Relaxed), 0);
                        }
                    }
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "ANTHROPIC_URL={claude}\nANTHROPIC_MODEL=fixture\nANTHROPIC_API_KEY=fixture-key\nDEEPSEEK_URL={backup}\nDEEPSEEK_MODEL=fixture\nDEEPSEEK_API_KEY=fixture-key\n"
        ),
    )?;
    app.get("/claude-tool-overload").await?.assert_ok();
    let requests = requests.await?;
    assert_eq!(requests.len(), 5);
    assert_eq!(
        requests[4]["messages"][2]["content"][0]["tool_use_id"],
        "call_fixture"
    );
    assert_eq!(backup_requests.await?.len(), 3);
    Ok(())
}

#[tokio::test]
async fn gemini_interactions_streams_text_and_replays_split_tool_arguments() -> TestResult {
    use futures_util::StreamExt;

    let sse = |status, steps: Vec<Value>| {
        let frames = [json!({"event_type":"interaction.created","interaction":{"id":"fixture"}})]
            .into_iter()
            .chain(steps)
            .chain([json!({"event_type":"interaction.completed","interaction":{
                "id":"fixture","status":status,"usage":{"total_input_tokens":4,"total_output_tokens":2}
            }})]);
        (
            "text/event-stream",
            frames
                .map(|frame| format!("data: {frame}\n\n"))
                .collect::<String>(),
        )
    };
    let tool = sse(
        "requires_action",
        vec![
            json!({"event_type":"step.start","index":0,"step":{"type":"thought"}}),
            json!({"event_type":"step.delta","index":0,"delta":{"type":"thought_signature","signature":"opaque-fixture"}}),
            json!({"event_type":"step.stop","index":0}),
            json!({"event_type":"step.start","index":1,"step":{"type":"function_call","name":"lookup","id":"call_fixture","arguments":{}}}),
            json!({"event_type":"step.delta","index":1,"delta":{"type":"arguments_delta","arguments":"{\"sku\":"}}),
            json!({"event_type":"step.delta","index":1,"delta":{"type":"arguments_delta","arguments":"\"demo\"}"}}),
            json!({"event_type":"step.stop","index":1}),
        ],
    );
    let annotations = json!([{"type":"url_citation","url":"https://example.test/source",
        "title":"Source","start_index":0,"end_index":4}]);
    let completed = sse(
        "completed",
        vec![
            json!({"event_type":"step.start","index":0,"step":{"type":"google_search_call","id":"search_1"}}),
            json!({"event_type":"step.delta","index":0,"delta":{"type":"google_search_call",
                "arguments":{"queries":["fixture query"]},"signature":"private-call-signature"}}),
            json!({"event_type":"step.stop","index":0}),
            json!({"event_type":"step.start","index":1,"step":{"type":"google_search_result","call_id":"search_1"}}),
            json!({"event_type":"step.delta","index":1,"delta":{"type":"google_search_result",
                "result":[{"search_suggestions":"<span>Search suggestion</span>"}],"is_error":false}}),
            json!({"event_type":"step.stop","index":1}),
            json!({"event_type":"step.start","index":2,"step":{"type":"model_output"}}),
            json!({"event_type":"step.delta","index":2,"delta":{"type":"text","text":"four "}}),
            json!({"event_type":"step.delta","index":2,"delta":{"type":"text","text":"remaining"}}),
            json!({"event_type":"step.delta","index":2,"delta":{"type":"text_annotation_delta","annotations":annotations}}),
            json!({"event_type":"step.stop","index":2}),
        ],
    );
    let structured = sse(
        "completed",
        vec![
            json!({"event_type":"step.start","index":0,"step":{"type":"model_output"}}),
            json!({"event_type":"step.delta","index":0,"delta":{"type":"text","text":"{\"name\":"}}),
            json!({"event_type":"step.delta","index":0,"delta":{"type":"text","text":"\"pear\"}"}}),
            json!({"event_type":"step.stop","index":0}),
        ],
    );
    let incomplete = tool
        .1
        .lines()
        .filter(|line| !line.contains("\"event_type\":\"interaction.completed\""))
        .collect::<Vec<_>>()
        .join("\n");
    let conflicting = |prefix: &str, error: Value| {
        let end = json!({"event_type":"interaction.completed","interaction":{
            "id":"fixture","status":"requires_action"},"error":error});
        (
            "text/event-stream",
            format!("{incomplete}\n{prefix}data: {end}\n\n"),
        )
    };
    let marked_error = conflicting("event: error\n", Value::Null);
    let embedded_error = conflicting(
        "",
        json!({"status":"PERMISSION_DENIED","message":"private Gemini detail"}),
    );
    let failure = (
        "text/event-stream",
        format!(
            "data: {}\n\n",
            json!({
                "event_type":"error","error":{"status":"UNAVAILABLE","message":"private Gemini detail"}
            })
        ),
    );
    let (url, requests) = http_fixture(
        "v1beta",
        "interactions",
        "x-goog-api-key",
        "fixture-key",
        vec![
            completed.clone(),
            tool,
            completed,
            structured,
            ("text/event-stream", incomplete),
            marked_error,
            embedded_error,
            failure,
            ("application/json", json!({"status":"completed","steps":[
                {"type":"google_search_call","id":"search_1","arguments":{"queries":["fixture query"]}},
                {"type":"google_search_result","call_id":"search_1","is_error":false,
                    "result":[{"search_suggestions":"<span>Search suggestion</span>"}]},
                {"type":"model_output","content":[{"type":"text","text":"four remaining","annotations":annotations}]}
            ],"usage":{"total_input_tokens":4,"total_output_tokens":2}}).to_string()),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|base, env| {
                let mut config = support::config(base, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                ai["providers"]["gemini"]["gemini_interactions"] = true.into();
                config.insert("ai".into(), ai);
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/interaction-stream", || async {
                    for with_tools in [false, true] {
                        let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                        let mut prompt = agent("").with_provider_options(
                            "gemini",
                            ProviderTool::options([ProviderTool::WebSearch { allowed_domains: vec![] }]),
                        );
                        if with_tools {
                            prompt = prompt.with_tools(vec![tool.clone()]);
                        }
                        let mut events = prompt.stream("Fixture").await.unwrap().into_stream();
                        let mut parts = Vec::new();
                        let mut usage = Vec::new();
                        let mut results = Vec::new();
                        let mut citations = Vec::new();
                        while let Some(event) = events.next().await {
                            match event.unwrap().data {
                                StreamEventData::TextDelta { delta, .. } => parts.push(delta),
                                StreamEventData::ProviderToolResult { result } => results.push(result),
                                StreamEventData::Citation { citation, .. } => citations.push(citation),
                                StreamEventData::StreamEnd {
                                    reason,
                                    usage: step,
                                } => {
                                    assert_eq!(step.server_tool_calls, None);
                                    assert_eq!(step.cost_in_usd_ticks, None);
                                    usage.push((
                                        reason,
                                        step.prompt_tokens,
                                        step.completion_tokens,
                                    ));
                                }
                                _ => {}
                            }
                        }
                        assert_eq!(parts, ["four ", "remaining"]);
                        assert_eq!(results.len(), 1);
                        assert_eq!(results[0].id.as_deref(), Some("search_1"));
                        assert_eq!(results[0].status.as_deref(), Some("completed"));
                        assert_eq!(results[0].search_results, Some(json!({
                            "queries":["fixture query"],"search_suggestions":["<span>Search suggestion</span>"],
                        })));
                        assert_eq!(citations.len(), 1);
                        assert_eq!(citations[0].url, "https://example.test/source");
                        assert_eq!((citations[0].start_index, citations[0].end_index), (Some(0), Some(4)));
                        let mut expected = vec![("stop".to_owned(), Some(4), Some(2))];
                        if with_tools {
                            expected.insert(0, ("tool_calls".into(), Some(4), Some(2)));
                        }
                        assert_eq!(usage, expected);
                        assert_eq!(tool.0.load(Ordering::Relaxed), usize::from(with_tools));
                    }
                    "verified"
                })?;
                Route::get("/interaction-stream-structured", || async {
                    use openrust::json_schema::JsonSchema;
                    let schema =
                        JsonSchema::object([("name", JsonSchema::string().required(true).into())]);
                    let prompt = agent("").with_schema(schema);
                    let mut stream = prompt.stream("Extract").await.unwrap().into_stream();
                    let mut text = String::new();
                    let mut completed = false;
                    while let Some(event) = stream.next().await {
                        match event.unwrap().data {
                            StreamEventData::TextDelta { delta, .. } => text.push_str(&delta),
                            StreamEventData::StreamEnd { reason, usage } => {
                                assert_eq!(reason, "stop");
                                assert_eq!(usage.prompt_tokens, Some(4));
                                completed = true;
                            }
                            _ => {}
                        }
                    }
                    assert_eq!(
                        serde_json::from_str::<Value>(&text).unwrap(),
                        json!({"name":"pear"})
                    );
                    assert!(completed);
                    "verified"
                })?;
                Route::get("/interaction-stream-failure", || async {
                    for expected in [AiError::InvalidResponse, AiError::InvalidResponse, AiError::ProviderStatus(403), AiError::ProviderOverloaded(503)] {
                        let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                        let mut stream = agent("")
                            .with_tools(vec![tool.clone()])
                            .stream("Fixture")
                            .await
                            .unwrap()
                            .into_stream();
                        let error = loop {
                            match stream.next().await.expect("应收到流式错误") {
                                Ok(event) => assert!(!matches!(
                                    event.data,
                                    StreamEventData::ToolCall { .. }
                                        | StreamEventData::StreamEnd { .. }
                                )),
                                Err(error) => break error,
                            }
                        };
                        assert_eq!(error, expected);
                        assert!(!error.to_string().contains("private Gemini detail"));
                        assert_eq!(tool.0.load(Ordering::Relaxed), 0);
                        assert!(stream.next().await.is_none());
                    }
                    "verified"
                })?;
                Route::get("/interaction-search", || async {
                    let prompt = agent("").with_provider_options(
                        "gemini",
                        ProviderTool::options([ProviderTool::WebSearch { allowed_domains: vec![] }]),
                    );
                    let response = prompt.prompt("Fixture").await.unwrap();
                    assert_eq!(response.text, "four remaining");
                    assert_eq!(response.citations[0].end_index, Some(4));
                    let result = &response.steps[0].provider_tool_results[0];
                    assert_eq!(result.id.as_deref(), Some("search_1"));
                    assert_eq!(result.search_results, Some(json!({
                        "queries":["fixture query"],"search_suggestions":["<span>Search suggestion</span>"],
                    })));
                    assert_eq!(response.usage.server_tool_calls, None);
                    assert_eq!(response.usage.cost_in_usd_ticks, None);
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=gemini\nGEMINI_URL={url}\nGEMINI_MODEL=fixture\nGEMINI_API_KEY=fixture-key\n"
        ),
    )?;
    app.get("/interaction-stream").await?.assert_ok();
    app.get("/interaction-stream-structured").await?.assert_ok();
    app.get("/interaction-stream-failure").await?.assert_ok();
    app.get("/interaction-search").await?.assert_ok();
    let requests = requests.await?;
    assert_eq!(requests.len(), 9);
    assert_eq!(requests[8]["tools"], json!([{"type":"google_search"}]));
    assert_eq!(requests[0]["tools"], json!([{"type":"google_search"}]));
    for request in &requests[1..3] {
        assert_eq!(request["tools"][0], json!({"type":"google_search"}));
        assert_eq!(request["tools"][1]["name"], "lookup");
    }
    assert_eq!(
        requests[3]["response_format"]["mime_type"],
        "application/json"
    );
    assert_eq!(
        requests[3]["response_format"]["schema"]["required"],
        json!(["name"])
    );
    assert!(
        requests[..8]
            .iter()
            .all(|request| request["stream"] == true && request["store"] == false)
    );
    assert_eq!(
        requests[2]["input"][1],
        json!({"type":"thought","signature":"opaque-fixture"})
    );
    assert_eq!(requests[2]["input"][2]["arguments"], json!({"sku":"demo"}));
    assert_eq!(requests[2]["input"][3]["call_id"], "call_fixture");
    Ok(())
}

#[tokio::test]
async fn gemini_interactions_replays_native_steps_and_returns_tool_results() -> TestResult {
    use futures_util::StreamExt;

    struct Catalog(Arc<Lookup>);

    impl Agent for Catalog {
        fn instructions(&self) -> &str {
            "Check the catalog."
        }

        fn tools(&self) -> Vec<Arc<dyn Tool>> {
            vec![self.0.clone()]
        }
    }

    impl RemembersConversations for Catalog {}

    struct PlainCatalog;

    impl Agent for PlainCatalog {
        fn instructions(&self) -> &str {
            "Check the catalog."
        }
    }

    impl RemembersConversations for PlainCatalog {}

    let native = json!([
        {"type":"thought","signature":"opaque-fixture-signature"},
        {"type":"function_call","id":"call_fixture","name":"lookup","arguments":{"sku":"demo"}}
    ]);
    let thought = json!({"type":"thought","signature":"opaque-text-signature"});
    let stream_thought = json!({"type":"thought","signature":"opaque-stream-signature"});
    let replies = [
        json!({"status":"requires_action","steps":native,"usage":{"total_input_tokens":3,"total_output_tokens":2}}),
        json!({"status":"completed","steps":[thought,{"type":"model_output","content":[{"type":"text","text":"four remaining"}]}],"usage":{"total_input_tokens":6,"total_output_tokens":4}}),
        json!({"status":"completed","steps":[{"type":"model_output","content":[{"type":"text","text":"still four"}]}]}),
    ];
    let frames = [
        json!({"event_type":"interaction.created","interaction":{"id":"fixture"}}),
        json!({"event_type":"step.start","index":0,"step":stream_thought}),
        json!({"event_type":"step.stop","index":0}),
        json!({"event_type":"step.start","index":1,"step":{"type":"model_output"}}),
        json!({"event_type":"step.delta","index":1,"delta":{"type":"text","text":"confirmed"}}),
        json!({"event_type":"step.stop","index":1}),
        json!({"event_type":"interaction.completed","interaction":{"id":"fixture","status":"completed"}}),
    ];
    let replies = replies
        .into_iter()
        .map(|response| ("application/json", response.to_string()))
        .chain([(
            "text/event-stream",
            frames
                .iter()
                .map(|frame| format!("data: {frame}\n\n"))
                .collect(),
        )])
        .chain([
            (
                "application/json",
                json!({"status":"completed","steps":[thought,
                {"type":"model_output","content":[{"type":"text","text":"plain answer"}]}]})
                .to_string(),
            ),
            (
                "text/event-stream",
                frames
                    .iter()
                    .map(|frame| format!("data: {frame}\n\n"))
                    .collect(),
            ),
            (
                "application/json",
                json!({"status":"completed","steps":[
                {"type":"model_output","content":[{"type":"text","text":"same model"}]}]})
                .to_string(),
            ),
            (
                "application/json",
                json!({"status":"completed","steps":[
                {"type":"model_output","content":[{"type":"text","text":"other model"}]}]})
                .to_string(),
            ),
        ])
        .collect();
    let (url, calls) = http_fixture(
        "v1beta",
        "interactions",
        "x-goog-api-key",
        "fixture-key",
        replies,
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_migrations(MIGRATIONS)
            .with_providers(openrust_ai::package_providers())
            .with_config(|base, env| {
                let mut config = support::config(base, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                ai["providers"]["gemini"]["gemini_interactions"] = true.into();
                ai["conversations"]["generate_title"] = false.into();
                config.insert("ai".into(), ai);
                config.insert(
                    "database".into(),
                    json!({
                        "default":"sqlite",
                        "connections":{"sqlite":{"driver":"sqlite","database":":memory:"}},
                        "migrations":{"table":"migrations"},
                    }),
                );
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/interaction-tool", || async {
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let owner = ConversationParticipant::new("Customer", "account-a");
                    let other = ConversationParticipant::new("Customer", "account-b");
                    let catalog = Catalog(tool.clone());
                    let first = catalog
                        .for_participant(owner.clone())
                        .prompt("Check demo.")
                        .await
                        .unwrap();
                    let response = first.response;
                    assert_eq!(response.text, "four remaining");
                    assert_eq!(response.usage.prompt_tokens, Some(9));
                    assert_eq!(response.usage.completion_tokens, Some(6));
                    let foreign = catalog
                        .r#continue(&first.conversation_id, other)
                        .prompt("read")
                        .await;
                    assert!(matches!(foreign, Err(AiError::ConversationNotFound)));
                    let next = catalog
                        .r#continue(&first.conversation_id, owner.clone())
                        .prompt("Confirm demo.")
                        .await
                        .unwrap();
                    assert_eq!(next.response.text, "still four");
                    let different_model = catalog
                        .r#continue(&first.conversation_id, owner.clone())
                        .prompt_with(
                            "Confirm demo again.",
                            PromptOptions {
                                model: Some("different-model"),
                                ..PromptOptions::default()
                            },
                        )
                        .await;
                    assert!(matches!(
                        different_model,
                        Err(AiError::EndpointNotSupported)
                    ));
                    let streamed = catalog
                        .r#continue(&first.conversation_id, owner)
                        .stream("Check once more.")
                        .await
                        .unwrap();
                    let mut events = streamed.response.into_stream();
                    let mut completed = false;
                    while let Some(event) = events.next().await {
                        if matches!(event.unwrap().data, StreamEventData::StreamEnd { .. }) {
                            completed = true;
                        }
                    }
                    assert!(completed);
                    assert_eq!(tool.0.load(Ordering::Relaxed), 1);
                    let owner = ConversationParticipant::new("Customer", "account-plain");
                    let first = PlainCatalog
                        .for_participant(owner.clone())
                        .prompt("Plain prompt")
                        .await
                        .unwrap();
                    let stream = PlainCatalog
                        .r#continue(&first.conversation_id, owner.clone())
                        .stream("Stream prompt")
                        .await
                        .unwrap();
                    let mut events = stream.response.into_stream();
                    while let Some(event) = events.next().await {
                        event.unwrap();
                    }
                    PlainCatalog
                        .r#continue(&first.conversation_id, owner.clone())
                        .prompt("Same model")
                        .await
                        .unwrap();
                    PlainCatalog
                        .r#continue(&first.conversation_id, owner)
                        .prompt_with(
                            "Other model",
                            PromptOptions {
                                model: Some("different-model"),
                                ..PromptOptions::default()
                            },
                        )
                        .await
                        .unwrap();
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=gemini\nGEMINI_URL={url}\nGEMINI_MODEL=fixture\nGEMINI_API_KEY=fixture-key\n"
        ),
    )?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.get("/interaction-tool").await?.assert_ok();
    let calls = calls.await?;
    assert_eq!(calls.len(), 8);
    assert_eq!(calls[0]["tools"][0]["type"], "function");
    assert_eq!(
        calls[0]["tools"][0]["parameters"]["required"],
        json!(["sku"])
    );
    assert_eq!(calls[1]["input"][0]["content"][0]["text"], "Check demo.");
    assert_eq!(calls[1]["input"][1], native[0]);
    assert_eq!(calls[1]["input"][2], native[1]);
    let result = &calls[1]["input"][3];
    assert_eq!(result["type"], "function_result");
    assert_eq!(result["call_id"], "call_fixture");
    assert_eq!(result["name"], "lookup");
    assert_eq!(
        serde_json::from_str::<Value>(result["result"][0]["text"].as_str().unwrap())?,
        json!({"sku":"demo","quantity":4})
    );
    assert!(calls.iter().all(|call| call["store"] == false));
    assert_eq!(calls[2]["input"][0], calls[1]["input"][0]);
    assert_eq!(calls[2]["input"][1], native[0]);
    assert_eq!(calls[2]["input"][2], native[1]);
    assert_eq!(calls[2]["input"][3], *result);
    assert_eq!(calls[2]["input"][4], thought);
    assert_eq!(calls[2]["input"][5]["content"][0]["text"], "four remaining");
    assert_eq!(calls[2]["input"][6]["content"][0]["text"], "Confirm demo.");
    assert_eq!(calls[3]["stream"], true);
    assert_eq!(calls[3]["input"][1], native[0]);
    assert_eq!(calls[3]["input"][2], native[1]);
    assert_eq!(calls[3]["input"][3], *result);
    assert_eq!(
        calls[3]["input"].as_array().unwrap().last().unwrap()["content"][0]["text"],
        "Check once more."
    );
    assert_eq!(calls[5]["input"][1], thought);
    assert_eq!(calls[6]["input"][1], thought);
    assert_eq!(calls[6]["input"][4], stream_thought);
    let other_history = calls[7]["input"].as_array().unwrap();
    assert!(other_history.iter().all(|step| step["type"] != "thought"));
    assert_eq!(other_history[1]["content"][0]["text"], "plain answer");
    assert_eq!(other_history[3]["content"][0]["text"], "confirmed");
    Ok(())
}

#[tokio::test]
async fn gemini_generate_content_replays_signed_text_parts() -> TestResult {
    use futures_util::StreamExt;

    struct Catalog;
    impl Agent for Catalog {
        fn instructions(&self) -> &str {
            "Check the catalog."
        }
    }
    impl RemembersConversations for Catalog {}

    let signed = json!([{"thought":true,"text":"private reasoning","thoughtSignature":"first-signature"},
        {"text":"first answer"}]);
    let streamed =
        json!([{"text":"streamed "},{"text":"answer","thoughtSignature":"stream-signature"}]);
    let generate = "models/fixture:generateContent";
    let stream = "models/fixture:streamGenerateContent?alt=sse";
    let (url, requests) = http_fixture_sequence("v1beta", "x-goog-api-key", "fixture-key", vec![
        (generate, 200, "application/json", json!({"candidates":[{"finishReason":"STOP","content":{"parts":signed}}]}).to_string()),
        (stream, 200, "text/event-stream", [
            json!({"candidates":[{"content":{"parts":[streamed[0]]}}]}),
            json!({"candidates":[{"finishReason":"STOP","content":{"parts":[streamed[1]]}}]}),
        ].into_iter().map(|frame| format!("data: {frame}\n\n")).collect()),
        (generate, 200, "application/json", json!({"candidates":[{"finishReason":"STOP","content":{"parts":[{"text":"final"}]}}]}).to_string()),
    ]).await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_migrations(MIGRATIONS)
            .with_providers(openrust_ai::package_providers())
            .with_config(|base, env| {
                let mut config = support::config(base, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                ai["conversations"]["generate_title"] = false.into();
                config.insert("ai".into(), ai);
                config.insert(
                    "database".into(),
                    json!({"default":"sqlite",
                "connections":{"sqlite":{"driver":"sqlite","database":":memory:"}},
                "migrations":{"table":"migrations"}}),
                );
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/signed-gemini", || async {
                    let owner = ConversationParticipant::new("Customer", "fixture");
                    let first = Catalog
                        .for_participant(owner.clone())
                        .prompt("first")
                        .await
                        .unwrap();
                    assert_eq!(first.response.text, "first answer");
                    let second = Catalog
                        .r#continue(&first.conversation_id, owner.clone())
                        .stream("second")
                        .await
                        .unwrap();
                    let mut events = second.response.into_stream();
                    let mut text = String::new();
                    while let Some(event) = events.next().await {
                        if let StreamEventData::TextDelta { delta, .. } = event.unwrap().data {
                            text.push_str(&delta);
                        }
                    }
                    assert_eq!(text, "streamed answer");
                    Catalog
                        .r#continue(&first.conversation_id, owner)
                        .prompt("third")
                        .await
                        .unwrap();
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=gemini\nGEMINI_URL={url}\nGEMINI_MODEL=fixture\nGEMINI_API_KEY=fixture-key\n"
        ),
    )?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.get("/signed-gemini").await?.assert_ok();
    let requests = requests.await?;
    assert_eq!(requests[1]["contents"][1]["parts"], signed);
    assert_eq!(requests[2]["contents"][1]["parts"], signed);
    assert_eq!(requests[2]["contents"][3]["parts"], streamed);
    Ok(())
}

#[tokio::test]
async fn sdk_tools_roundtrip_through_anthropic_and_gemini() -> TestResult {
    let thinking =
        json!({"type":"thinking","thinking":"fixture","signature":"opaque-claude-signature"});
    let search = json!({"type":"web_search_tool_result","tool_use_id":"srvtoolu_fixture",
        "content":[{"type":"web_search_result","title":"Docs","url":"https://example.test/anthropic",
        "encrypted_content":"opaque-search-fixture"}]});
    let gemini_call = json!({
        "functionCall":{"id":"call_fixture","name":"lookup","args":{"sku":"demo"}},
        "thoughtSignature":"opaque-gemini-signature",
    });
    let gemini_replies = vec![
        json!({"candidates":[{"content":{"role":"model","parts":[gemini_call]},"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":5,"candidatesTokenCount":1}}),
        json!({"candidates":[{"content":{"role":"model","parts":[{"text":"four remaining"}]},"finishReason":"STOP",
            "groundingMetadata":{"groundingChunks":[{"web":{"uri":"https://example.test/gemini","title":"Source"}}]}}],
            "usageMetadata":{"promptTokenCount":6,"candidatesTokenCount":2}}),
    ];
    let (anthropic, anthropic_calls) = native_fixture("v1", "messages", "x-api-key", "fixture-key", vec![
        json!({"stop_reason":"tool_use","content":[thinking,
            {"type":"server_tool_use","id":"srvtoolu_fixture","name":"web_search","input":{"query":"demo"}},
            search,{"type":"tool_use","id":"call_fixture","name":"lookup","input":{"sku":"demo"}}],
            "usage":{"input_tokens":5,"output_tokens":1,"server_tool_use":{"web_search_requests":1}}}),
        json!({"stop_reason":"end_turn","content":[{"type":"text","text":"four remaining",
            "citations":[{"type":"web_search_result_location","url":"https://example.test/anthropic","title":"Source"}]}],
            "usage":{"input_tokens":6,"output_tokens":2}}),
    ]).await;
    let (gemini, gemini_calls) = native_fixture(
        "v1beta",
        "models/gemini-fixture:generateContent",
        "x-goog-api-key",
        "fixture-key",
        gemini_replies,
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/claude", || async {
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let response = agent("")
                        .with_tools(vec![tool.clone()])
                        .with_provider_options(
                            "anthropic",
                            ProviderTool::options([ProviderTool::WebSearch {
                                allowed_domains: Vec::new(),
                            }]),
                        )
                        .prompt_with(
                            "Check demo.",
                            PromptOptions {
                                provider: Some("anthropic"),
                                ..PromptOptions::default()
                            },
                        )
                        .await
                        .unwrap();
                    assert_eq!(response.text, "four remaining");
                    assert_eq!(response.tool_calls.len(), 1);
                    assert_eq!(response.tool_results.len(), 1);
                    assert_eq!(tool.0.load(Ordering::Relaxed), 1);
                    assert_eq!(response.steps[0].usage.server_tool_calls, Some(1));
                    let results = &response.steps[0].provider_tool_results;
                    assert_eq!(results.len(), 1);
                    assert_eq!(results[0].id.as_deref(), Some("srvtoolu_fixture"));
                    assert!(
                        !serde_json::to_string(&response.steps[0])
                            .unwrap()
                            .contains("opaque-search-fixture")
                    );
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Route::get("/gemini", || async {
                    check_tools("gemini").await;
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "ANTHROPIC_URL={anthropic}\nANTHROPIC_MODEL=claude-fixture\nANTHROPIC_API_KEY=fixture-key\nGEMINI_URL={gemini}\nGEMINI_API_KEY=fixture-key\nGEMINI_MODEL=gemini-fixture\n"
        ),
    )?;
    assert_eq!(app.get("/claude").await?.status(), StatusCode::OK);
    assert_eq!(app.get("/gemini").await?.status(), StatusCode::OK);
    let claude = anthropic_calls.await?;
    assert_eq!(claude[0]["tools"], claude[1]["tools"]);
    assert_eq!(
        claude[0]["tools"][0],
        json!({"type":"web_search_20250305","name":"web_search"})
    );
    assert_eq!(
        claude[0]["tools"][1]["input_schema"]["required"],
        json!(["sku"])
    );
    assert_eq!(claude[1]["messages"][1]["content"][0], thinking);
    assert_eq!(claude[1]["messages"][1]["content"][2], search);
    let result = &claude[1]["messages"][2]["content"][0];
    assert_eq!(result["type"], "tool_result");
    assert_eq!(result["tool_use_id"], "call_fixture");
    assert_eq!(result["is_error"], false);
    assert_eq!(
        serde_json::from_str::<Value>(result["content"].as_str().unwrap())?["quantity"],
        4
    );

    let gemini = gemini_calls.await?;
    assert_eq!(
        gemini[0]["tools"][0]["functionDeclarations"][0]["parametersJsonSchema"]["required"],
        json!(["sku"])
    );
    assert_eq!(gemini[1]["contents"][1]["parts"][0], gemini_call);
    let result = &gemini[1]["contents"][2]["parts"][0]["functionResponse"];
    assert_eq!(result["name"], "lookup");
    assert_eq!(result["id"], "call_fixture");
    assert_eq!(
        serde_json::from_str::<Value>(result["response"]["output"].as_str().unwrap())?["quantity"],
        4
    );
    Ok(())
}

#[tokio::test]
async fn agent_middleware_controls_each_step_without_replaying_disabled_tools() -> TestResult {
    use openrust_ai::{AgentMiddleware, NextStep, PendingStep, ProviderOptions, StepResponse};
    use std::sync::Mutex;

    fn options(penalty: f64) -> ProviderOptions {
        [("frequency_penalty".into(), json!(penalty))]
            .into_iter()
            .collect()
    }

    struct RestrictLookup(Mutex<Vec<(usize, String)>>, Arc<Lookup>);

    impl AgentMiddleware for RestrictLookup {
        fn handle<'a, 'step: 'a>(
            &'a self,
            step: PendingStep<'step>,
            next: NextStep<'a, 'step>,
        ) -> HttpFuture<'a, AiResult<StepResponse>> {
            Box::pin(async move {
                self.0
                    .lock()
                    .unwrap()
                    .push((step.number, step.invocation_id.into()));
                let step = match step.number {
                    0 => {
                        assert!(step.is_first_step());
                        assert!(step.steps.is_empty());
                        assert_eq!(step.tools()[0].name, "lookup");
                        step.with_model("first-step")
                            .with_instructions("Inspect the catalog")
                            .with_max_tokens(Some(32))
                            .with_provider_options(options(0.75))
                            .with_tools(vec![self.1.clone()])?
                    }
                    1 => {
                        assert_eq!(step.usage.prompt_tokens, Some(2));
                        assert!(!step.steps[0].results[0].failed);
                        step.with_max_tokens(None).without_tools(&["lookup"])
                    }
                    2 => {
                        assert!(step.is_final_step);
                        assert_eq!(step.usage.prompt_tokens, Some(4));
                        assert!(step.steps[1].results[0].failed);
                        step.only_tools(&[])
                    }
                    _ => panic!("unexpected step"),
                };
                let mut response = next.run(step).await?;
                if let Some(text) = &mut response.text {
                    text.push_str(" (checked)");
                }
                Ok(response)
            })
        }
    }

    let tool_response = |id| {
        json!({
            "choices":[{"message":{"content":null,"tool_calls":[{
                "id":id,"type":"function","function":{"name":"lookup","arguments":"{\"sku\":\"demo\"}"}
            }]}}],
            "usage":{"prompt_tokens":2,"completion_tokens":1}
        })
    };
    let (url, calls) = fixture("chat/completions", vec![
        tool_response("call_fixture"),
        tool_response("should_not_run"),
        json!({"choices":[{"message":{"content":"available"}}],"usage":{"prompt_tokens":3,"completion_tokens":1}}),
    ]).await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/middleware", || async {
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let replacement = Arc::new(Lookup(AtomicUsize::new(0)));
                    let middleware =
                        Arc::new(RestrictLookup(Mutex::default(), replacement.clone()));
                    let agent = agent("")
                        .with_tools(vec![tool.clone()])
                        .with_middleware(vec![middleware.clone()])
                        .with_provider_options("deepseek", options(0.25))
                        .with_provider_options("openai", options(0.5))
                        .with_generation_options(openrust_ai::TextGenerationOptions {
                            max_tokens: Some(64),
                            temperature: Some(0.5),
                            ..Default::default()
                        })
                        .with_max_steps(3);
                    let response = agent.prompt("Check demo.").await.unwrap();
                    assert_eq!(response.text, "available (checked)");
                    assert_eq!(response.tool_results[1].id, "should_not_run");
                    assert!(response.tool_results[1].failed);
                    assert_eq!(tool.0.load(Ordering::Relaxed), 0);
                    assert_eq!(replacement.0.load(Ordering::Relaxed), 1);
                    assert!(matches!(
                        agent.stream("Check demo.").await,
                        Err(openrust_ai::AiError::StreamingMiddlewareNotSupported)
                    ));
                    let steps = middleware.0.lock().unwrap();
                    assert_eq!(
                        steps.iter().map(|(step, _)| *step).collect::<Vec<_>>(),
                        [0, 1, 2]
                    );
                    assert!(steps.iter().all(|(_, id)| *id == steps[0].1));
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=deepseek\nDEEPSEEK_API_KEY=fixture-key\nDEEPSEEK_MODEL=default-model\nDEEPSEEK_URL={url}\n"
        ),
    )?;
    assert_eq!(app.get("/middleware").await?.status(), StatusCode::OK);
    let requests = calls.await?;
    assert_eq!(requests[0]["model"], "first-step");
    assert_eq!(requests[0]["frequency_penalty"], 0.75);
    assert_eq!(requests[1]["frequency_penalty"], 0.25);
    assert_eq!(requests[2]["frequency_penalty"], 0.25);
    assert_eq!(requests[0]["max_tokens"], 32);
    assert!(requests[1].get("max_tokens").is_none());
    assert_eq!(requests[2]["max_tokens"], 64);
    assert!(requests.iter().all(|request| request["temperature"] == 0.5));
    assert_eq!(requests[0]["messages"][0]["content"], "Inspect the catalog");
    assert_eq!(requests[1]["model"], "default-model");
    assert_eq!(requests[1]["tools"], json!([]));
    assert_eq!(
        requests[2]["messages"].as_array().unwrap().last().unwrap()["tool_call_id"],
        "should_not_run"
    );
    Ok(())
}

#[tokio::test]
async fn streaming_middleware_rewrites_the_model_and_can_stop_before_dispatch() -> TestResult {
    use futures_util::StreamExt;
    use openrust_ai::{AgentMiddleware, NextStreamStep, PendingStep, StepResult};

    struct Rewrite {
        calls: AtomicUsize,
        finished: Arc<AtomicUsize>,
        lookup: Arc<Lookup>,
    }

    impl AgentMiddleware for Rewrite {
        fn handle_stream<'a, 'step: 'a>(
            &'a self,
            step: PendingStep<'step>,
            next: NextStreamStep<'a, 'step>,
        ) -> HttpFuture<'a, AiResult<StepResult>> {
            Box::pin(async move {
                self.calls.fetch_add(1, Ordering::Relaxed);
                if step.prompt == "Stop fixture" {
                    return Ok(StepResult::stop());
                }
                if step.is_first_step() {
                    return next.run(step.with_tools(vec![self.lookup.clone()])?).await;
                }
                let finished = self.finished.clone();
                let step = step
                    .with_model("rewritten")
                    .with_max_tokens(Some(24))
                    .with_instructions("Use the fixture");
                Ok(next.run(step).await?.then(move |response| {
                    assert_eq!(response.text.as_deref(), Some("streamed"));
                    finished.fetch_add(1, Ordering::Relaxed);
                }))
            })
        }
    }

    let (url, requests) = http_fixture(
        "v1", "chat/completions", "authorization", "Bearer fixture-key",
        vec![
            ("text/event-stream", format!("data: {}\n\ndata: [DONE]\n\n", json!({
                "choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_fixture","type":"function",
                    "function":{"name":"lookup","arguments":"{\"sku\":\"demo\"}"}}]},
                    "finish_reason":"tool_calls"}]
            }))),
            ("text/event-stream", "data: {\"choices\":[{\"delta\":{\"content\":\"streamed\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".into()),
        ],
    ).await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/stream-middleware", || async {
                    let middleware = Arc::new(Rewrite {
                        calls: AtomicUsize::new(0),
                        finished: Arc::new(AtomicUsize::new(0)),
                        lookup: Arc::new(Lookup(AtomicUsize::new(0))),
                    });
                    let prompt = agent("Original instructions")
                        .with_max_steps(2)
                        .with_middleware(vec![middleware.clone()]);
                    for (input, expected) in [("Send fixture", "streamed"), ("Stop fixture", "")] {
                        let mut stream = prompt.stream(input).await.unwrap().into_stream();
                        let mut text = String::new();
                        while let Some(event) = stream.next().await {
                            if let StreamEventData::TextDelta { delta, .. } = event.unwrap().data {
                                text.push_str(&delta);
                            }
                        }
                        assert_eq!(text, expected);
                    }
                    assert_eq!(middleware.calls.load(Ordering::Relaxed), 3);
                    assert_eq!(middleware.finished.load(Ordering::Relaxed), 1);
                    assert_eq!(middleware.lookup.0.load(Ordering::Relaxed), 1);
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=deepseek\nDEEPSEEK_URL={url}\nDEEPSEEK_API_KEY=fixture-key\nDEEPSEEK_MODEL=default-model\n"
        ),
    )?;
    app.get("/stream-middleware").await?.assert_ok();
    let requests = requests.await?;
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0]["tools"][0]["function"]["name"], "lookup");
    assert!(requests[1].get("tools").is_none());
    assert_eq!(requests[1]["model"], "rewritten");
    assert_eq!(requests[1]["max_tokens"], 24);
    assert_eq!(requests[1]["messages"][0]["content"], "Use the fixture");
    assert_eq!(requests[1]["messages"][1]["content"], "Send fixture");
    assert_eq!(requests[1]["messages"][3]["tool_call_id"], "call_fixture");
    Ok(())
}

#[tokio::test]
async fn middleware_side_effects_are_not_replayed_on_provider_failure() -> TestResult {
    use openrust_ai::{PendingStep, Stop};
    use std::sync::Mutex;

    let (url, calls) = http_fixture_with_status(
        "v1",
        "chat/completions",
        "authorization",
        "Bearer fixture-key",
        vec![(503, "application/json", "{}".into()); 2],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/middleware-failure", || async {
                    let observed = Arc::new(Mutex::new(Vec::new()));
                    let recorded = observed.clone();
                    let middleware = Stop::when(move |step: &PendingStep<'_>| {
                        assert_eq!(step.provider, "deepseek");
                        assert_eq!(step.number, 0);
                        recorded.lock().unwrap().push(step.invocation_id.to_owned());
                        false
                    });
                    let prompt = agent("")
                        .with_middleware(vec![Arc::new(middleware)])
                        .with_providers([
                            ProviderTarget::new("deepseek"),
                            ProviderTarget::new("unconfigured"),
                        ]);
                    assert_eq!(
                        prompt.prompt("Buffered fixture").await.unwrap_err(),
                        AiError::ProviderOverloaded(503)
                    );
                    assert!(matches!(
                        prompt.stream("Streaming fixture").await,
                        Err(AiError::ProviderOverloaded(503))
                    ));
                    let ids = observed.lock().unwrap();
                    assert_eq!(ids.len(), 2);
                    assert!(ids.iter().all(|id| id.len() == 26));
                    assert_ne!(ids[0], ids[1]);
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!("DEEPSEEK_URL={url}\nDEEPSEEK_API_KEY=fixture-key\nDEEPSEEK_MODEL=fixture\n"),
    )?;
    app.get("/middleware-failure").await?.assert_ok();
    let calls = calls.await?;
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0]["messages"][0]["content"], "Buffered fixture");
    assert_eq!(calls[1]["messages"][0]["content"], "Streaming fixture");
    assert_eq!(calls[1]["stream"], true);
    Ok(())
}

#[tokio::test]
async fn stop_middleware_preserves_completed_steps_and_usage() -> TestResult {
    use openrust_ai::{AgentMiddleware, NextStep, PendingStep, StepResponse, Stop};

    struct DiscardResponse;

    impl AgentMiddleware for DiscardResponse {
        fn handle<'a, 'step: 'a>(
            &'a self,
            step: PendingStep<'step>,
            next: NextStep<'a, 'step>,
        ) -> HttpFuture<'a, AiResult<StepResponse>> {
            Box::pin(async move {
                next.run(step).await?;
                Ok(StepResponse::stop())
            })
        }
    }

    let (url, calls) = fixture(
        "chat/completions",
        vec![
            json!({
            "model":"fixture-model",
            "choices":[{"finish_reason":"tool_calls","message":{
                "content":"looking up",
                "tool_calls":[{
                    "id":"call_fixture","type":"function",
                    "function":{"name":"lookup","arguments":"{\"sku\":\"demo\"}"}
                }]
            }}],
            "usage":{"prompt_tokens":11,"completion_tokens":4}
            }),
            json!({
                "model":"fixture-model",
                "choices":[{"finish_reason":"stop","message":{"content":"sent"}}],
                "usage":{"prompt_tokens":3,"completion_tokens":1}
            }),
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/stop", || async {
                    let stopped = agent("")
                        .with_middleware(vec![Arc::new(Stop::new(true))])
                        .prompt("This step must not reach the provider.")
                        .await
                        .unwrap();
                    assert!(stopped.text.is_empty());
                    assert!(stopped.steps.is_empty());
                    assert_eq!(stopped.usage.prompt_tokens.unwrap_or_default(), 0);
                    assert_eq!(stopped.usage.completion_tokens.unwrap_or_default(), 0);

                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let response = agent("")
                        .with_tools(vec![tool.clone()])
                        .with_middleware(vec![Arc::new(Stop::when(|step: &PendingStep<'_>| {
                            !step.is_first_step()
                        }))])
                        .with_max_steps(3)
                        .prompt("Check demo.")
                        .await
                        .unwrap();
                    assert_eq!(tool.0.load(Ordering::Relaxed), 1);
                    assert_eq!(response.text, "looking up");
                    assert_eq!(response.steps.len(), 1);
                    assert_eq!(response.steps[0].finish_reason, FinishReason::ToolCalls);
                    assert_eq!(response.tool_results[0].id, "call_fixture");
                    assert_eq!(response.usage.prompt_tokens, Some(11));
                    assert_eq!(response.usage.completion_tokens, Some(4));

                    let result = agent("")
                        .with_middleware(vec![Arc::new(DiscardResponse)])
                        .prompt("Do not discard a request that already ran.")
                        .await;
                    assert!(matches!(result, Err(AiError::InvalidResponse)));
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=deepseek\nDEEPSEEK_API_KEY=fixture-key\nDEEPSEEK_MODEL=default-model\nDEEPSEEK_URL={url}\n"
        ),
    )?;
    assert_eq!(app.get("/stop").await?.status(), StatusCode::OK);
    let requests = calls.await?;
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0]["messages"][0]["content"], "Check demo.");
    assert_eq!(
        requests[1]["messages"][0]["content"],
        "Do not discard a request that already ran."
    );
    Ok(())
}

#[tokio::test]
async fn sdk_openai_streams_execute_tools_and_continue_with_same_call() -> TestResult {
    assert_openai_stream_tool_replay("deepseek", "chat").await?;
    assert_openai_stream_tool_replay("minimax", "MiniMax-M3.1-Flash").await
}

async fn assert_openai_stream_tool_replay(provider: &str, model: &str) -> TestResult {
    fn continue_chat(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        let id = request.route("id").unwrap().to_owned();
        Box::pin(async move {
            let tool = Arc::new(Lookup(AtomicUsize::new(0)));
            let catalog = ChatCatalog(tool.clone());
            let response = catalog
                .r#continue(&id, ConversationParticipant::new("Customer", "account-a"))
                .prompt("Confirm the quantity.")
                .await
                .unwrap();
            assert_eq!(response.response.text, "confirmed");
            assert_eq!(tool.0.load(Ordering::Relaxed), 0);
            Ok(Response::empty(StatusCode::OK))
        })
    }

    let events = |values: Vec<Value>, chat: bool| {
        let mut text: String = values
            .iter()
            .map(|event| format!("data: {event}\n\n"))
            .collect();
        if chat {
            text.push_str("data: [DONE]\n\n");
        }
        ("text/event-stream", text)
    };
    let chat = vec![
        events(
            vec![
                json!({"choices":[{"delta":{"reasoning_content":"private "},"finish_reason":null}]}),
                json!({"choices":[{"delta":{"reasoning_content":"stream round","content":"Checking "},"finish_reason":null}]}),
                json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_fixture","type":"function","function":{"name":"lookup","arguments":"{\"sku\":"}}]},"finish_reason":null}]}),
                json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"demo\"}"}}]},"finish_reason":"tool_calls"}]}),
                json!({"choices":[],"usage":{"prompt_tokens":5,"completion_tokens":1}}),
            ],
            true,
        ),
        events(
            vec![
                json!({"choices":[{"delta":{"reasoning_content":"private closing "},"finish_reason":null}]}),
                json!({"choices":[{"delta":{"reasoning_content":"reasoning"},"finish_reason":null}]}),
                json!({"choices":[{"delta":{"content":"four remaining"},"finish_reason":"stop"}]}),
                json!({"choices":[],"usage":{"prompt_tokens":6,"completion_tokens":2}}),
            ],
            true,
        ),
        (
            "application/json",
            json!({"choices":[{"message":{"content":"confirmed"}}]}).to_string(),
        ),
        // 具备完整参数但缺少终止帧，应在执行工具前终止。
        events(
            vec![
                json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_fixture","type":"function","function":{"name":"lookup","arguments":"{\"sku\":\"demo\"}"}}]},"finish_reason":"tool_calls"}]}),
            ],
            false,
        ),
    ];
    let responses = vec![
        events(
            vec![
                json!({"type":"response.output_text.delta","delta":"Checking "}),
                json!({"type":"response.completed","response":{"status":"completed","output":[
                {"type":"message","content":[{"type":"output_text","text":"Checking "}]},
                {"type":"function_call","id":"fc_fixture","call_id":"call_fixture","name":"lookup","arguments":"{\"sku\":\"demo\"}"}
            ],"usage":{"input_tokens":5,"output_tokens":1}}}),
            ],
            false,
        ),
        events(
            vec![
                json!({"type":"response.output_text.delta","delta":"four remaining"}),
                json!({"type":"response.completed","response":{"status":"completed","output":[
                {"type":"message","content":[{"type":"output_text","text":"four remaining"}]}
            ],"usage":{"input_tokens":6,"output_tokens":2}}}),
            ],
            false,
        ),
    ];
    let (chat, chat_calls) = http_fixture(
        "v1",
        "chat/completions",
        "authorization",
        "Bearer fixture-key",
        chat,
    )
    .await;
    let (responses, response_calls) = http_fixture(
        "v1",
        "responses",
        "authorization",
        "Bearer fixture-key",
        responses,
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_migrations(MIGRATIONS)
            .with_config(|base, env| {
                let mut config = support::config(base, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                ai["providers"]["minimax"] = json!({
                    "driver":"openai-compatible",
                    "url":env.get_utf8("DEEPSEEK_URL")?,
                    "key_env":"DEEPSEEK_API_KEY",
                    "models":{"text":{"default":env.get_utf8("DEEPSEEK_MODEL")?}},
                });
                ai["conversations"]["generate_title"] = false.into();
                config.insert("ai".into(), ai);
                config.insert(
                    "database".into(),
                    json!({
                        "default":"sqlite",
                        "connections":{"sqlite":{"driver":"sqlite","database":":memory:"}},
                        "migrations":{"table":"migrations"},
                    }),
                );
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/chat-stream-tools", || async {
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let catalog = ChatCatalog(tool.clone());
                    let response = catalog
                        .for_participant(ConversationParticipant::new("Customer", "account-a"))
                        .stream("Check demo.")
                        .await
                        .unwrap();
                    let stream = response.response.then(move |_| {
                        assert_eq!(tool.0.load(Ordering::Relaxed), 1);
                    });
                    Ok::<_, HttpError>(
                        stream
                            .using_vercel_data_protocol(None)
                            .to_response()
                            .header(
                                "x-conversation-id".parse().unwrap(),
                                response.conversation_id.parse().unwrap(),
                            ),
                    )
                })?;
                Route::get("/chat-stream-tools/{id}", continue_chat)?;
                Route::get("/responses-stream-tools", || async {
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let response = agent("")
                        .with_tools(vec![tool])
                        .stream_with(
                            "Check demo.",
                            PromptOptions {
                                provider: Some("openai"),
                                ..PromptOptions::default()
                            },
                        )
                        .await
                        .unwrap();
                    Ok::<_, HttpError>(
                        response
                            .using_agent_user_interaction_protocol(None, None)
                            .to_response(),
                    )
                })?;
                Route::get("/interrupted-tool-stream", || async {
                    use futures_util::StreamExt;
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let mut response = agent("")
                        .with_tools(vec![tool.clone()])
                        .stream("Check demo.")
                        .await
                        .unwrap()
                        .into_stream();
                    assert!(response.next().await.unwrap().is_ok());
                    assert!(matches!(
                        response.next().await,
                        Some(Err(openrust_ai::AiError::InvalidResponse))
                    ));
                    assert_eq!(tool.0.load(Ordering::Relaxed), 0);
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER={provider}\nDEEPSEEK_URL={chat}\nDEEPSEEK_MODEL={model}\nDEEPSEEK_API_KEY=fixture-key\nOPENAI_URL={responses}\nOPENAI_MODEL=response\nOPENAI_API_KEY=fixture-key\n"
        ),
    )?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let chat = app.get("/chat-stream-tools").await?;
    assert_eq!(chat.status(), StatusCode::OK);
    let chat_body = std::str::from_utf8(chat.streamed_content())?;
    assert!(chat_body.contains("\"type\":\"tool-input-available\""));
    assert!(chat_body.contains("\"type\":\"tool-output-available\""));
    assert!(chat_body.contains("four remaining") && chat_body.contains("\"totalTokens\":14"));
    assert!(!chat_body.contains("private stream round"));
    assert!(!chat_body.contains("private closing reasoning"));
    let id = chat.headers()["x-conversation-id"].to_str()?;
    app.get(&format!("/chat-stream-tools/{id}"))
        .await?
        .assert_ok();
    let responses = app.get("/responses-stream-tools").await?;
    assert_eq!(responses.status(), StatusCode::OK);
    let response_body = std::str::from_utf8(responses.streamed_content())?;
    assert!(
        response_body.contains("TOOL_CALL_START") && response_body.contains("TOOL_CALL_RESULT")
    );
    assert!(response_body.contains("\"toolCallId\":\"fc_fixture\""));
    assert!(response_body.contains("\"messageId\":\"call_fixture\""));
    assert!(
        response_body.contains("four remaining") && response_body.contains("\"totalTokens\":14")
    );
    assert_eq!(
        app.get("/interrupted-tool-stream").await?.status(),
        StatusCode::OK
    );
    let chat = chat_calls.await?;
    assert!(chat.iter().all(|request| request["model"] == model));
    assert_eq!(chat[0]["stream_options"]["include_usage"], true);
    assert_eq!(
        chat[1]["messages"][1]["reasoning_content"],
        "private stream round"
    );
    assert_eq!(chat[1]["messages"][2]["tool_call_id"], "call_fixture");
    assert_eq!(
        serde_json::from_str::<Value>(chat[1]["messages"][2]["content"].as_str().unwrap())?["quantity"],
        4
    );
    assert!(chat[2].get("stream").is_none());
    assert_eq!(chat[2]["messages"][1], chat[1]["messages"][1]);
    assert_eq!(chat[2]["messages"][2], chat[1]["messages"][2]);
    assert_eq!(chat[2]["messages"][3]["content"], "four remaining");
    assert_eq!(
        chat[2]["messages"][3]["reasoning_content"],
        "private closing reasoning"
    );
    let responses = response_calls.await?;
    assert_eq!(responses[1]["input"][2]["call_id"], "call_fixture");
    assert_eq!(responses[1]["input"][3]["call_id"], "call_fixture");
    assert_eq!(responses[1]["input"][3]["type"], "function_call_output");
    Ok(())
}

#[tokio::test]
async fn gemini_generate_content_reports_search_sources_and_usage() -> TestResult {
    use futures_util::StreamExt;

    let queries = json!(["first", "", "second"]);
    let sources = json!([
        {"web":{"uri":"https://example.test/first","title":"First"}},
        {"web":{"uri":"https://example.test/second","title":"Second"}}
    ]);
    let usage = json!({"promptTokenCount":4,"candidatesTokenCount":2});
    let (url, requests) =
        http_fixture(
            "v1beta",
            "models/gemini-fixture:generateContent",
            "x-goog-api-key",
            "fixture-key",
            vec![("application/json", json!({
            "candidates":[{"content":{"parts":[{"text":"grounded"}]},"finishReason":"STOP",
                "groundingMetadata":{"webSearchQueries":queries,"groundingChunks":sources}}],
            "usageMetadata":usage,
        }).to_string())],
        )
        .await;
    let (stream_url, stream_requests) = http_fixture(
        "v1beta",
        "models/gemini-fixture:streamGenerateContent?alt=sse",
        "x-goog-api-key",
        "fixture-key",
        vec![(
            "text/event-stream",
            [
                json!({"candidates":[{"content":{"parts":[{"text":"grounded"}]},
                "groundingMetadata":{"webSearchQueries":queries,"groundingChunks":[sources[0]]}}]}),
                json!({"candidates":[{"finishReason":"STOP",
                "groundingMetadata":{"webSearchQueries":queries,"groundingChunks":[sources[1]]}}]}),
                json!({"usageMetadata":usage}),
            ]
            .into_iter()
            .map(|frame| format!("data: {frame}\n\n"))
            .collect(),
        )],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|base, env| {
                let mut config = support::config(base, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                let mut stream = ai["providers"]["gemini"].clone();
                stream["url"] = json!(env.get_utf8("GEMINI_STREAM_URL")?);
                ai["providers"]["gemini-stream"] = stream;
                config.insert("ai".into(), ai);
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/gemini-grounding", || async {
                    let search = || ProviderTool::WebSearch {
                        allowed_domains: Vec::new(),
                    };
                    let bad = agent("").with_provider_options(
                        "gemini",
                        ProviderTool::options([ProviderTool::WebSearch {
                            allowed_domains: vec!["example.test".into()],
                        }]),
                    );
                    assert!(matches!(
                        bad.prompt("check").await,
                        Err(AiError::InvalidProviderOptions)
                    ));
                    let response = agent("")
                        .with_provider_options("gemini", ProviderTool::options([search()]))
                        .prompt("check")
                        .await
                        .unwrap();
                    assert_eq!(response.text, "grounded");
                    assert_eq!(response.usage.server_tool_calls, Some(2));
                    assert_eq!(response.usage.cost_in_usd_ticks, None);
                    assert_eq!(response.citations.len(), 2);
                    let result = &response.steps[0].provider_tool_results[0];
                    assert_eq!(result.kind, "google_search");
                    assert_eq!(
                        result.search_results,
                        Some(json!({"queries":["first","second"]}))
                    );
                    assert_eq!(
                        result.browser_results.as_ref().unwrap()[1]["title"],
                        "Second"
                    );

                    let mut events = agent("")
                        .with_provider_options("gemini-stream", ProviderTool::options([search()]))
                        .stream_with(
                            "check",
                            PromptOptions {
                                provider: Some("gemini-stream"),
                                ..Default::default()
                            },
                        )
                        .await
                        .unwrap()
                        .into_stream();
                    let mut results = Vec::new();
                    let mut citations = Vec::new();
                    let mut usage = None;
                    while let Some(event) = events.next().await {
                        match event.unwrap().data {
                            StreamEventData::Citation { citation, .. } => citations.push(citation),
                            StreamEventData::ProviderToolResult { result } => results.push(result),
                            StreamEventData::StreamEnd {
                                usage: reported, ..
                            } => usage = Some(reported),
                            _ => {}
                        }
                    }
                    assert_eq!(results.as_slice(), std::slice::from_ref(result));
                    assert_eq!(citations, response.citations);
                    assert_eq!(usage, Some(response.usage));
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=gemini\nGEMINI_URL={url}\nGEMINI_STREAM_URL={stream_url}\nGEMINI_MODEL=gemini-fixture\nGEMINI_API_KEY=fixture-key\n"
        ),
    )?;
    app.get("/gemini-grounding").await?.assert_ok();
    for request in [requests.await?, stream_requests.await?] {
        assert_eq!(request.len(), 1);
        assert_eq!(request[0]["tools"], json!([{"googleSearch":{}}]));
    }
    Ok(())
}

#[tokio::test]
async fn sdk_gemini_usage_only_frames_and_incomplete_tool_steps() -> TestResult {
    use futures_util::StreamExt;

    const TERMINAL_ERRORS: [(&str, u16, AiError); 3] = [
        (
            "UNAUTHENTICATED",
            401,
            AiError::ProviderAuthenticationFailed,
        ),
        ("PERMISSION_DENIED", 403, AiError::ProviderStatus(403)),
        ("INVALID_ARGUMENT", 400, AiError::ProviderStatus(400)),
    ];
    let tool = json!({
        "candidates":[{"content":{"parts":[
            {"text":"Checking"},
            {"functionCall":{"id":"call_fixture","name":"lookup","args":{"sku":"demo"}}}
        ]},"groundingMetadata":{"webSearchQueries":["fixture query"],
            "groundingChunks":[{"web":{"uri":"https://example.test/first","title":"Planning"}}]}}]
    });
    let sse = |frames: &[Value]| {
        (
            "text/event-stream",
            frames
                .iter()
                .map(|frame| format!("data: {frame}\n\n"))
                .collect::<String>(),
        )
    };
    let (url, calls) = http_fixture(
        "v1beta",
        "models/gemini-fixture:streamGenerateContent?alt=sse",
        "x-goog-api-key",
        "fixture-key",
        [
            sse(&[
                tool.clone(),
                json!({"candidates":[{"finishReason":"STOP","groundingMetadata":{
                    "groundingChunks":[{"web":{"uri":"https://example.test/first","title":"Duplicate"}}]
                }}]}),
                json!({"usageMetadata":{"promptTokenCount":4,"candidatesTokenCount":2}}),
            ]),
            sse(&[
                json!({"candidates":[{"content":{"parts":[{"text":"four remaining"}]},"finishReason":"STOP"}]}),
                json!({"usageMetadata":{"promptTokenCount":5,"candidatesTokenCount":3}}),
            ]),
            sse(std::slice::from_ref(&tool)),
            {
                let mut interrupted = sse(&[tool, json!({"candidates":[{"finishReason":"STOP"}]})]);
                interrupted.1.push_str("event: error\ndata: [DONE]\n\n");
                interrupted
            },
            sse(&[json!({"error":{"code":503,"status":"UNAVAILABLE","message":"private Gemini detail"}})]),
            sse(&[json!({"error":{"code":429,"status":"RESOURCE_EXHAUSTED","message":"private Gemini detail"}})]),
            sse(&[json!({"error":{"code":503,"status":"UNAVAILABLE"}})]),
            sse(&[json!({"error":{"code":429,"status":"RESOURCE_EXHAUSTED"}})]),
        ]
        .into_iter()
        .chain(TERMINAL_ERRORS.iter().flat_map(|(status, code, _)| {
            let reply = sse(&[json!({"error":{"code":code,"status":status,"message":"private Gemini detail"}})]);
            [reply.clone(), reply]
        }))
        .collect(),
    ).await;
    let mut backup =
        sse(&[json!({"choices":[{"delta":{"content":"backup"},"finish_reason":"stop"}]})]);
    backup.1.push_str("data: [DONE]\n\n");
    let (backup_url, backup_calls) = http_fixture(
        "v1",
        "chat/completions",
        "authorization",
        "Bearer fixture-key",
        vec![backup.clone(), backup],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/gemini-stream-tools", || async {
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let response = agent("")
                        .with_provider_options(
                            "gemini",
                            ProviderTool::options([ProviderTool::WebSearch {
                                allowed_domains: Vec::new(),
                            }]),
                        )
                        .with_tools(vec![tool])
                        .stream("Check demo.")
                        .await
                        .unwrap();
                    Ok::<_, HttpError>(response.using_vercel_data_protocol(None).to_response())
                })?;
                Route::get("/gemini-stream-errors", || async {
                    for (with_tools, expected) in [
                        (false, AiError::ProviderOverloaded(503)),
                        (true, AiError::ProviderRateLimited),
                    ] {
                        let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                        let mut prompt = agent("");
                        if with_tools {
                            prompt = prompt.with_tools(vec![tool.clone()]);
                        }
                        let mut events = prompt.stream("Fixture").await.unwrap().into_stream();
                        let error = loop {
                            match events.next().await.expect("应收到流式错误") {
                                Ok(_) => {}
                                Err(error) => break error,
                            }
                        };
                        assert_eq!(error, expected);
                        assert!(!error.to_string().contains("private Gemini detail"));
                        assert!(events.next().await.is_none());
                        assert_eq!(tool.0.load(Ordering::Relaxed), 0);
                    }
                    "verified"
                })?;
                Route::get("/gemini-incomplete-tools", || async {
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let mut events = agent("")
                        .with_tools(vec![tool.clone()])
                        .stream("Check demo.")
                        .await
                        .unwrap()
                        .into_stream();
                    let mut interrupted = false;
                    while let Some(event) = events.next().await {
                        if matches!(event, Err(openrust_ai::AiError::InvalidResponse)) {
                            interrupted = true;
                            break;
                        }
                        assert!(event.is_ok());
                    }
                    assert!(interrupted);
                    assert_eq!(tool.0.load(Ordering::Relaxed), 0);
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Route::get("/gemini-terminal-errors", || async {
                    for (_, _, expected) in TERMINAL_ERRORS {
                        for with_tools in [false, true] {
                            let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                            let mut prompt = agent("").with_providers([
                                ProviderTarget::new("gemini"),
                                ProviderTarget::new("unconfigured"),
                            ]);
                            if with_tools {
                                prompt = prompt.with_tools(vec![tool.clone()]);
                            }
                            let result = prompt.stream("Fixture").await;
                            let error = result.err().expect("首帧错误应直接返回");
                            assert_eq!(error, expected);
                            assert!(!error.to_string().contains("private Gemini detail"));
                            assert_eq!(tool.0.load(Ordering::Relaxed), 0);
                        }
                    }
                    "verified"
                })?;
                Route::get("/gemini-stream-fallback", || async {
                    for with_tools in [false, true] {
                        let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                        let mut prompt = agent("").with_providers([
                            ProviderTarget::new("gemini"),
                            ProviderTarget::new("deepseek"),
                        ]);
                        if with_tools {
                            prompt = prompt.with_tools(vec![tool.clone()]);
                        }
                        let mut events = prompt.stream("Fixture").await.unwrap().into_stream();
                        let mut text = String::new();
                        let mut starts = Vec::new();
                        while let Some(event) = events.next().await {
                            match event.unwrap().data {
                                StreamEventData::TextDelta { delta, .. } => text.push_str(&delta),
                                StreamEventData::StreamStart { provider, .. } => {
                                    starts.push(provider)
                                }
                                _ => {}
                            }
                        }
                        assert_eq!(text, "backup");
                        assert_eq!(starts, ["deepseek"]);
                        assert_eq!(tool.0.load(Ordering::Relaxed), 0);
                    }
                    "verified"
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_PROVIDER=gemini\nGEMINI_URL={url}\nGEMINI_MODEL=gemini-fixture\nGEMINI_API_KEY=fixture-key\nDEEPSEEK_URL={backup_url}\nDEEPSEEK_MODEL=fixture\nDEEPSEEK_API_KEY=fixture-key\n"
        ),
    )?;
    let response = app.get("/gemini-stream-tools").await?;
    assert_eq!(response.status(), StatusCode::OK);
    let body = std::str::from_utf8(response.streamed_content())?;
    assert!(body.contains("four remaining") && body.contains("\"totalTokens\":14"));
    assert_eq!(body.matches("\"type\":\"source-url\"").count(), 1);
    assert!(body.contains("\"url\":\"https://example.test/first\""));
    for _ in 0..2 {
        app.get("/gemini-incomplete-tools").await?.assert_ok();
    }
    app.get("/gemini-stream-errors").await?.assert_ok();
    app.get("/gemini-stream-fallback").await?.assert_ok();
    app.get("/gemini-terminal-errors").await?.assert_ok();
    let calls = calls.await?;
    assert_eq!(calls.len(), 14);
    let backup_calls = backup_calls.await?;
    assert_eq!(backup_calls.len(), 2);
    for call in backup_calls {
        assert_eq!(call["messages"][0]["content"], "Fixture");
    }
    assert_eq!(
        calls[1]["contents"][2]["parts"][0]["functionResponse"]["id"],
        "call_fixture"
    );
    for call in &calls[..2] {
        assert_eq!(call["tools"][0], json!({"googleSearch":{}}));
        assert_eq!(
            call["tools"][1]["functionDeclarations"][0]["name"],
            "lookup"
        );
    }
    assert!(calls[1]["contents"][1].get("executed_tools").is_none());
    Ok(())
}

#[tokio::test]
async fn sdk_tools_fail_over_before_execution_and_never_replay() -> TestResult {
    use futures_util::StreamExt;

    let unavailable = (503, "application/json", String::from("{}"));
    let tool_frame = json!({
        "choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_fixture","type":"function",
            "function":{"name":"lookup","arguments":json!({"sku":"demo"}).to_string()}}]},
            "finish_reason":"tool_calls"}]
    });
    let tool_stream = format!("data: {tool_frame}\n\ndata: [DONE]\n\n");
    let buffered_call = json!({
        "choices":[{"message":{"tool_calls":[{"id":"call_fixture","type":"function",
            "function":{"name":"lookup","arguments":json!({"sku":"demo"}).to_string()}}]},
            "finish_reason":"tool_calls"}]
    });
    let (openai, openai_requests) = http_fixture_with_status(
        "v1",
        "responses",
        "authorization",
        "Bearer fixture-key",
        vec![
            (200, "text/event-stream", "event: error\ndata: {\"type\":\"error\",\"code\":\"rate_limit_exceeded\",\"message\":\"private upstream detail\"}\n\n".into()),
            (200, "text/event-stream", "event: error\ndata: {\"type\":\"error\",\"code\":\"insufficient_quota\",\"message\":\"private upstream detail\"}\n\n".into()),
            unavailable.clone(),
        ],
    )
    .await;
    let (deepseek, deepseek_requests) = http_fixture_with_status(
        "v1",
        "chat/completions",
        "authorization",
        "Bearer fixture-key",
        vec![
            (200, "text/event-stream", tool_stream.clone()),
            unavailable.clone(),
            (200, "text/event-stream", tool_stream),
            unavailable.clone(),
            (200, "application/json", buffered_call.to_string()),
            unavailable,
        ],
    )
    .await;
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|base, env| {
                let mut config = support::config(base, env)?;
                let mut ai = openrust_ai::default_config(env)?;
                for provider in ["openai", "deepseek"] {
                    ai["providers"][provider]["forward_usage_context"] = true.into();
                }
                config.insert("ai".into(), ai);
                Ok(config)
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/buffered-tool-failover", || async {
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let error = agent("")
                        .with_tools(vec![tool.clone()])
                        .with_providers([
                            ProviderTarget::new("openai"),
                            ProviderTarget::new("deepseek"),
                            ProviderTarget::new("unconfigured"),
                        ])
                        .prompt("Check demo.")
                        .await
                        .unwrap_err();
                    assert_eq!(error, AiError::ProviderOverloaded(503));
                    assert_eq!(tool.0.load(Ordering::Relaxed), 1);
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Route::get("/tool-failover", || async {
                    let tool = Arc::new(Lookup(AtomicUsize::new(0)));
                    let mut events = agent("")
                        .with_tools(vec![tool.clone()])
                        .with_providers([
                            ProviderTarget::new("openai"),
                            ProviderTarget::new("deepseek"),
                            ProviderTarget::new("unconfigured"),
                        ])
                        .stream("Check demo.")
                        .await
                        .unwrap()
                        .into_stream();
                    let mut results = 0;
                    let terminal_error = loop {
                        match events.next().await.expect("工具续轮应返回失败") {
                            Ok(event) => match event.data {
                                StreamEventData::StreamStart { provider, .. } => {
                                    assert_eq!(provider, "deepseek")
                                }
                                StreamEventData::ToolResult { .. } => results += 1,
                                _ => {}
                            },
                            Err(error) => break error,
                        }
                    };
                    assert_eq!(terminal_error, AiError::ProviderOverloaded(503));
                    assert_eq!(results, 1);
                    assert_eq!(tool.0.load(Ordering::Relaxed), 1);
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "OPENAI_URL={openai}\nOPENAI_MODEL=primary\nOPENAI_API_KEY=fixture-key\nDEEPSEEK_URL={deepseek}\nDEEPSEEK_MODEL=backup\nDEEPSEEK_API_KEY=fixture-key\n"
        ),
    )?;
    for _ in 0..2 {
        assert_eq!(app.get("/tool-failover").await?.status(), StatusCode::OK);
    }
    assert_eq!(
        app.get("/buffered-tool-failover").await?.status(),
        StatusCode::OK
    );
    let attempts = openai_requests.await?;
    assert_eq!(attempts.len(), 3);
    assert!(attempts.iter().all(|attempt| attempt["model"] == "primary"));
    let backup = deepseek_requests.await?;
    assert_eq!(backup.len(), 6);
    assert!(backup.iter().all(|attempt| attempt["model"] == "backup"));
    let mut ids = std::collections::HashSet::new();
    for (primary, backup) in attempts.iter().zip(backup.as_chunks::<2>().0.iter()) {
        let context = &primary["fixture_usage_context"];
        let invocation = context[openrust_ai::INVOCATION_HEADER].as_str().unwrap();
        assert_eq!(invocation.len(), 26);
        assert!(ids.insert(invocation));
        assert_eq!(context[openrust_ai::MODEL_TURN_HEADER], "0");
        assert_eq!(&backup[0]["fixture_usage_context"], context);
        assert_eq!(
            backup[1]["fixture_usage_context"][openrust_ai::INVOCATION_HEADER],
            invocation
        );
        assert_eq!(
            backup[1]["fixture_usage_context"][openrust_ai::MODEL_TURN_HEADER],
            "1"
        );
    }
    for continuation in [&backup[1], &backup[3], &backup[5]] {
        let tool_output = continuation["messages"].as_array().unwrap().last().unwrap()["content"]
            .as_str()
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(tool_output)?,
            json!({"sku":"demo","quantity":4})
        );
    }
    Ok(())
}
