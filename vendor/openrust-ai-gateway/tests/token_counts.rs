use std::{error::Error, fs, time::Duration};

use openrust::{
    http::{Body, StatusCode},
    testing::TestApp,
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

type TestError = Box<dyn Error + Send + Sync>;

const OPTIONAL_PATHS: &[(&str, &str)] = &[
    ("GET", "/models"),
    ("GET", "/models/public"),
    ("POST", "/chat/completions"),
    ("GET", "/responses"),
    ("POST", "/responses"),
    ("POST", "/responses/input_tokens"),
    ("POST", "/responses/compact"),
    ("POST", "/responses/response/cancel"),
    ("POST", "/embeddings"),
    ("POST", "/messages/count_tokens"),
    ("POST", "/images/generations"),
    ("POST", "/images/edits"),
    ("POST", "/images/generations/async"),
    ("POST", "/images/edits/async"),
    ("GET", "/images/tasks/task"),
    ("GET", "/images/tasks/task/files/0"),
    ("POST", "/videos"),
    ("POST", "/videos/generations"),
    ("POST", "/videos/edits"),
    ("POST", "/videos/extensions"),
    ("GET", "/videos/task"),
    ("GET", "/videos/task/content"),
    ("GET", "/videos/generations/task"),
    ("GET", "/videos/generations/task/content"),
    ("GET", "/videos/edits/task"),
    ("GET", "/videos/edits/task/content"),
    ("GET", "/videos/extensions/task"),
    ("GET", "/videos/extensions/task/content"),
    ("POST", "/contents/generations/tasks"),
    ("GET", "/contents/generations/tasks/task"),
    ("DELETE", "/contents/generations/tasks/task"),
    ("POST", "/tts"),
    ("POST", "/stt"),
    ("GET", "/custom-voices"),
    ("POST", "/custom-voices"),
    ("GET", "/custom-voices/voice"),
    ("PATCH", "/custom-voices/voice"),
    ("DELETE", "/custom-voices/voice"),
    ("GET", "/custom-voices/voice/audio"),
    ("GET", "/realtime"),
    ("POST", "/web_search"),
    ("POST", "/x_search"),
    ("POST", "/alpha/search"),
];

fn app<const ALIASES: bool>() -> Result<TestApp, TestError> {
    TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|base,env| {
            let mut gateway=openrust_ai_gateway::default_config(env)?;
            gateway["unversioned_paths"]=ALIASES.into();
            gateway["models"]=json!({
                "openai-public":{"provider":"openai","model":"openai-private"},
                "claude-public":{"provider":"anthropic","model":"claude-private"},
                "bedrock-public":{"provider":"bedrock","model":"aws-private","endpoints":["messages/count_tokens","responses/input_tokens"]},
                "hidden":{"provider":"deepseek","model":"hidden"},
            });
            gateway["keys"]=json!({
                "caller":{"key_env":"CALLER_KEY","models":["openai-public","claude-public"],"requests_per_minute":3},
                "bedrock":{"key_env":"BEDROCK_CALLER_KEY","models":["bedrock-public"]},
            });
            if env.get("COUNT_FALLBACK_FIXTURE").is_some() {
                gateway["models"]["openai-public"] = json!({"provider":"deepseek","model":"generation-only",
                    "fallbacks":[{"provider":"openai","model":"openai-private"}]});
                gateway["models"]["groq-generation"] = json!({"provider":"groq","model":"fixture"});
                gateway["models"]["openrouter-generation"] =
                    json!({"provider":"openrouter","model":"fixture"});
                gateway["models"]["cohere-chat-generation"] =
                    json!({"provider":"cohere-chat","model":"fixture","allow_text_token_count":true});
                for provider in ["qwen", "tencent", "qianfan"] {
                    gateway["models"][format!("{provider}-generation")] =
                        json!({"provider":provider,"model":"fixture","allow_text_token_count":true});
                }
                gateway["keys"]["generation"] = json!({"key_env":"GENERATION_ONLY_KEY",
                    "models":["hidden","groq-generation","openrouter-generation","cohere-chat-generation",
                        "qwen-generation","tencent-generation","qianfan-generation"]});
                gateway["groups"]["count-generation-only"] =
                    json!({"models":["openai-public"],"providers":["deepseek"]});
                gateway["keys"]["count-restricted"] =
                    json!({"key_env":"COUNT_RESTRICTED_KEY","group":"count-generation-only"});
                gateway["keys"]["count-validation"] =
                    json!({"key_env":"COUNT_VALIDATION_KEY","models":["openai-public","claude-public"]});
            }
            if env.get("OLLAMA_COUNT_FIXTURE").is_some() {
                gateway["models"]["ollama-count"] = json!({"provider":"ollama","model":"fixture",
                    "allow_text_token_count":true,"endpoints":["messages/count_tokens","responses/input_tokens"]});
            }
            if env.get("GEMINI_CALLER_KEY").is_some() {
                gateway["models"]["gemini-public"] = json!({
                    "provider":"gemini","model":"gemini-private",
                    "endpoints":["messages/count_tokens","responses/input_tokens"]
                });
                gateway["keys"]["gemini"] =
                    json!({"key_env":"GEMINI_CALLER_KEY","models":["gemini-public"]});
            }
            if env.get("GEMINI_CACHE_COUNT_PEER").is_some() {
                gateway["models"]["gemini-public"]["gemini_cached_contents"] = true.into();
                gateway["models"]["gemini-public"]["endpoints"] =
                    json!(["generateContent", "countTokens"]);
                let model = gateway["models"]["gemini-public"].clone();
                gateway["models"] = json!({"gemini-public":model,"gemini-other":model});
                gateway["keys"] = json!({
                    "gemini":{"key_env":"GEMINI_CALLER_KEY","models":["gemini-public","gemini-other"]},
                    "gemini-peer":{"key_env":"GEMINI_CACHE_COUNT_PEER","models":["gemini-public"]}
                });
                gateway["usage"] = json!({"enabled":true,"connection":"fixture"});
                let rates = json!({"currency":"USD","input":"1000","output":"2000"});
                gateway["billing"] = json!({"enabled":true,"reconciliation":true,"version":"cache-count-fixture",
                    "upstream":{"gemini":{"gemini-private":rates}},
                    "downstream":{"gemini-public":rates,"gemini-other":rates}
                });
            }
            if env.get("AZURE_COUNT_KEY").is_some() {
                gateway["models"]["azure-count"] =
                    json!({"provider":"azure","model":"private-deployment"});
                gateway["keys"]["azure-count"] =
                    json!({"key_env":"AZURE_COUNT_KEY","models":["azure-count"]});
            }
            if env.get("MISTRAL_CALLER_KEY").is_some() {
                gateway["models"]["mistral-public"] = json!({
                    "provider":"mistral","model":"mistral-private",
                    "fallbacks":[{"provider":"openai","model":"openai-count-fixture"}],
                    "endpoints":["messages/count_tokens","responses/input_tokens"]
                });
                gateway["keys"]["mistral"] =
                    json!({"key_env":"MISTRAL_CALLER_KEY","models":["mistral-public"]});
            }
            if env.get("XAI_COUNT_KEY").is_some() {
                gateway["models"]["xai-literal"] = json!({
                    "provider":"xai","model":"grok-fixture","allow_text_token_count":true,
                    "endpoints":["messages/count_tokens","responses/input_tokens"]
                });
                gateway["models"]["xai-default"] = json!({"provider":"xai","model":"grok-fixture"});
                gateway["models"]["xai-with-native-count-fallback"] = json!({
                    "provider":"xai","model":"grok-fixture","allow_text_token_count":true,
                    "fallbacks":[{"provider":"openai","model":"openai-count-fixture"}],
                    "endpoints":["messages/count_tokens","responses/input_tokens"]
                });
                gateway["keys"]["xai"] = json!({"key_env":"XAI_COUNT_KEY",
                    "models":["xai-literal","xai-default","xai-with-native-count-fallback"]});
            }
            if env.get("ARK_COUNT_KEY").is_some() {
                gateway["models"]["ark-count"] = json!({"provider":"ark","model":"ark-private",
                    "allow_text_token_count":true,"endpoints":["messages/count_tokens","responses/input_tokens"]});
                gateway["models"]["ark-default"] = json!({"provider":"ark","model":"ark-private"});
                gateway["keys"]["ark-count"] = json!({"key_env":"ARK_COUNT_KEY",
                    "models":["ark-count","ark-default"]});
            }
            if env.get("KIMI_COUNT_KEY").is_some() {
                gateway["models"]["kimi-count"] = json!({
                    "provider":"kimi","model":"kimi-k3.1-pro","allow_text_token_count":true,
                    "endpoints":["messages/count_tokens","responses/input_tokens"]
                });
                gateway["models"]["kimi-default"] = json!({"provider":"kimi","model":"kimi-k3.1-pro"});
                gateway["keys"]["kimi"] = json!({"key_env":"KIMI_COUNT_KEY","models":["kimi-count","kimi-default"]});
            }
            if env.get("GLM_COUNT_KEY").is_some() {
                gateway["models"]["glm-count"] = json!({
                    "provider":"glm","model":"glm-5.3","allow_text_token_count":true,
                    "endpoints":["messages/count_tokens","responses/input_tokens"]
                });
                gateway["models"]["glm-image-count"] = json!({
                    "provider":"glm","model":"glm-4.6v","allow_text_token_count":true,
                    "endpoints":["messages/count_tokens","responses/input_tokens"]
                });
                gateway["keys"]["glm"] =
                    json!({"key_env":"GLM_COUNT_KEY","models":["glm-count","glm-image-count"]});
            }
            if env.get("QWEN_COUNT_KEY").is_some() {
                gateway["models"]["qwen-count"] = json!({
                    "provider":"qwen","model":"qwen-plus","allow_text_token_count":true,
                    "endpoints":["messages/count_tokens","responses/input_tokens"]
                });
                gateway["keys"]["qwen-count"] =
                    json!({"key_env":"QWEN_COUNT_KEY","models":["qwen-count"]});
            }
            if env.get("COHERE_COUNT_KEY").is_some() {
                gateway["models"]["cohere-count"] = json!({"provider":"cohere","model":"command-fixture",
                    "allow_text_token_count":true,"endpoints":["messages/count_tokens","responses/input_tokens"]});
                gateway["keys"]["cohere"] = json!({"key_env":"COHERE_COUNT_KEY","models":["cohere-count"]});
            }
            if env.get("VERTEX_COUNT_URL").is_some() {
                gateway["models"] = json!({"vertex-count":{"provider":"vertex","model":"gemini-fixture",
                    "endpoints":["messages/count_tokens","responses/input_tokens","countTokens"]}});
                gateway["keys"] = json!({"vertex":{"key_env":"VERTEX_COUNT_KEY","models":["vertex-count"]}});
            }
            let mut values = std::collections::BTreeMap::from([
                ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                ("ai_gateway".into(),gateway),
                ("cache".into(),json!({"default":"array","stores":{"array":{"driver":"array"}}})),
                ("logging".into(),json!({"default":"usage","channels":{"usage":{"driver":"single","path":base.join("usage.log"),"formatter":"json"}}})),
            ]);
            if let Some(url) = env.get("VERTEX_COUNT_URL") {
                values.insert("ai".into(), json!({"providers":{"vertex":{"driver":"vertex","url":url,
                    "project":"fixture-project","location":"us-central1",
                    "storage_prefix":"gs://fixture-bucket/count/","key_env":"VERTEX_COUNT_TOKEN"}}}));
            }
            if let Some(url) = env.get("MINIMAX_COUNT_URL") {
                values.insert("ai".into(), json!({"providers":{"minimax-responses":{
                    "driver":"openai","url":url,"key_env":"MINIMAX_API_KEY"
                }}}));
                let gateway = values.get_mut("ai_gateway").unwrap();
                gateway["models"] = json!({"minimax-count":{
                    "provider":"minimax-responses","model":"MiniMax-M3.1-Flash",
                    "endpoints":["messages/count_tokens","responses/input_tokens"]
                }});
                gateway["keys"] =
                    json!({"minimax":{"key_env":"MINIMAX_COUNT_KEY","models":["minimax-count"]}});
            }
            if env.get("GEMINI_CACHE_COUNT_PEER").is_some() {
                let connection = match (env.get("TEST_POSTGRES_URL"), env.get("TEST_MYSQL_URL")) {
                    (Some(url), _) => json!({"driver":"pgsql","url":url}),
                    (_, Some(url)) => json!({"driver":"mysql","url":url}),
                    _ => json!({"driver":"sqlite","database":base.join("gemini-count.sqlite")}),
                };
                values.insert("database".into(),json!({"default":"fixture","connections":{
                    "fixture":connection
                }}));
            }
            if env.get("MEDIA_ALIAS_FIXTURE") == Some("true") {
                let gateway = values.get_mut("ai_gateway").unwrap();
                gateway["usage"] = json!({"enabled":true,"connection":"fixture"});
                gateway["image_tasks_disk"] = json!("local");
                values.insert("database".into(),json!({"default":"fixture","connections":{
                    "fixture":{"driver":"sqlite","database":base.join("media-alias.sqlite")}
                }}));
                values.insert("filesystems".into(),json!({"default":"local","disks":{
                    "local":{"driver":"local","root":base.join("media")}
                }}));
            }
            if env.get("BEDROCK_COUNT_BUDGET").is_some() {
                let gateway = values.get_mut("ai_gateway").unwrap();
                let budget = json!({"currency":"USD","daily_limit":"0.01","max_output_tokens":1});
                gateway["groups"]["count"] = json!({"models":["bedrock-public"],
                    "budget":budget,"quota":{"output_tokens_per_day":1,"max_output_tokens":1}});
                gateway["keys"]["bedrock"]["group"] = "count".into();
                gateway["accounts"]["bedrock"]["budget"] = budget;
                gateway["usage"] = json!({"enabled":true,"connection":"fixture"});
                gateway["billing"] = json!({"enabled":true,"reconciliation":true,"version":"fixture"});
                values.insert("database".into(),json!({"default":"fixture","connections":{
                    "fixture":{"driver":"sqlite","database":base.join("count.sqlite")}
                }}));
            }
            Ok(values)
        })
    })
}

#[tokio::test]
async fn versionless_paths_follow_the_switch_and_keep_versioned_authentication()
-> Result<(), TestError> {
    let mut enabled = app::<true>()?;
    let mut disabled = app::<false>()?;
    for context in [&enabled, &disabled] {
        fs::write(
            context.root().join(".env.testing"),
            "AI_GATEWAY_ENABLED=true\nCALLER_KEY=caller-fixture\nBEDROCK_CALLER_KEY=bedrock-fixture\nMEDIA_ALIAS_FIXTURE=true\n",
        )?;
    }
    let mut routes_by_switch = Vec::new();
    for context in [&mut enabled, &mut disabled] {
        let listing = context.artisan(["route:list", "--json"]).await;
        listing.assert_successful();
        routes_by_switch.push(serde_json::from_str::<Vec<Value>>(&listing.stdout)?);
    }
    for &(method, path) in OPTIONAL_PATHS {
        let registered = |routes: &[Value], uri: &str| {
            routes.iter().any(|route| {
                let Some(pattern) = route["uri"].as_str() else {
                    return false;
                };
                route["method"]
                    .as_str()
                    .is_some_and(|methods| methods.split('|').any(|verb| verb == method))
                    && pattern.trim_start_matches('/').split('/').count()
                        == uri.trim_start_matches('/').split('/').count()
                    && pattern
                        .trim_start_matches('/')
                        .split('/')
                        .zip(uri.trim_start_matches('/').split('/'))
                        .all(|(segment, actual)| {
                            segment == actual || segment.starts_with('{') && segment.ends_with('}')
                        })
            })
        };
        assert!(registered(&routes_by_switch[0], path), "{method} {path}");
        assert!(!registered(&routes_by_switch[1], path), "{method} {path}");
        assert!(
            registered(&routes_by_switch[1], &format!("/v1{path}")),
            "{method} /v1{path}"
        );
        for (aliases, uri, status) in [
            (true, path.to_owned(), StatusCode::UNAUTHORIZED),
            (false, path.to_owned(), StatusCode::NOT_FOUND),
            (false, format!("/v1{path}"), StatusCode::UNAUTHORIZED),
        ] {
            let context = if aliases { &mut enabled } else { &mut disabled };
            let response = context
                .call(
                    http::Request::builder()
                        .method(method)
                        .uri(&uri)
                        .body(Body::empty())?,
                )
                .await?;
            assert_eq!(response.status(), status, "{method} {uri}");
        }
    }
    for (method, path) in [
        ("POST", "/messages"),
        ("POST", "/systemone"),
        ("POST", "/live"),
        ("GET", "/usage"),
    ] {
        let response = enabled
            .call(
                http::Request::builder()
                    .method(method)
                    .uri(path)
                    .body(Body::empty())?,
            )
            .await?;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{method} {path}");
    }
    for (method, path) in [
        ("GET", "/responses/response"),
        ("DELETE", "/responses/response"),
        ("GET", "/responses/response/input_items"),
    ] {
        for (prefix, expected) in [
            ("", StatusCode::NOT_FOUND),
            ("/v1", StatusCode::UNAUTHORIZED),
        ] {
            let response = enabled
                .call(
                    http::Request::builder()
                        .method(method)
                        .uri(format!("{prefix}{path}"))
                        .body(Body::empty())?,
                )
                .await?;
            assert_eq!(response.status(), expected, "{method} {prefix}{path}");
        }
    }
    let codex_cancel = enabled
        .call(
            http::Request::post("/backend-api/codex/responses/response/cancel")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(codex_cancel.status(), StatusCode::UNAUTHORIZED);
    for context in [&mut enabled, &mut disabled] {
        context
            .artisan(["migrate", "--force"])
            .await
            .assert_successful();
        for (path, status, code) in [
            (
                "/backend-api/codex/responses",
                StatusCode::UPGRADE_REQUIRED,
                "websocket_upgrade_required",
            ),
            (
                "/backend-api/codex/rtc_01ARZ3NDEKTSV4RRFFQ69G5FAV",
                StatusCode::NOT_FOUND,
                "live_not_found",
            ),
        ] {
            let response = context
                .call(
                    http::Request::get(path)
                        .header("authorization", "Bearer caller-fixture")
                        .body(Body::empty())?,
                )
                .await?;
            assert_eq!(response.status(), status, "{path}");
            assert_eq!(
                response.try_json::<Value>()?["error"]["code"],
                code,
                "{path}"
            );
        }
    }
    Ok(())
}

#[cfg(feature = "bedrock")]
#[tokio::test]
async fn bedrock_count_requires_the_original_upstream_value() -> Result<(), TestError> {
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGPg2S9/4D8DAAjEAqoqtepMAAAAAElFTkSuQmCC";
    const PDF: &str = "JVBERi0xLjQKJSVFT0Y=";
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let upstream = tokio::spawn(async move {
        let router = axum::Router::new().route(
            "/model/aws-private/count-tokens",
            axum::routing::post(
                |headers: http::HeaderMap, bytes: axum::body::Bytes| async move {
                    assert_eq!(headers["authorization"], "Bearer bedrock-fixture");
                    let body: Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(
                        body["input"]["converse"]["system"][0]["text"],
                        "fixture instructions"
                    );
                    let messages = &body["input"]["converse"]["messages"];
                    assert_eq!(messages[0]["role"], "user");
                    let response = match messages[0]["content"][0]["text"].as_str().unwrap() {
                        "zero" => r#"{"inputTokens":0}"#,
                        "missing" => "{}",
                        "negative" => r#"{"inputTokens":-1}"#,
                        "media" => {
                            assert_eq!(
                                messages[0]["content"][1]["image"],
                                json!({
                                    "format":"png","source":{"bytes":PNG}
                                })
                            );
                            assert_eq!(
                                messages[0]["content"][2]["document"],
                                json!({
                                    "format":"pdf","name":"fixture","source":{"bytes":PDF}
                                })
                            );
                            r#"{"inputTokens":51}"#
                        }
                        _ => panic!("unexpected count input"),
                    };
                    ([(http::header::CONTENT_TYPE, "application/json")], response)
                },
            ),
        );
        axum::serve(listener, router).await
    });
    let mut app = app::<false>()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nBEDROCK_URL=http://{address}\nAWS_BEARER_TOKEN_BEDROCK=bedrock-fixture\nBEDROCK_CALLER_KEY=bedrock-caller\nCALLER_KEY=caller-fixture\nBEDROCK_COUNT_BUDGET=true\n"
        ),
    )?;
    fs::File::create(app.root().join("count.sqlite"))?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    for (prompt, status) in [
        ("zero", StatusCode::OK),
        ("missing", StatusCode::BAD_GATEWAY),
        ("negative", StatusCode::BAD_GATEWAY),
    ] {
        for (path, body, expected) in [
            (
                "/v1/responses/input_tokens",
                json!({"model":"bedrock-public","instructions":"fixture instructions","input":prompt}),
                json!({"object":"response.input_tokens","input_tokens":0}),
            ),
            (
                "/v1/messages/count_tokens",
                json!({"model":"bedrock-public","system":"fixture instructions","messages":[{"role":"user","content":prompt}]}),
                json!({"input_tokens":0}),
            ),
        ] {
            let request = http::Request::post(path)
                .header("authorization", "Bearer bedrock-caller")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))?;
            let response = app.call(request).await?;
            assert_eq!(response.status(), status, "{path}/{prompt}");
            if status == StatusCode::OK {
                assert_eq!(response.try_json::<Value>()?, expected);
            }
        }
    }
    for (path, body) in [
        (
            "/v1/responses/input_tokens",
            json!({"model":"bedrock-public","instructions":"fixture instructions","input":[
                {"role":"user","content":[{"type":"input_text","text":"media"},
                    {"type":"input_image","image_url":format!("data:image/png;base64,{PNG}")},
                    {"type":"input_file","filename":"fixture.pdf","file_data":format!("data:application/pdf;base64,{PDF}")}
                ]}
            ]}),
        ),
        (
            "/v1/messages/count_tokens",
            json!({"model":"bedrock-public","system":"fixture instructions","messages":[
                {"role":"user","content":[{"type":"text","text":"media"},
                    {"type":"image","source":{"type":"base64","media_type":"image/png","data":PNG}},
                    {"type":"document","title":"fixture","source":{"type":"base64","media_type":"application/pdf","data":PDF}}
                ]}
            ]}),
        ),
    ] {
        let request = http::Request::post(path)
            .header("authorization", "Bearer bedrock-caller")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))?;
        let response = app.call(request).await?;
        response.assert_ok();
        assert_eq!(response.try_json::<Value>()?["input_tokens"], 51);
    }
    let report = app.artisan(["ai:gateway:usage:list", "--billing"]).await;
    report.assert_successful();
    let report: Value = serde_json::from_str(&report.stdout)?;
    let attempts = report["usage"].as_array().unwrap();
    assert_eq!(attempts.len(), 8);
    assert!(
        attempts
            .iter()
            .all(|row| row["input_tokens"].is_null() && row["output_tokens"].is_null())
    );
    assert_eq!(report["charges"], json!([]));
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn native_and_bridged_counts_share_keys_and_unversioned_limits() -> Result<(), TestError> {
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGPg2S9/4D8DAAjEAqoqtepMAAAAAElFTkSuQmCC";
    const PDF: &str = "JVBERi0xLjQKJSVFT0Y=";
    let upstream = TcpListener::bind("127.0.0.1:0").await?;
    let address = upstream.local_addr()?;
    let provider = tokio::spawn(async move {
        for (stage, count) in [
            ("openai", Some(41)),
            ("claude", Some(37)),
            ("anthropic-client", Some(42)),
            ("openai", Some(0)),
            ("openai", None),
            ("anthropic-client", Some(0)),
            ("anthropic-client", Some(-1)),
            ("openai-image", Some(49)),
            ("anthropic-image", Some(50)),
            ("claude-media", Some(61)),
        ] {
            let (socket, _) = timeout(Duration::from_secs(5), upstream.accept())
                .await
                .unwrap()
                .unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            let claude = matches!(stage, "claude" | "claude-media");
            if claude {
                assert_eq!(
                    line.trim_end(),
                    "POST /claude/v1/messages/count_tokens HTTP/1.1"
                );
            } else {
                assert_eq!(
                    line.trim_end(),
                    "POST /openai/v1/responses/input_tokens HTTP/1.1"
                );
            }
            let mut size = 0;
            let mut allowed = false;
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
                if (claude
                    && key.eq_ignore_ascii_case("x-api-key")
                    && value.trim() == "claude-fixture")
                    || (!claude
                        && key.eq_ignore_ascii_case("authorization")
                        && value.trim() == "Bearer openai-fixture")
                {
                    allowed = true;
                }
            }
            assert!(allowed);
            let mut bytes = vec![0; size];
            socket.read_exact(&mut bytes).await.unwrap();
            let request: Value = serde_json::from_slice(&bytes).unwrap();
            for field in ["stream", "store", "max_tokens", "max_output_tokens"] {
                assert!(request.get(field).is_none(), "{field}");
            }
            let output = if claude {
                assert_eq!(request["model"], "claude-private");
                if stage == "claude-media" {
                    assert_eq!(request["messages"][0]["content"], json!([
                        {"type":"image","source":{"type":"base64","media_type":"image/png","data":PNG}},
                        {"type":"document","title":"fixture.pdf","source":{
                            "type":"base64","media_type":"application/pdf","data":PDF
                        }},
                        {"type":"text","text":"Estimate this"}
                    ]));
                } else {
                    assert_eq!(request["messages"][0]["content"], "Estimate this");
                }
                json!({"input_tokens":count})
            } else {
                assert_eq!(request["model"], "openai-private");
                if stage == "anthropic-client" {
                    assert_eq!(request["input"][0]["content"], "Estimate this");
                } else if matches!(stage, "openai-image" | "anthropic-image") {
                    let image = &request["input"][0]["content"][0];
                    assert_eq!(image["type"], "input_image");
                    assert_eq!(image["image_url"], format!("data:image/png;base64,{PNG}"));
                    let file = &request["input"][0]["content"][1];
                    assert_eq!(file["type"], "input_file");
                    assert_eq!(file["filename"], "fixture.pdf");
                    assert_eq!(file["file_data"], format!("data:application/pdf;base64,{PDF}"));
                    if stage == "openai-image" {
                        assert_eq!(image["detail"], "low");
                        assert_eq!(file["detail"], "high");
                    }
                } else {
                    assert_eq!(request["input"], "Estimate this");
                }
                match count {
                    Some(count) => json!({"object":"response.input_tokens","input_tokens":count}),
                    None => json!({"object":"response.input_tokens"}),
                }
            }
            .to_string();
            let headers = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                output.len()
            );
            socket
                .get_mut()
                .write_all(headers.as_bytes())
                .await
                .unwrap();
            socket.get_mut().write_all(output.as_bytes()).await.unwrap();
        }
    });
    let fixture_env = format!(
        "AI_GATEWAY_ENABLED=true\nOPENAI_URL=http://{address}/openai/v1\nOPENAI_API_KEY=openai-fixture\nANTHROPIC_URL=http://{address}/claude/v1\nANTHROPIC_API_KEY=claude-fixture\nDEEPSEEK_URL=http://{address}/deepseek/v1\nDEEPSEEK_API_KEY=deepseek-fixture\nGROQ_URL=http://{address}/groq/v1\nGROQ_API_KEY=groq-fixture\nOPENROUTER_URL=http://{address}/openrouter/v1\nOPENROUTER_API_KEY=openrouter-fixture\nCALLER_KEY=caller-fixture\nBEDROCK_CALLER_KEY=bedrock-caller\nCOUNT_FALLBACK_FIXTURE=true\nGENERATION_ONLY_KEY=generation-caller\nCOUNT_RESTRICTED_KEY=restricted-caller\n"
    );
    let mut app = app::<true>()?;
    fs::write(
        app.root().join(".env.testing"),
        fixture_env
            + &format!(
                "COUNT_VALIDATION_KEY=validation-caller\nCOHERE_CHAT_URL=http://{address}/cohere/v1\nCOHERE_API_KEY=cohere-fixture\nQWEN_URL=http://{address}/qwen/v1\nDASHSCOPE_API_KEY=qwen-fixture\nTOKENHUB_URL=http://{address}/tencent/v1\nTOKENHUB_API_KEY=tencent-fixture\nQIANFAN_URL=http://{address}/qianfan/v2\nQIANFAN_API_KEY=qianfan-fixture\n"
            ),
    )?;
    assert_eq!(app.get("/models").await?.status(), StatusCode::UNAUTHORIZED);
    let headers = app
        .call(
            http::Request::get("/models")
                .header("authorization", "Bearer caller-fixture")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(
        headers.try_json::<Value>()?["data"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let request = |path: &str, header: &str, key: &str, data: Value| {
        http::Request::post(path)
            .header(header, key)
            .header("content-type", "application/json")
            .body(Body::from(data.to_string()))
    };

    for (path, mut data) in [
        (
            "/v1/responses/input_tokens",
            json!({"model":"hidden","input":"fixture"}),
        ),
        (
            "/v1/messages/count_tokens",
            json!({"model":"hidden","messages":[{"role":"user","content":"fixture"}]}),
        ),
    ] {
        for model in [
            "hidden",
            "groq-generation",
            "openrouter-generation",
            "cohere-chat-generation",
            "qwen-generation",
            "tencent-generation",
            "qianfan-generation",
        ] {
            data["model"] = model.into();
            let response = app
                .call(request(
                    path,
                    "authorization",
                    "Bearer generation-caller",
                    data.clone(),
                )?)
                .await?;
            assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{path} {model}");
            let error = response.try_json::<Value>()?;
            if path == "/v1/responses/input_tokens" {
                assert_eq!(error["error"]["code"], "unsupported_endpoint");
            } else {
                assert_eq!(error["error"]["type"], "invalid_request_error");
            }
        }
        data["model"] = "openai-public".into();
        let response = app
            .call(request(
                path,
                "authorization",
                "Bearer restricted-caller",
                data,
            )?)
            .await?;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{path}");
    }

    for (data, code) in [
        (
            json!({"conversation":"another-client"}),
            "unsupported_state",
        ),
        (
            json!({"input":[{"role":"user","content":[{"type":"input_file","file_id":"external-resource"}]}]}),
            "unsupported_count_input",
        ),
        (
            json!({"input":[{"role":"user","content":[
                {"type":"input_image","file_id":"external-resource","image_url":format!("data:image/png;base64,{PNG}")}
            ]}]}),
            "unsupported_count_input",
        ),
        (json!({"stream":true}), "invalid_stream"),
    ] {
        let mut data = data;
        data["model"] = "openai-public".into();
        let mut request = request(
            "/v1/responses/input_tokens",
            "authorization",
            "Bearer caller-fixture",
            data,
        )?;
        request
            .headers_mut()
            .insert("accept-language", "ja".parse()?);
        let result = app.call(request).await?;
        assert_eq!(result.status(), StatusCode::BAD_REQUEST);
        let error = result.try_json::<Value>()?;
        assert_eq!(error["error"]["code"], code);
        if code == "unsupported_state" {
            assert_eq!(
                error["error"]["message"],
                "このエンドポイントは、ステートレスなリクエストと許可されたツールのみをサポートします。"
            );
        }
    }

    for (path, header, key, model, count) in [
        (
            "/v1/responses/input_tokens",
            "authorization",
            "Bearer caller-fixture",
            "openai-public",
            41,
        ),
        (
            "/responses/input_tokens",
            "authorization",
            "Bearer caller-fixture",
            "claude-public",
            37,
        ),
        (
            "/messages/count_tokens",
            "x-api-key",
            "caller-fixture",
            "openai-public",
            42,
        ),
    ] {
        let data = if header == "x-api-key" {
            json!({"model":model,"messages":[{"role":"user","content":"Estimate this"}]})
        } else {
            json!({"model":model,"input":"Estimate this"})
        };
        let result = app.call(request(path, header, key, data)?).await?;
        assert_eq!(result.status(), StatusCode::OK);
        let value = result.try_json::<Value>()?;
        assert_eq!(value["input_tokens"], count);
        if header == "authorization" {
            assert_eq!(value["object"], "response.input_tokens");
        } else {
            assert_eq!(value, json!({"input_tokens":count}));
        }
    }
    let blocked = app
        .call(request(
            "/responses/input_tokens",
            "authorization",
            "Bearer caller-fixture",
            json!({"model":"openai-public","input":"limited"}),
        )?)
        .await?;
    assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS);
    let logged = fs::read_to_string(app.root().join("usage.log"))?;
    let rows = logged
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(rows.len(), 3);
    assert!(
        rows.iter()
            .all(|row| row["context"]["input_tokens"].is_null()
                && row["context"]["output_tokens"].is_null())
    );
    for (path, header, key, body) in [
        (
            "/v1/responses/input_tokens",
            "authorization",
            "Bearer validation-caller",
            json!({"model":"openai-public","input":"Estimate this"}),
        ),
        (
            "/v1/messages/count_tokens",
            "x-api-key",
            "validation-caller",
            json!({"model":"openai-public","messages":[{"role":"user","content":"Estimate this"}]}),
        ),
    ] {
        let zero = app.call(request(path, header, key, body.clone())?).await?;
        assert_eq!(zero.status(), StatusCode::OK, "{path}");
        assert_eq!(zero.try_json::<Value>()?["input_tokens"], 0);
        let invalid = app.call(request(path, header, key, body)?).await?;
        assert_eq!(invalid.status(), StatusCode::BAD_GATEWAY, "{path}");
        let error = invalid.try_json::<Value>()?;
        if header == "authorization" {
            assert_eq!(error["error"]["code"], "invalid_upstream_response");
        } else {
            assert_eq!(error["error"]["type"], "api_error");
        }
    }
    for (path, header, key, body, expected) in [
        (
            "/v1/responses/input_tokens",
            "authorization",
            "Bearer validation-caller",
            json!({"model":"openai-public","input":[{"role":"user","content":[
                {"type":"input_image","image_url":format!("data:image/png;base64,{PNG}"),"detail":"low"},
                {"type":"input_file","filename":"fixture.pdf","file_data":format!("data:application/pdf;base64,{PDF}"),"detail":"high"}
            ]}]}),
            49,
        ),
        (
            "/v1/messages/count_tokens",
            "x-api-key",
            "validation-caller",
            json!({"model":"openai-public","messages":[{"role":"user","content":[
                {"type":"image","source":{"type":"base64","media_type":"image/png","data":PNG}},
                {"type":"document","title":"fixture","source":{"type":"base64","media_type":"application/pdf","data":PDF}}
            ]}]}),
            50,
        ),
        (
            "/v1/responses/input_tokens",
            "authorization",
            "Bearer validation-caller",
            json!({"model":"claude-public","input":[{"role":"user","content":[
                {"type":"input_image","image_url":format!("data:image/png;base64,{PNG}")},
                {"type":"input_file","filename":"fixture.pdf","file_data":format!("data:application/pdf;base64,{PDF}")},
                {"type":"input_text","text":"Estimate this"}
            ]}]}),
            61,
        ),
    ] {
        let response = app.call(request(path, header, key, body)?).await?;
        response.assert_ok();
        assert!(!response.headers().contains_key("token-count-scope"));
        assert_eq!(response.try_json::<Value>()?["input_tokens"], expected);
    }
    let logged = fs::read_to_string(app.root().join("usage.log"))?;
    let rows = logged
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(rows.len(), 10);
    for (row, endpoint) in rows[7..].iter().zip([
        "responses/input_tokens",
        "responses/input_tokens",
        "messages/count_tokens",
    ]) {
        assert_eq!(row["context"]["upstream_endpoint"], endpoint);
        assert!(row["context"]["input_tokens"].is_null());
        assert!(row["context"]["output_tokens"].is_null());
    }
    provider.await?;
    Ok(())
}

#[tokio::test]
async fn both_public_count_routes_use_gemini_native_counts() -> Result<(), TestError> {
    const PDF: &str = "JVBERi0xLjQKJSVFT0Y=";
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGPg2S9/4D8DAAjEAqoqtepMAAAAAElFTkSuQmCC";
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new().route(
        "/v1beta/models/gemini-private:countTokens",
        axum::routing::post(
            |headers: http::HeaderMap, bytes: axum::body::Bytes| async move {
                assert_eq!(headers["x-goog-api-key"], "gemini-fixture");
                let request: Value = serde_json::from_slice(&bytes).unwrap();
                let config = &request["generateContentRequest"];
                assert_eq!(config["model"], "models/gemini-private");
                let input = config["contents"][0]["parts"][0]["text"].as_str().unwrap();
                let result = match input {
                    "responses" => {
                        assert_eq!(
                            config["systemInstruction"]["parts"],
                            json!([{"text":"system"}])
                        );
                        json!({"totalTokens":13})
                    }
                    "messages" => {
                        assert_eq!(
                            config["contents"][1],
                            json!({"role":"model","parts":[{"text":"answer"}]})
                        );
                        json!({"totalTokens":0})
                    }
                    "invalid" => json!({"totalTokens":2,"cachedContentTokenCount":3}),
                    "functions" => {
                        assert_eq!(
                            config["tools"][0]["functionDeclarations"][0],
                            json!({"name":"lookup","parametersJsonSchema":{"type":"object"}})
                        );
                        assert_eq!(
                            config["contents"][1]["parts"][0]["functionCall"],
                            json!({"name":"lookup","id":"call_a","args":{"city":"Beijing"}})
                        );
                        assert_eq!(
                            config["contents"][2]["parts"][0]["functionResponse"],
                            json!({"name":"lookup","id":"call_a","response":{"output":"found"}})
                        );
                        assert_eq!(
                            config["contents"][1]["parts"][1]["functionCall"]["id"],
                            "call_b"
                        );
                        assert_eq!(
                            config["contents"][2]["parts"][1]["functionResponse"]["id"],
                            "call_b"
                        );
                        json!({"totalTokens":31})
                    }
                    "attachment" => {
                        assert_eq!(
                            config["contents"][0]["parts"][1],
                            json!({"inlineData":{"mimeType":"application/pdf","data":PDF}})
                        );
                        assert_eq!(
                            config["contents"][0]["parts"][2],
                            json!({"inlineData":{"mimeType":"image/png","data":PNG}})
                        );
                        assert_eq!(config["contents"][0]["parts"][3], json!({"text":"last"}));
                        json!({"totalTokens":23})
                    }
                    _ => panic!("unexpected Gemini request"),
                };
                (
                    [(http::header::CONTENT_TYPE, "application/json")],
                    result.to_string(),
                )
            },
        ),
    );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut app = app::<true>()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nGEMINI_URL=http://{address}/v1beta\nGEMINI_API_KEY=gemini-fixture\nGEMINI_CALLER_KEY=gemini-caller\nCALLER_KEY=caller-fixture\nBEDROCK_CALLER_KEY=bedrock-caller\n"
        ),
    )?;
    for (path, body, status, count) in [
        (
            "/v1/responses/input_tokens",
            json!({"tools":[{"type":"function","name":"lookup","parameters":{"type":"object"}}],
            "input":[{"role":"user","content":"functions"},{"type":"function_call","name":"lookup","call_id":"call_a",
            "arguments":"{\"city\":\"Beijing\"}"},{"type":"function_call","name":"lookup","call_id":"call_b","arguments":"{}"},
            {"type":"function_call_output","call_id":"call_a","output":"found"},{"type":"function_call_output","call_id":"call_b","output":"second"}]}),
            StatusCode::OK,
            Some(31),
        ),
        (
            "/v1/messages/count_tokens",
            json!({"tools":[{"name":"lookup","input_schema":{"type":"object"}}],
            "messages":[{"role":"user","content":"functions"},{"role":"assistant","content":[{"type":"tool_use",
            "id":"call_a","name":"lookup","input":{"city":"Beijing"}},{"type":"tool_use","id":"call_b","name":"lookup","input":{}}]},
            {"role":"user","content":[{"type":"tool_result","tool_use_id":"call_a","content":"found"},
            {"type":"tool_result","tool_use_id":"call_b","content":"second"}]}]}),
            StatusCode::OK,
            Some(31),
        ),
        (
            "/v1/responses/input_tokens",
            json!({"input":[{"type":"function_call_output","call_id":"call_other","output":"never"}]}),
            StatusCode::BAD_REQUEST,
            None,
        ),
        (
            "/v1/responses/input_tokens",
            json!({"input":[{"role":"user","content":[{"type":"input_text","text":"attachment"},
                {"type":"input_file","filename":"test.pdf","file_data":format!("data:application/pdf;base64,{PDF}")},
                {"type":"input_image","image_url":format!("data:image/png;base64,{PNG}")},
                {"type":"input_text","text":"last"}]}]}),
            StatusCode::OK,
            Some(23),
        ),
        (
            "/v1/messages/count_tokens",
            json!({"messages":[{"role":"user","content":[{"type":"text","text":"attachment"},
                {"type":"document","source":{"type":"base64","media_type":"application/pdf","data":PDF}},
                {"type":"image","source":{"type":"base64","media_type":"image/png","data":PNG}},
                {"type":"text","text":"last"}]}]}),
            StatusCode::OK,
            Some(23),
        ),
        (
            "/v1/responses/input_tokens",
            json!({"input":[{"role":"user","content":[{"type":"input_image","image_url":"https://example.invalid/image.png"}]}]}),
            StatusCode::BAD_REQUEST,
            None,
        ),
        (
            "/v1/responses/input_tokens",
            json!({"input":"responses","instructions":"system"}),
            StatusCode::OK,
            Some(13),
        ),
        (
            "/v1/messages/count_tokens",
            json!({"messages":[{"role":"user","content":"messages"},{"role":"assistant","content":"answer"}]}),
            StatusCode::OK,
            Some(0),
        ),
        (
            "/v1/responses/input_tokens",
            json!({"input":"invalid"}),
            StatusCode::BAD_GATEWAY,
            None,
        ),
        (
            "/v1/messages/count_tokens",
            json!({"messages":[{"role":"user","content":"never"}],"tools":[{"type":"web_search","name":"test"}]}),
            StatusCode::BAD_REQUEST,
            None,
        ),
    ] {
        let mut body = body;
        body["model"] = "gemini-public".into();
        let request = http::Request::post(path)
            .header("authorization", "Bearer gemini-caller")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))?;
        let response = app.call(request).await?;
        assert_eq!(response.status(), status, "{path}");
        if let Some(count) = count {
            let body = response.try_json::<Value>()?;
            assert_eq!(body["input_tokens"], count);
            if path.contains("responses") {
                assert_eq!(body["object"], "response.input_tokens");
            }
        }
    }
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn gemini_count_localizes_request_validation_errors() -> Result<(), TestError> {
    use openrust::contracts::http::Kernel as _;
    use std::sync::Arc;

    let app = app::<false>()?;
    fs::write(
        app.root().join(".env.testing"),
        "AI_GATEWAY_ENABLED=true\nGEMINI_CALLER_KEY=owner\nGEMINI_CACHE_COUNT_PEER=peer\n",
    )?;
    let override_key = "gemini_count_cache_requires_config";
    let override_message = "Placez le cache dans generateContentRequest.";
    let overrides = app.app().lang_path("vendor/ai-gateway/fr");
    fs::create_dir_all(&overrides)?;
    fs::write(
        overrides.join("errors.json"),
        json!({(override_key):override_message}).to_string(),
    )?;
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await?;
    let kernel = Arc::new(kernel);
    let locales = [
        "ar", "de", "en", "es", "fr", "hi", "id", "it", "ja", "ko", "nl", "pt", "ru", "th", "tr",
        "vi", "zh-Hans", "zh-Hant", "sv",
    ];
    let mut requests = Vec::new();
    for locale in locales {
        let catalog_locale = if locale == "sv" { "en" } else { locale };
        let catalog_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("lang")
            .join(catalog_locale)
            .join("errors.json");
        let catalog: Value = serde_json::from_slice(&fs::read(catalog_path)?)?;
        for (key, body) in [
            (
                "gemini_count_cache_requires_config",
                json!({"cachedContent":"cachedContents/fixture"}),
            ),
            (
                "gemini_count_duplicate_config",
                json!({"generateContentRequest":{},"generate_content_request":{}}),
            ),
            (
                "gemini_count_mixed_config",
                json!({"generateContentRequest":{},"contents":[]}),
            ),
            (
                "gemini_count_config_object",
                json!({"generateContentRequest":42}),
            ),
            (
                "gemini_count_config_fields",
                json!({"generateContentRequest":{"tools":[{"googleSearch":{}}]}}),
            ),
            (
                "gemini_count_model_mismatch",
                json!({"generateContentRequest":{"model":"models/gemini-other"}}),
            ),
        ] {
            let request = http::Request::post("/v1beta/models/gemini-public:countTokens")
                .header("x-goog-api-key", "owner")
                .header("accept-language", locale)
                .header("content-type", "application/json")
                .body(axum::body::Body::from(body.to_string()))?;
            let expected = if locale == "fr" && key == override_key {
                Value::from(override_message)
            } else {
                catalog[key].clone()
            };
            let kernel = Arc::clone(&kernel);
            requests.push(async move {
                let response = kernel.handle_transport(request).await;
                assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{locale} {key}");
                let body = axum::body::to_bytes(response.into_body(), 8192).await?;
                let error: Value = serde_json::from_slice(&body)?;
                assert_eq!(
                    error["error"]["status"], "INVALID_ARGUMENT",
                    "{locale} {key}"
                );
                assert_eq!(error["error"]["message"], expected, "{locale} {key}");
                Ok::<_, TestError>(())
            });
        }
    }
    futures_util::future::try_join_all(requests).await?;
    Ok(())
}

#[tokio::test]
async fn gemini_count_binds_cached_content_to_key_and_model() -> Result<(), TestError> {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let requests = Arc::new(AtomicUsize::new(0));
    let count_requests = requests.clone();
    let router =
        axum::Router::new()
            .route(
                "/v1beta/cachedContents",
                axum::routing::post(|body: axum::body::Bytes| async move {
                    let body: Value = serde_json::from_slice(&body).unwrap();
                    assert_eq!(body["model"], "models/gemini-private");
                    ([(http::header::CONTENT_TYPE, "application/json")], json!({
                    "name":"cachedContents/private-cache", "model":"models/gemini-private",
                    "expireTime":"2099-01-01T00:00:00Z", "usageMetadata":{"totalTokenCount":6}
                }).to_string())
                }),
            )
            .route(
                "/v1beta/cachedContents/private-cache",
                axum::routing::delete(|headers: http::HeaderMap| async move {
                    assert_eq!(headers["x-goog-api-key"], "gemini-fixture");
                    ([(http::header::CONTENT_TYPE, "application/json")], "{}")
                }),
            )
            .route(
                "/v1beta/models/gemini-private:countTokens",
                axum::routing::post(
                    move |headers: http::HeaderMap, body: axum::body::Bytes| async move {
                        count_requests.fetch_add(1, Ordering::Relaxed);
                        assert_eq!(headers["x-goog-api-key"], "gemini-fixture");
                        let body: Value = serde_json::from_slice(&body).unwrap();
                        let config = &body["generateContentRequest"];
                        assert_eq!(config["model"], "models/gemini-private");
                        assert_eq!(config["cachedContent"], "cachedContents/private-cache");
                        assert_eq!(
                            config["contents"][0]["parts"][0]["text"],
                            "count the prompt"
                        );
                        (
                            [(http::header::CONTENT_TYPE, "application/json")],
                            json!({"totalTokens":9, "cachedContentTokenCount":6}).to_string(),
                        )
                    },
                ),
            );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut app = app::<false>()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nGEMINI_URL=http://{address}/v1beta\nGEMINI_API_KEY=gemini-fixture\nGEMINI_CALLER_KEY=owner\nGEMINI_CACHE_COUNT_PEER=peer\n"
        ),
    )?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let contents = json!([{"role":"user","parts":[{"text":"count the prompt"}]}]);
    let request = http::Request::post("/v1beta/cachedContents")
        .header("x-goog-api-key", "owner")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"model":"models/gemini-public","ttl":"600s","contents":contents}).to_string(),
        ))?;
    let created = app.call(request).await?;
    assert!(created.status().is_success(), "{}", created.status());
    let cache = created.try_json::<Value>()?["name"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(cache, "cachedContents/private-cache");
    let report = app.artisan(["ai:gateway:usage:list", "--billing"]).await;
    report.assert_successful();
    let before: Value = serde_json::from_str(&report.stdout)?;
    assert!(before["charges"].is_array());

    let count_body = json!({"generateContentRequest":{"contents":contents,"cachedContent":cache}});
    for (model, key, body, expected) in [
        (
            "gemini-public",
            "peer",
            count_body.clone(),
            StatusCode::NOT_FOUND,
        ),
        (
            "gemini-other",
            "owner",
            count_body.clone(),
            StatusCode::NOT_FOUND,
        ),
        (
            "gemini-public",
            "owner",
            json!({"contents":contents,"cachedContent":cache}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "gemini-public",
            "owner",
            json!({"generateContentRequest":{"contents":contents,"cachedContent":"cachedContents/private-cache"}}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "gemini-public",
            "owner",
            json!({"generateContentRequest":count_body["generateContentRequest"],
                "generate_content_request":count_body["generateContentRequest"]}),
            StatusCode::BAD_REQUEST,
        ),
        ("gemini-public", "owner", count_body.clone(), StatusCode::OK),
    ] {
        let request = http::Request::post(format!("/v1beta/models/{model}:countTokens"))
            .header("x-goog-api-key", key)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))?;
        let response = app.call(request).await?;
        assert_eq!(response.status(), expected);
        if expected == StatusCode::OK {
            assert_eq!(
                response.try_json::<Value>()?,
                json!({"totalTokens":9,"cachedContentTokenCount":6})
            );
        } else {
            assert_eq!(requests.load(Ordering::Relaxed), 0);
        }
    }
    assert_eq!(requests.load(Ordering::Relaxed), 1);
    let report = app.artisan(["ai:gateway:usage:list", "--billing"]).await;
    report.assert_successful();
    let ledger: Value = serde_json::from_str(&report.stdout)?;
    let rows = ledger["usage"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{ledger}");
    let count = rows
        .iter()
        .find(|row| row["endpoint"] == "countTokens")
        .unwrap();
    assert_eq!(count["resource_id"], cache);
    assert!(count["input_tokens"].is_null() && count["cached_input_tokens"].is_null());
    assert!(count["output_tokens"].is_null());
    assert_eq!(ledger["charges"], before["charges"]);

    let request = http::Request::delete(format!("/v1beta/{cache}"))
        .header("x-goog-api-key", "owner")
        .body(Body::empty())?;
    app.call(request).await?.assert_ok();
    let request = http::Request::post("/v1beta/models/gemini-public:countTokens")
        .header("x-goog-api-key", "owner")
        .header("content-type", "application/json")
        .body(Body::from(count_body.to_string()))?;
    assert_eq!(app.call(request).await?.status(), StatusCode::NOT_FOUND);
    assert_eq!(requests.load(Ordering::Relaxed), 1);
    let report = app.artisan(["ai:gateway:usage:list", "--billing"]).await;
    report.assert_successful();
    let after: Value = serde_json::from_str(&report.stdout)?;
    let rows = after["usage"].as_array().unwrap();
    assert_eq!(rows.len(), 3, "{after}");
    assert_eq!(
        rows.iter()
            .filter(|row| row["endpoint"] == "countTokens")
            .count(),
        1
    );
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn xai_count_is_opt_in_and_marks_the_literal_text_scope() -> Result<(), TestError> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new()
        .route(
            "/v1/tokenize-text",
            axum::routing::post(
                |headers: http::HeaderMap, bytes: axum::body::Bytes| async move {
                    let body: Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(headers["authorization"], "Bearer xai-upstream");
                    assert_eq!(body["model"], "grok-fixture");
                    let tokens = match body["text"].as_str() {
                        Some("  原文 ") => json!({"token_ids":[{"token_id":7},{"token_id":8}]}),
                        Some("zero") => json!({"token_ids":[]}),
                        Some("invalid") => json!({"token_ids":[{"token_id":-1}]}),
                        Some("missing") => json!({}),
                        text => panic!("unexpected tokenizer input: {text:?}"),
                    };
                    (
                        [(http::header::CONTENT_TYPE, "application/json")],
                        tokens.to_string(),
                    )
                },
            ),
        )
        .route(
            "/v1/responses/input_tokens",
            axum::routing::post(
                |headers: http::HeaderMap, bytes: axum::body::Bytes| async move {
                    assert_eq!(headers["authorization"], "Bearer openai-count-upstream");
                    let body: Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(body["model"], "openai-count-fixture");
                    assert_eq!(body["instructions"], "system");
                    (
                        [(http::header::CONTENT_TYPE, "application/json")],
                        json!({"input_tokens":17}).to_string(),
                    )
                },
            ),
        );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut app = app::<true>()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nXAI_URL=http://{address}/v1\nXAI_API_KEY=xai-upstream\nXAI_COUNT_KEY=xai-count-caller\nCALLER_KEY=caller-fixture\nBEDROCK_CALLER_KEY=bedrock-caller\nOPENAI_URL=http://{address}/v1\nOPENAI_API_KEY=openai-count-upstream\n"
        ),
    )?;
    for (path, body, status) in [
        (
            "/v1/responses/input_tokens",
            json!({"model":"xai-literal","input":"  原文 "}),
            StatusCode::OK,
        ),
        (
            "/v1/messages/count_tokens",
            json!({"model":"xai-literal","messages":[{"role":"user","content":"  原文 "}]}),
            StatusCode::OK,
        ),
        (
            "/v1/responses/input_tokens",
            json!({"model":"xai-literal","input":[{"role":"user","content":[{"type":"input_text","text":"  原文 "}]}]}),
            StatusCode::OK,
        ),
        (
            "/v1/messages/count_tokens",
            json!({"model":"xai-literal","messages":[{"role":"user","content":[{"type":"text","text":"  原文 "}]}]}),
            StatusCode::OK,
        ),
        (
            "/v1/responses/input_tokens",
            json!({"model":"xai-literal","input":[{"role":"user","content":[{"type":"input_text","text":"  "},{"type":"input_text","text":"原文 "}]}]}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "/v1/messages/count_tokens",
            json!({"model":"xai-literal","messages":[{"role":"user","content":[{"type":"text","text":"  "},{"type":"text","text":"原文 "}]}]}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "/v1/responses/input_tokens",
            json!({"model":"xai-literal","input":[{"type":17,"role":"user","content":"  原文 "}]}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "/v1/responses/input_tokens",
            json!({"model":"xai-default","input":"  原文 "}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "/v1/responses/input_tokens",
            json!({"model":"xai-literal","input":"  原文 ","instructions":"system"}),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let req = http::Request::post(path)
            .header("authorization", "Bearer xai-count-caller")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))?;
        let reply = app.call(req).await?;
        assert_eq!(reply.status(), status, "{path}");
        if status == StatusCode::OK {
            assert_eq!(reply.headers()["token-count-scope"], "text-only");
            assert_eq!(reply.try_json::<Value>()?["input_tokens"], 2);
        }
    }
    for (path, input_field) in [
        ("/v1/responses/input_tokens", "input"),
        ("/v1/messages/count_tokens", "messages"),
    ] {
        for (text, status) in [
            ("zero", StatusCode::OK),
            ("invalid", StatusCode::BAD_GATEWAY),
            ("missing", StatusCode::BAD_GATEWAY),
        ] {
            let mut payload = json!({"model":"xai-literal"});
            payload[input_field] = if input_field == "input" {
                json!(text)
            } else {
                json!([{"role":"user","content":text}])
            };
            let request = http::Request::post(path)
                .header("authorization", "Bearer xai-count-caller")
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))?;
            let response = app.call(request).await?;
            assert_eq!(response.status(), status, "{path} {text}");
            if status == StatusCode::OK {
                assert_eq!(response.headers()["token-count-scope"], "text-only");
                assert_eq!(response.try_json::<Value>()?["input_tokens"], 0);
            } else {
                assert!(response.try_json::<Value>()?.get("input_tokens").is_none());
            }
        }
    }
    let log = fs::read_to_string(app.root().join("usage.log"))?;
    let rows: Vec<Value> = log
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    assert_eq!(rows.len(), 10);
    assert!(
        rows.iter()
            .all(|row| row["context"]["upstream_endpoint"] == "tokenize-text"
                && row["context"]["input_tokens"].is_null())
    );
    for (path, payload) in [
        (
            "/v1/responses/input_tokens",
            json!({
                "model":"xai-with-native-count-fallback","input":"fixture","instructions":"system"
            }),
        ),
        (
            "/v1/messages/count_tokens",
            json!({
                "model":"xai-with-native-count-fallback","messages":[{"role":"user","content":"fixture"}],"system":"system"
            }),
        ),
    ] {
        let request = http::Request::post(path)
            .header("authorization", "Bearer xai-count-caller")
            .header("content-type", "application/json")
            .body(Body::from(payload.to_string()))?;
        let response = app.call(request).await?;
        response.assert_ok();
        assert!(!response.headers().contains_key("token-count-scope"));
        assert_eq!(response.try_json::<Value>()?["input_tokens"], 17);
    }
    let log = fs::read_to_string(app.root().join("usage.log"))?;
    let entries: Vec<Value> = log
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    assert_eq!(entries.len(), 12);
    for entry in &entries[10..] {
        assert_eq!(
            entry["context"]["upstream_endpoint"],
            "responses/input_tokens"
        );
        assert!(entry["context"]["input_tokens"].is_null());
    }
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn ark_count_uses_native_tokenization_for_literal_text_only() -> Result<(), TestError> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new().route(
        "/api/v3/tokenization",
        axum::routing::post(
            |headers: http::HeaderMap, bytes: axum::body::Bytes| async move {
                let body: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(headers["authorization"], "Bearer ark-fixture");
                let [text] = body["text"].as_array().unwrap().as_slice() else {
                    panic!("分词请求必须仅发送一条文本");
                };
                assert_eq!(body, json!({"model":"ark-private","text":[text]}));
                let response = match text.as_str().unwrap() {
                    "  原文 " => json!({"data":[{"index":0,"total_tokens":2,"token_ids":[7,8]}]}),
                    "" => json!({"data":[{"index":0,"total_tokens":0,"token_ids":[]}]}),
                    "mismatch" => json!({"data":[{"index":0,"total_tokens":2,"token_ids":[7]}]}),
                    _ => panic!("意外的分词输入"),
                };
                (
                    [(http::header::CONTENT_TYPE, "application/json")],
                    response.to_string(),
                )
            },
        ),
    );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut app = app::<false>()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nARK_URL=http://{address}/api/v3\nARK_API_KEY=ark-fixture\nARK_COUNT_KEY=ark-caller\nCALLER_KEY=caller-fixture\nBEDROCK_CALLER_KEY=bedrock-caller\n"
        ),
    )?;
    for (path, input) in [
        ("/v1/responses/input_tokens", "input"),
        ("/v1/messages/count_tokens", "messages"),
    ] {
        for (model, text, system, status, count) in [
            ("ark-count", "  原文 ", None, StatusCode::OK, 2),
            ("ark-count", "", None, StatusCode::OK, 0),
            ("ark-count", "mismatch", None, StatusCode::BAD_GATEWAY, 0),
            (
                "ark-count",
                "blocked",
                Some("system"),
                StatusCode::BAD_REQUEST,
                0,
            ),
            ("ark-default", "blocked", None, StatusCode::BAD_REQUEST, 0),
        ] {
            let body = if input == "input" {
                json!({"model":model,"input":text,"instructions":system})
            } else {
                json!({"model":model,"messages":[{"role":"user","content":text}],"system":system})
            };
            let request = http::Request::post(path)
                .header("authorization", "Bearer ark-caller")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))?;
            let response = app.call(request).await?;
            assert_eq!(response.status(), status, "{path}/{text}");
            if status == StatusCode::OK {
                assert_eq!(response.headers()["token-count-scope"], "text-only");
                assert_eq!(response.try_json::<Value>()?["input_tokens"], count);
            }
        }
    }
    let log = fs::read_to_string(app.root().join("usage.log"))?;
    let rows = log
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(rows.len(), 6);
    assert!(
        rows.iter()
            .all(|row| row["context"]["upstream_endpoint"] == "tokenization"
                && row["context"]["input_tokens"].is_null()
                && row["context"]["output_tokens"].is_null())
    );
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn kimi_text_estimate_uses_native_endpoint_and_preserves_zero() -> Result<(), TestError> {
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGPg2S9/4D8DAAjEAqoqtepMAAAAAElFTkSuQmCC";
    const JPEG: &str = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/2wBDAQkJCQwLDBgNDRgyIRwhMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjL/wAARCAACAAIDASIAAhEBAxEB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAf/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/8QAFQEBAQAAAAAAAAAAAAAAAAAABAX/xAAUEQEAAAAAAAAAAAAAAAAAAAAA/9oADAMBAAIRAxEAPwCTgKgr/9k=";
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new().route(
        "/v1/tokenizers/estimate-token-count",
        axum::routing::post(|headers: http::HeaderMap, bytes: axum::body::Bytes| async move {
            assert_eq!(headers["authorization"], "Bearer kimi-fixture");
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            if body["messages"][0]["content"].is_array() {
                let url = body["messages"][0]["content"][1]["image_url"]["url"].as_str().unwrap();
                let count = if url == format!("data:image/jpeg;base64,{JPEG}") {
                    43
                } else {
                    assert_eq!(url, format!("data:image/png;base64,{PNG}"));
                    42
                };
                assert_eq!(body, json!({"model":"kimi-k3.1-pro","messages":[
                    {"role":"user","content":[
                        {"type":"text","text":"图片前"},
                        {"type":"image_url","image_url":{"url":url}},
                        {"type":"text","text":"图片后"}
                    ]}
                ]}));
                return ([(http::header::CONTENT_TYPE, "application/json")],
                    json!({"data":{"total_tokens":count}}).to_string());
            }
            if body["messages"][0]["role"] == "system" {
                assert_eq!(body, json!({"model":"kimi-k3.1-pro","messages":[
                    {"role":"system","content":" 指令 "},
                    {"role":"user","content":" 第一轮 "},
                    {"role":"assistant","content":" 回复 "},
                    {"role":"user","content":" 第二轮 "},
                ]}));
                return ([(http::header::CONTENT_TYPE, "application/json")],
                    json!({"data":{"total_tokens":12}}).to_string());
            }
            if body["messages"][0]["content"] == "Lookup" {
                assert_eq!(body["messages"], json!([
                    {"role":"user","content":"Lookup"},
                    {"role":"assistant","content":null,"tool_calls":[
                        {"id":"call_kimi","type":"function","function":{"name":"lookup","arguments":"{}"}},
                        {"id":"call_other","type":"function","function":{"name":"lookup","arguments":"{}"}}
                    ]},
                    {"role":"tool","tool_call_id":"call_other","content":"second"},
                    {"role":"tool","tool_call_id":"call_kimi","content":" found "}
                ]));
                return ([(http::header::CONTENT_TYPE, "application/json")],
                    json!({"data":{"total_tokens":31}}).to_string());
            }
            let text = body["messages"][0]["content"].as_str().unwrap();
            assert_eq!(body, json!({"model":"kimi-k3.1-pro","messages":[{"role":"user","content":text}]}));
            let response = match text {
                "  原文 " => json!({"data":{"total_tokens":8}}),
                "zero" => json!({"data":{"total_tokens":0}}),
                "negative" => json!({"data":{"total_tokens":-1}}),
                "missing" => json!({"data":{}}),
                "conflicting" => json!({"data":{"total_tokens":8},"error":{"message":"private upstream detail"}}),
                _ => panic!("意外的计数输入"),
            };
            ([(http::header::CONTENT_TYPE, "application/json")], response.to_string())
        }),
    );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut app = app::<false>()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nKIMI_URL=http://{address}/v1\nMOONSHOT_API_KEY=kimi-fixture\nKIMI_COUNT_KEY=kimi-caller\nCALLER_KEY=caller-fixture\nBEDROCK_CALLER_KEY=bedrock-caller\n"
        ),
    )?;
    for (path, responses) in [
        ("/v1/responses/input_tokens", true),
        ("/v1/messages/count_tokens", false),
    ] {
        for (model, text, status, count) in [
            ("kimi-count", "  原文 ", StatusCode::OK, Some(8)),
            ("kimi-count", "zero", StatusCode::OK, Some(0)),
            ("kimi-count", "negative", StatusCode::BAD_GATEWAY, None),
            ("kimi-count", "missing", StatusCode::BAD_GATEWAY, None),
            ("kimi-count", "conflicting", StatusCode::BAD_GATEWAY, None),
            ("kimi-default", "blocked", StatusCode::BAD_REQUEST, None),
        ] {
            let body = if responses {
                json!({"model":model,"input":text})
            } else {
                json!({"model":model,"messages":[{"role":"user","content":text}]})
            };
            let request = http::Request::post(path)
                .header("authorization", "Bearer kimi-caller")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))?;
            let response = app.call(request).await?;
            assert_eq!(response.status(), status, "{path}/{text}");
            if let Some(count) = count {
                assert_eq!(response.headers()["token-count-scope"], "text-only");
                assert_eq!(response.try_json::<Value>()?["input_tokens"], count);
            } else if text == "conflicting" {
                assert!(
                    !response
                        .try_json::<Value>()?
                        .to_string()
                        .contains("private upstream detail")
                );
            }
        }
        let history = json!([
            {"role":"user","content":" 第一轮 "},
            {"role":"assistant","content":" 回复 "},
            {"role":"user","content":" 第二轮 "},
        ]);
        let body = if responses {
            json!({"model":"kimi-count","input":history,"instructions":" 指令 "})
        } else {
            json!({"model":"kimi-count","messages":history,"system":" 指令 "})
        };
        let request = http::Request::post(path)
            .header("authorization", "Bearer kimi-caller")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))?;
        let response = app.call(request).await?;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(response.headers()["token-count-scope"], "text-only");
        assert_eq!(response.try_json::<Value>()?["input_tokens"], 12);

        for call_id in ["call_kimi", "call_unknown"] {
            let body = if responses {
                json!({"model":"kimi-count","input":[
                    {"role":"user","content":"Lookup"},
                    {"type":"function_call","name":"lookup","call_id":"call_kimi","arguments":"{}"},
                    {"type":"function_call","name":"lookup","call_id":"call_other","arguments":"{}"},
                    {"type":"function_call_output","call_id":"call_other","output":"second"},
                    {"type":"function_call_output","call_id":call_id,"output":" found "}
                ]})
            } else {
                json!({"model":"kimi-count","messages":[
                    {"role":"user","content":"Lookup"},
                    {"role":"assistant","content":[
                        {"type":"tool_use","name":"lookup","id":"call_kimi","input":{}},
                        {"type":"tool_use","name":"lookup","id":"call_other","input":{}}
                    ]},
                    {"role":"user","content":[
                        {"type":"tool_result","tool_use_id":"call_other","content":"second"},
                        {"type":"tool_result","tool_use_id":call_id,"content":" found "}
                    ]}
                ]})
            };
            let request = http::Request::post(path)
                .header("authorization", "Bearer kimi-caller")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))?;
            let response = app.call(request).await?;
            if call_id == "call_kimi" {
                assert_eq!(response.status(), StatusCode::OK, "{path}");
                assert_eq!(response.try_json::<Value>()?["input_tokens"], 31);
            } else {
                assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{path}");
            }
        }

        for (mime, image, count) in [
            ("image/png", PNG, Some(42)),
            ("image/jpeg", JPEG, Some(43)),
            ("image/jpeg", PNG, None),
        ] {
            let body = if responses {
                let url = format!("data:{mime};base64,{image}");
                json!({"model":"kimi-count","input":[{"role":"user","content":[
                    {"type":"input_text","text":"图片前"},
                    {"type":"input_image","image_url":url},
                    {"type":"input_text","text":"图片后"}
                ]}]})
            } else {
                json!({"model":"kimi-count","messages":[{"role":"user","content":[
                    {"type":"text","text":"图片前"},
                    {"type":"image","source":{"type":"base64","media_type":mime,"data":image}},
                    {"type":"text","text":"图片后"}
                ]}]})
            };
            let request = http::Request::post(path)
                .header("authorization", "Bearer kimi-caller")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))?;
            let response = app.call(request).await?;
            if let Some(count) = count {
                assert_eq!(response.status(), StatusCode::OK, "{path}/{mime}");
                assert_eq!(response.headers()["token-count-scope"], "text-and-images");
                assert_eq!(response.try_json::<Value>()?["input_tokens"], count);
            } else {
                assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{path}/{mime}");
            }
        }
    }
    for image in [
        json!({"type":"input_image","image_url":"https://example.invalid/image.png"}),
        json!({"type":"input_image","image_url":format!("data:image/jpeg;base64,{JPEG}"),"detail":42}),
    ] {
        let request = http::Request::post("/v1/responses/input_tokens")
            .header("authorization", "Bearer kimi-caller")
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"model":"kimi-count","input":[
                    {"role":"user","content":[image]}
                ]})
                .to_string(),
            ))?;
        assert_eq!(app.call(request).await?.status(), StatusCode::BAD_REQUEST);
    }
    let log = fs::read_to_string(app.root().join("usage.log"))?;
    let rows = log
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(rows.len(), 18);
    assert!(rows.iter().all(|row| {
        row["context"]["upstream_endpoint"] == "tokenizers/estimate-token-count"
            && row["context"]["input_tokens"].is_null()
            && row["context"]["output_tokens"].is_null()
    }));
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn glm_tokenizer_preserves_history_and_counts_total_input() -> Result<(), TestError> {
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGPg2S9/4D8DAAjEAqoqtepMAAAAAElFTkSuQmCC";
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new().route(
        "/api/paas/v4/tokenizer",
        axum::routing::post(|headers: http::HeaderMap, bytes: axum::body::Bytes| async move {
            assert_eq!(headers["authorization"], "Bearer glm-fixture");
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            if body["model"] == "glm-4.6v" {
                assert_eq!(body["messages"], json!([{"role":"user","content":[
                    {"type":"text","text":"描述图片"},
                    {"type":"image_url","image_url":{"url":format!("data:image/png;base64,{PNG}")}}
                ]}]));
                let usage = json!({"prompt_tokens":3,"image_tokens":20,"total_tokens":23});
                return ([(http::header::CONTENT_TYPE, "application/json")], json!({"usage":usage}).to_string());
            }
            assert_eq!(body["model"], "glm-5.3");
            let usage = match body["messages"][0]["content"].as_str() {
                Some("missing") => json!({"prompt_tokens":12}),
                Some("negative") => json!({"total_tokens":-1}),
                Some("zero") => json!({"total_tokens":0}),
                Some("with tools") => {
                    assert_eq!(body["tools"], json!([{"type":"function","function":{
                        "name":"lookup","description":"Find a record","parameters":{
                            "type":"object","properties":{"id":{"type":"string"}},"required":["id"]
                        }
                    }}]));
                    json!({"total_tokens":36})
                }
                Some(" 指令 ") => {
                    assert_eq!(body["messages"], json!([
                        {"role":"system","content":" 指令 "},
                        {"role":"user","content":" 第一轮 "},
                        {"role":"assistant","content":" 回复 "},
                        {"role":"user","content":" 第二轮 "}
                    ]));
                    json!({"prompt_tokens":10,"total_tokens":12})
                }
                _ => panic!("意外的分词请求"),
            };
            ([(http::header::CONTENT_TYPE, "application/json")], json!({"usage":usage}).to_string())
        }),
    );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut app = app::<false>()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nZAI_URL=http://{address}/api/paas/v4\nZAI_API_KEY=glm-fixture\nGLM_COUNT_KEY=glm-caller\nCALLER_KEY=caller-fixture\nBEDROCK_CALLER_KEY=bedrock-caller\n"
        ),
    )?;
    let history = json!([
        {"role":"user","content":" 第一轮 "},
        {"role":"assistant","content":" 回复 "},
        {"role":"user","content":" 第二轮 "},
    ]);
    for (path, responses) in [
        ("/v1/responses/input_tokens", true),
        ("/v1/messages/count_tokens", false),
    ] {
        for (text, count) in [
            ("history", Some(12)),
            ("zero", Some(0)),
            ("missing", None),
            ("negative", None),
        ] {
            let body = match (responses, text) {
                (true, "history") => {
                    json!({"model":"glm-count","input":history,"instructions":" 指令 "})
                }
                (false, "history") => {
                    json!({"model":"glm-count","messages":history,"system":" 指令 "})
                }
                (true, _) => json!({"model":"glm-count","input":text}),
                (false, _) => {
                    json!({"model":"glm-count","messages":[{"role":"user","content":text}]})
                }
            };
            let request = http::Request::post(path)
                .header("authorization", "Bearer glm-caller")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))?;
            let response = app.call(request).await?;
            if let Some(count) = count {
                assert_eq!(response.status(), StatusCode::OK, "{path}/{text}");
                assert_eq!(response.headers()["token-count-scope"], "text-only");
                assert_eq!(response.try_json::<Value>()?["input_tokens"], count);
            } else {
                assert_eq!(response.status(), StatusCode::BAD_GATEWAY, "{path}/{text}");
            }
        }
        let body = if responses {
            json!({"model":"glm-image-count","input":[{"role":"user","content":[
                {"type":"input_text","text":"描述图片"},
                {"type":"input_image","image_url":format!("data:image/png;base64,{PNG}")}
            ]}]})
        } else {
            json!({"model":"glm-image-count","messages":[{"role":"user","content":[
                {"type":"text","text":"描述图片"},
                {"type":"image","source":{"type":"base64","media_type":"image/png","data":PNG}}
            ]}]})
        };
        let request = http::Request::post(path)
            .header("authorization", "Bearer glm-caller")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))?;
        let response = app.call(request).await?;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(response.headers()["token-count-scope"], "text-and-images");
        assert_eq!(response.try_json::<Value>()?["input_tokens"], 23);
        let schema =
            json!({"type":"object","properties":{"id":{"type":"string"}},"required":["id"]});
        let mut body = if responses {
            json!({"model":"glm-count","input":"with tools","tools":[
                {"type":"function","name":"lookup","description":"Find a record","parameters":schema}
            ]})
        } else {
            json!({"model":"glm-count","messages":[{"role":"user","content":"with tools"}],"tools":[
                {"name":"lookup","description":"Find a record","input_schema":schema}
            ]})
        };
        for (strict, expected) in [(false, StatusCode::OK), (true, StatusCode::BAD_REQUEST)] {
            body["tools"][0]["strict"] = strict.into();
            let request = http::Request::post(path)
                .header("authorization", "Bearer glm-caller")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))?;
            let response = app.call(request).await?;
            assert_eq!(response.status(), expected, "{path}/{strict}");
            if !strict {
                assert_eq!(response.try_json::<Value>()?["input_tokens"], 36);
            }
        }
    }
    for (path, body) in [
        (
            "/v1/responses/input_tokens",
            json!({"model":"glm-count","input":[
                {"role":"user","content":"Lookup a record"},
                {"type":"function_call","name":"lookup","call_id":"call_glm","arguments":"{}"},
                {"type":"function_call_output","call_id":"call_glm","output":"found"}
            ]}),
        ),
        (
            "/v1/messages/count_tokens",
            json!({"model":"glm-count","messages":[
                {"role":"user","content":"Lookup a record"},
                {"role":"assistant","content":[
                    {"type":"tool_use","name":"lookup","id":"call_glm","input":{}}
                ]},
                {"role":"user","content":[
                    {"type":"tool_result","tool_use_id":"call_glm","content":"found"}
                ]}
            ]}),
        ),
    ] {
        let request = http::Request::post(path)
            .header("authorization", "Bearer glm-caller")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))?;
        assert_eq!(
            app.call(request).await?.status(),
            StatusCode::BAD_REQUEST,
            "{path}"
        );
    }
    let log = fs::read_to_string(app.root().join("usage.log"))?;
    let rows = log
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(rows.len(), 12);
    assert!(rows.iter().all(|row| {
        row["context"]["upstream_endpoint"] == "tokenizer"
            && row["context"]["input_tokens"].is_null()
            && row["context"]["output_tokens"].is_null()
    }));
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn qwen_counts_text_at_the_configured_native_dashscope_url() -> Result<(), TestError> {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let request_count = Arc::new(AtomicUsize::new(0));
    let router = axum::Router::new().route(
        "/api/v1/tokenizer",
        axum::routing::post({
            let request_count = Arc::clone(&request_count);
            move |headers: http::HeaderMap, bytes: axum::body::Bytes| {
                request_count.fetch_add(1, Ordering::SeqCst);
                async move {
                    assert_eq!(headers["authorization"], "Bearer qwen-count-fixture");
                    let body: Value = serde_json::from_slice(&bytes).unwrap();
                    let reply = match body["input"]["messages"][0]["content"].as_str() {
                        Some("missing") => json!({"usage":{"total_tokens":2}}),
                        Some("error") => json!({
                            "code":"InvalidParameter","message":"private upstream detail",
                            "usage":{"input_tokens":3}
                        }),
                        _ => {
                            assert_eq!(
                                body,
                                json!({
                                    "model":"qwen-plus","input":{"messages":[
                                        {"role":"system","content":" 指令 "},
                                        {"role":"user","content":" 原文 "}
                                    ]},"parameters":{}
                                })
                            );
                            json!({"usage":{"input_tokens":0,"total_tokens":7}})
                        }
                    };
                    (
                        [(http::header::CONTENT_TYPE, "application/json")],
                        reply.to_string(),
                    )
                }
            }
        }),
    );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut app = app::<false>()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nQWEN_URL=http://{address}/compatible-mode/v1\nDASHSCOPE_TOKENIZER_URL=http://{address}/api/v1\nDASHSCOPE_API_KEY=qwen-count-fixture\nQWEN_COUNT_KEY=qwen-caller\nCALLER_KEY=caller-fixture\nBEDROCK_CALLER_KEY=bedrock-caller\n"
        ),
    )?;
    for (path, responses) in [
        ("/v1/responses/input_tokens", true),
        ("/v1/messages/count_tokens", false),
    ] {
        for text in ["valid", "missing", "error"] {
            let body = match (responses, text) {
                (true, "valid") => {
                    json!({"model":"qwen-count","input":" 原文 ","instructions":" 指令 "})
                }
                (false, "valid") => {
                    json!({"model":"qwen-count","messages":[{"role":"user","content":" 原文 "}],"system":" 指令 "})
                }
                (true, _) => json!({"model":"qwen-count","input":text}),
                (false, _) => {
                    json!({"model":"qwen-count","messages":[{"role":"user","content":text}]})
                }
            };
            let request = http::Request::post(path)
                .header("authorization", "Bearer qwen-caller")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))?;
            let response = app.call(request).await?;
            if text != "valid" {
                assert_eq!(response.status(), StatusCode::BAD_GATEWAY, "{path}/{text}");
                assert!(
                    !response
                        .try_json::<Value>()?
                        .to_string()
                        .contains("private upstream detail")
                );
            } else {
                assert_eq!(response.status(), StatusCode::OK, "{path}");
                assert_eq!(response.headers()["token-count-scope"], "text-only");
                assert_eq!(response.try_json::<Value>()?["input_tokens"], 0);
            }
        }
    }
    assert_eq!(request_count.load(Ordering::SeqCst), 6);
    let log = fs::read_to_string(app.root().join("usage.log"))?;
    let rows = log
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(rows.len(), 6);
    assert!(rows.iter().all(|row| {
        row["context"]["upstream_endpoint"] == "tokenizer"
            && row["context"]["input_tokens"].is_null()
            && row["context"]["output_tokens"].is_null()
    }));
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn both_public_count_routes_use_mistral_native_counts() -> Result<(), TestError> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new()
        .route(
            "/v1/responses/input_tokens",
            axum::routing::post(
                |headers: http::HeaderMap, bytes: axum::body::Bytes| async move {
                    assert_eq!(headers["authorization"], "Bearer mistral-fixture");
                    let body: Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(body["model"], "mistral-private");
                    assert!(body.get("store").is_none());
                    assert!(body.get("max_output_tokens").is_none());
                    let prompt = body["input"]
                        .as_str()
                        .or(body["input"][0]["content"].as_str());
                    if matches!(prompt, Some("limited" | "limited-invalid")) {
                        return (
                            StatusCode::TOO_MANY_REQUESTS,
                            [(http::header::CONTENT_TYPE, "application/json")],
                            json!({"error":{"message":"fixture limit"}}).to_string(),
                        );
                    }
                    if body["input"] == "forbidden" {
                        return (
                            StatusCode::FORBIDDEN,
                            [(http::header::CONTENT_TYPE, "application/json")],
                            json!({"error":{"message":"fixture denial"},
                            "usage":{"input_tokens":30,"output_tokens":2}})
                            .to_string(),
                        );
                    }
                    let result = if body["input"] == "direct" {
                        json!({"object":"response.input_tokens","input_tokens":0})
                    } else if prompt == Some("invalid") {
                        json!({"object":"response.input_tokens","input_tokens":-1})
                    } else {
                        assert_eq!(body["input"][0]["role"], "user");
                        assert_eq!(prompt, Some("converted"));
                        json!({"object":"response.input_tokens","input_tokens":11})
                    };
                    (
                        StatusCode::OK,
                        [(http::header::CONTENT_TYPE, "application/json")],
                        result.to_string(),
                    )
                },
            ),
        )
        .route(
            "/backup/v1/responses/input_tokens",
            axum::routing::post(
                |headers: http::HeaderMap, bytes: axum::body::Bytes| async move {
                    assert_eq!(headers["authorization"], "Bearer openai-fixture");
                    let body: Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(body["model"], "openai-count-fixture");
                    let prompt = body["input"]
                        .as_str()
                        .or(body["input"][0]["content"].as_str());
                    let count = match prompt {
                        Some("limited") => json!({"input_tokens":17}),
                        Some("limited-invalid") => json!({"diagnostic":"fixture private detail"}),
                        _ => panic!("备用连接收到了意外的计数请求"),
                    };
                    (
                        [(http::header::CONTENT_TYPE, "application/json")],
                        count.to_string(),
                    )
                },
            ),
        );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut app = app::<true>()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nMISTRAL_URL=http://{address}/v1\nMISTRAL_API_KEY=mistral-fixture\nMISTRAL_CALLER_KEY=mistral-caller\nOPENAI_URL=http://{address}/backup/v1\nOPENAI_API_KEY=openai-fixture\nCALLER_KEY=caller-fixture\nBEDROCK_CALLER_KEY=bedrock-caller\n"
        ),
    )?;
    for (path, body, status, expected) in [
        (
            "/v1/responses/input_tokens",
            json!({"input":"forbidden"}),
            StatusCode::FORBIDDEN,
            Value::Null,
        ),
        (
            "/v1/responses/input_tokens",
            json!({"input":"direct"}),
            StatusCode::OK,
            json!({"object":"response.input_tokens","input_tokens":0}),
        ),
        (
            "/v1/messages/count_tokens",
            json!({"messages":[{"role":"user","content":"converted"}]}),
            StatusCode::OK,
            json!({"input_tokens":11}),
        ),
        (
            "/messages/count_tokens",
            json!({"messages":[{"role":"user","content":"invalid"}]}),
            StatusCode::BAD_GATEWAY,
            Value::Null,
        ),
        (
            "/v1/responses/input_tokens",
            json!({"input":"invalid"}),
            StatusCode::BAD_GATEWAY,
            Value::Null,
        ),
        (
            "/v1/responses/input_tokens",
            json!({"input":"limited"}),
            StatusCode::OK,
            json!({"object":"response.input_tokens","input_tokens":17}),
        ),
        (
            "/v1/messages/count_tokens",
            json!({"messages":[{"role":"user","content":"limited"}]}),
            StatusCode::OK,
            json!({"input_tokens":17}),
        ),
        (
            "/v1/responses/input_tokens",
            json!({"input":"limited-invalid"}),
            StatusCode::BAD_GATEWAY,
            Value::Null,
        ),
        (
            "/v1/messages/count_tokens",
            json!({"messages":[{"role":"user","content":"limited-invalid"}]}),
            StatusCode::BAD_GATEWAY,
            Value::Null,
        ),
    ] {
        let mut body = body;
        body["model"] = "mistral-public".into();
        let request = http::Request::post(path)
            .header("authorization", "Bearer mistral-caller")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))?;
        let response = app.call(request).await?;
        assert_eq!(response.status(), status, "{path}");
        if !expected.is_null() {
            assert_eq!(response.try_json::<Value>()?, expected);
        } else if status == StatusCode::BAD_GATEWAY {
            let body: Value = response.try_json()?;
            assert!(body.get("input_tokens").is_none());
            assert!(!body.to_string().contains("fixture private detail"));
            if path.contains("/responses/") {
                assert_eq!(body["error"]["code"], "invalid_upstream_response");
            } else {
                assert_eq!(body["error"]["type"], "api_error");
            }
        }
    }
    let log = fs::read_to_string(app.root().join("usage.log"))?;
    let rows: Vec<Value> = log
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    assert_eq!(rows.len(), 13);
    for row in &rows[3..5] {
        assert_eq!(row["context"]["provider"], "mistral");
        assert_eq!(row["context"]["outcome"], "invalid_upstream_response");
    }
    for pair in rows[5..].as_chunks::<2>().0.iter() {
        let primary = &pair[0]["context"];
        let fallback = &pair[1]["context"];
        assert_eq!(primary["provider"], "mistral");
        assert_eq!(primary["status"], 429);
        assert_eq!(fallback["provider"], "openai");
        assert_eq!(fallback["status"], 200);
        let request_id = primary["request_id"].as_str().unwrap();
        assert_eq!(fallback["request_id"], request_id);
    }
    for index in [10, 12] {
        assert_eq!(
            rows[index]["context"]["outcome"],
            "invalid_upstream_response"
        );
    }
    assert!(
        rows.iter()
            .all(|row| row["context"]["input_tokens"].is_null()
                && row["context"]["output_tokens"].is_null())
    );
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn cohere_literal_count_uses_the_native_tokenizer() -> Result<(), TestError> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new().route(
        "/cohere/v1/tokenize",
        axum::routing::post(
            |headers: http::HeaderMap, body: axum::body::Bytes| async move {
                assert_eq!(headers["authorization"], "Bearer cohere-fixture");
                let input: Value = serde_json::from_slice(&body).unwrap();
                let text = input["text"].as_str().unwrap();
                assert_eq!(input, json!({"model":"command-fixture","text":text}));
                let response = match text {
                    "  sample  " => r#"{"tokens":[11,7,5]}"#,
                    "zero" => r#"{"tokens":[]}"#,
                    "missing" => "{}",
                    "invalid" => r#"{"tokens":[-1]}"#,
                    _ => panic!("意外出站输入"),
                };
                ([(http::header::CONTENT_TYPE, "application/json")], response)
            },
        ),
    );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut app = app::<false>()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nCALLER_KEY=caller-fixture\nBEDROCK_CALLER_KEY=bedrock-caller\nCOHERE_URL=http://{address}/cohere/v2\nCOHERE_API_KEY=cohere-fixture\nCOHERE_COUNT_KEY=cohere-caller\n"
        ),
    )?;
    for (input, status) in [
        ("  sample  ", StatusCode::OK),
        ("zero", StatusCode::OK),
        ("missing", StatusCode::BAD_GATEWAY),
        ("invalid", StatusCode::BAD_GATEWAY),
        ("", StatusCode::BAD_REQUEST),
    ] {
        let count = if input == "zero" { 0 } else { 3 };
        for (path, body, expected) in [
            (
                "/v1/responses/input_tokens",
                json!({"model":"cohere-count","input":input}),
                json!({"object":"response.input_tokens","input_tokens":count}),
            ),
            (
                "/v1/messages/count_tokens",
                json!({"model":"cohere-count","messages":[{"role":"user","content":input}]}),
                json!({"input_tokens":count}),
            ),
        ] {
            let request = http::Request::post(path)
                .header("authorization", "Bearer cohere-caller")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))?;
            let response = app.call(request).await?;
            assert_eq!(response.status(), status, "{path}/{input}");
            if status == StatusCode::OK {
                assert_eq!(response.headers()["token-count-scope"], "text-only");
                assert_eq!(response.try_json::<Value>()?, expected);
            }
        }
    }
    for (path, body) in [
        (
            "/v1/responses/input_tokens",
            json!({"model":"cohere-count","input":"  sample  ","instructions":"系统指令"}),
        ),
        (
            "/v1/messages/count_tokens",
            json!({"model":"cohere-count","messages":[{"role":"user","content":[
                {"type":"text","text":"  sample"},{"type":"text","text":"  "}
            ]}]}),
        ),
    ] {
        let request = http::Request::post(path)
            .header("authorization", "Bearer cohere-caller")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))?;
        assert_eq!(
            app.call(request).await?.status(),
            StatusCode::BAD_REQUEST,
            "{path}"
        );
    }
    let log = fs::read_to_string(app.root().join("usage.log"))?;
    let rows: Vec<Value> = log
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    assert_eq!(rows.len(), 8);
    assert!(
        rows.iter()
            .all(|row| row["context"]["upstream_endpoint"] == "tokenize"
                && row["context"]["input_tokens"].is_null()
                && row["context"]["output_tokens"].is_null())
    );
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn public_count_routes_use_vertex_native_counts() -> Result<(), TestError> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new().route(
        "/v1/projects/fixture-project/locations/us-central1/publishers/google/models/gemini-fixture:countTokens",
        axum::routing::post(|headers: http::HeaderMap, body: axum::body::Bytes| async move {
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(headers["authorization"], "Bearer vertex-fixture");
            assert!(body.get("generateContentRequest").is_none());
            assert!(body.get("model").is_none());
            assert_eq!(body["systemInstruction"]["parts"], json!([{"text":"系统指令"}]));
            let response = match body["contents"][0]["parts"][0]["text"].as_str().unwrap() {
                "zero" => r#"{"totalTokens":0}"#,
                "invalid" => r#"{"totalTokens":-1}"#,
                input => panic!("未知夹具输入：{input}"),
            };
            ([(http::header::CONTENT_TYPE, "application/json")], response)
        }),
    );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut app = app::<false>()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nCALLER_KEY=caller-fixture\nVERTEX_COUNT_URL=http://{address}\nVERTEX_COUNT_TOKEN=vertex-fixture\nVERTEX_COUNT_KEY=vertex-caller\n"
        ),
    )?;
    for (input, status) in [
        ("zero", StatusCode::OK),
        ("invalid", StatusCode::BAD_GATEWAY),
    ] {
        for (path, body, expected) in [
            (
                "/v1/responses/input_tokens",
                json!({"model":"vertex-count","input":input,"instructions":"系统指令"}),
                json!({"object":"response.input_tokens","input_tokens":0}),
            ),
            (
                "/v1/messages/count_tokens",
                json!({"model":"vertex-count","messages":[{"role":"user","content":input}],"system":"系统指令"}),
                json!({"input_tokens":0}),
            ),
            (
                "/v1beta/models/vertex-count:countTokens",
                json!({"generateContentRequest":{"model":"models/vertex-count",
                    "contents":[{"role":"user","parts":[{"text":input}]}],
                    "systemInstruction":{"parts":[{"text":"系统指令"}]}}}),
                json!({"totalTokens":0}),
            ),
        ] {
            let request = http::Request::post(path)
                .header("authorization", "Bearer vertex-caller")
                .header("x-goog-api-key", "vertex-caller")
                .header("accept-language", "ja")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))?;
            let response = app.call(request).await?;
            assert_eq!(response.status(), status, "{path}/{input}");
            if status == StatusCode::OK {
                assert_eq!(response.try_json::<Value>()?, expected);
            } else {
                let error = response.try_json::<Value>()?;
                let error = &error["error"];
                let generic = "上流サービスは有効なトークン数を返しませんでした。";
                match path {
                    "/v1/responses/input_tokens" => {
                        assert_eq!(error["code"], "invalid_upstream_response");
                        assert_eq!(error["message"], generic);
                    }
                    "/v1/messages/count_tokens" => {
                        assert_eq!(error["type"], "api_error");
                        assert_eq!(error["message"], generic);
                    }
                    _ => {
                        assert_eq!(error["code"], 502);
                        assert_eq!(error["status"], "UNAVAILABLE");
                        assert_eq!(
                            error["message"],
                            "上流サービスは有効な Gemini トークン数を返しませんでした。"
                        );
                    }
                }
            }
        }
    }
    let request = http::Request::post("/v1beta/models/vertex-count:countTokens")
        .header("x-goog-api-key", "vertex-caller")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"generateContentRequest":{"model":"models/gemini-fixture",
                "contents":[{"role":"user","parts":[{"text":"不得出站"}]}]}})
            .to_string(),
        ))?;
    assert_eq!(app.call(request).await?.status(), StatusCode::BAD_REQUEST);
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn azure_count_uses_compatible_path_and_preserves_upstream_rejection() -> Result<(), TestError>
{
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new().route(
        "/openai/v1/responses/input_tokens",
        axum::routing::post(
            |headers: http::HeaderMap, body: axum::body::Bytes| async move {
                let input: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(headers["api-key"], "azure-fixture");
                assert!(!headers.contains_key("authorization"));
                assert_eq!(input["model"], "private-deployment");
                let (status, response) = if input["input"] == "count me" {
                    (StatusCode::OK, json!({"input_tokens":7}))
                } else {
                    assert_eq!(input["input"][0]["content"], "missing");
                    (
                        StatusCode::NOT_FOUND,
                        json!({"error":{"message":"private upstream detail"}}),
                    )
                };
                (
                    status,
                    [(http::header::CONTENT_TYPE, "application/json")],
                    response.to_string(),
                )
            },
        ),
    );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut app = app::<true>()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nAZURE_OPENAI_URL=http://{address}\nAZURE_OPENAI_API_KEY=azure-fixture\nAZURE_COUNT_KEY=azure-caller\nCALLER_KEY=caller-fixture\nBEDROCK_CALLER_KEY=bedrock-caller\n"
        ),
    )?;
    for (path, body, status) in [
        (
            "/v1/responses/input_tokens",
            json!({"model":"azure-count","input":"count me"}),
            StatusCode::OK,
        ),
        (
            "/v1/messages/count_tokens",
            json!({"model":"azure-count","messages":[{"role":"user","content":"missing"}]}),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let request = http::Request::post(path)
            .header("authorization", "Bearer azure-caller")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))?;
        let response = app.call(request).await?;
        assert_eq!(response.status(), status, "{path}");
        let body = response.try_json::<Value>()?;
        if status == StatusCode::OK {
            assert_eq!(
                body,
                json!({"object":"response.input_tokens","input_tokens":7})
            );
        } else {
            assert_eq!(body["error"]["type"], "not_found_error");
            assert!(!body.to_string().contains("private upstream detail"));
        }
    }
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn minimax_estimates_conversation_history_through_both_protocols() -> Result<(), TestError> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new().route(
        "/v1/responses/input_tokens",
        axum::routing::post(
            |headers: http::HeaderMap, body: axum::body::Bytes| async move {
                assert_eq!(headers["authorization"], "Bearer minimax-fixture");
                let body: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(body["model"], "MiniMax-M3.1-Flash");
                let result =
                    if body["input"] == "missing" || body["input"][0]["content"] == "missing" {
                        json!({"object":"response.input_tokens"})
                    } else {
                        assert_eq!(body["instructions"], "Count the conversation");
                        assert_eq!(body["input"][0]["role"], "user");
                        assert_eq!(body["input"][0]["content"], "Question");
                        assert_eq!(body["input"][1]["role"], "assistant");
                        assert_eq!(body["input"][1]["content"], "Answer");
                        assert_eq!(body["input"][2]["role"], "user");
                        assert_eq!(body["input"][2]["content"], "Follow-up");
                        assert_eq!(body["input"].as_array().unwrap().len(), 3);
                        json!({"object":"response.input_tokens","input_tokens":0})
                    };
                (
                    [(http::header::CONTENT_TYPE, "application/json")],
                    result.to_string(),
                )
            },
        ),
    );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut app = app::<false>()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nMINIMAX_COUNT_URL=http://{address}/v1\nMINIMAX_API_KEY=minimax-fixture\nMINIMAX_COUNT_KEY=minimax-caller\nCALLER_KEY=caller-fixture\nBEDROCK_CALLER_KEY=bedrock-caller\n"
        ),
    )?;
    let history = json!([
        {"role":"user","content":"Question"},
        {"role":"assistant","content":"Answer"},
        {"role":"user","content":"Follow-up"},
    ]);
    for (path, body, expected) in [
        (
            "/v1/responses/input_tokens",
            json!({"model":"minimax-count","instructions":"Count the conversation","input":history}),
            json!({"object":"response.input_tokens","input_tokens":0}),
        ),
        (
            "/v1/messages/count_tokens",
            json!({"model":"minimax-count","system":"Count the conversation","messages":history}),
            json!({"input_tokens":0}),
        ),
    ] {
        let request = http::Request::post(path)
            .header("authorization", "Bearer minimax-caller")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))?;
        let response = app.call(request).await?;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert!(!response.headers().contains_key("token-count-scope"));
        assert_eq!(response.try_json::<Value>()?, expected);
    }
    for (path, body) in [
        (
            "/v1/responses/input_tokens",
            json!({"model":"minimax-count","input":"missing"}),
        ),
        (
            "/v1/messages/count_tokens",
            json!({"model":"minimax-count","messages":[{"role":"user","content":"missing"}]}),
        ),
    ] {
        let request = http::Request::post(path)
            .header("authorization", "Bearer minimax-caller")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))?;
        assert_eq!(
            app.call(request).await?.status(),
            StatusCode::BAD_GATEWAY,
            "{path}"
        );
    }
    let log = fs::read_to_string(app.root().join("usage.log"))?;
    let rows = log
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|row| {
        row["context"]["upstream_endpoint"] == "responses/input_tokens"
            && row["context"]["input_tokens"].is_null()
            && row["context"]["output_tokens"].is_null()
    }));
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn native_anthropic_count_validates_the_reported_total() -> Result<(), TestError> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let router = axum::Router::new().route(
        "/v1/messages/count_tokens",
        axum::routing::post(
            |headers: http::HeaderMap, body: axum::body::Bytes| async move {
                let input: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(headers["x-api-key"], "claude-fixture");
                assert_eq!(input["model"], "claude-private");
                let response = match input["messages"][0]["content"].as_str().unwrap() {
                    "zero" => json!({"input_tokens":0,"fixture_metadata":true}),
                    "missing" => json!({}),
                    "negative" => json!({"input_tokens":-1}),
                    _ => panic!("unexpected count fixture"),
                };
                (
                    [(http::header::CONTENT_TYPE, "application/json")],
                    response.to_string(),
                )
            },
        ),
    );
    let upstream = tokio::spawn(async move { axum::serve(listener, router).await });
    let mut app = app::<true>()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nANTHROPIC_URL=http://{address}/v1\nANTHROPIC_API_KEY=claude-fixture\nCALLER_KEY=caller-fixture\nBEDROCK_CALLER_KEY=bedrock-caller\n"
        ),
    )?;
    for (input, status) in [
        ("zero", StatusCode::OK),
        ("missing", StatusCode::BAD_GATEWAY),
        ("negative", StatusCode::BAD_GATEWAY),
    ] {
        let body = json!({"model":"claude-public","messages":[{"role":"user","content":input}]});
        let request = http::Request::post("/v1/messages/count_tokens")
            .header("x-api-key", "caller-fixture")
            .header("accept-language", "fr")
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))?;
        let response = app.call(request).await?;
        assert_eq!(response.status(), status);
        let data = response.try_json::<Value>()?;
        if status == StatusCode::OK {
            assert_eq!(data, json!({"input_tokens":0,"fixture_metadata":true}));
        } else {
            assert_eq!(data["error"]["type"], "api_error");
            assert_eq!(
                data["error"]["message"],
                "Le fournisseur n’a pas renvoyé de nombre de jetons valide."
            );
        }
    }
    let log = fs::read_to_string(app.root().join("usage.log"))?;
    let rows: Vec<Value> = log
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    assert_eq!(rows.len(), 3);
    assert!(
        rows.iter()
            .all(|row| row["context"]["input_tokens"].is_null()
                && row["context"]["output_tokens"].is_null())
    );
    upstream.abort();
    Ok(())
}

#[tokio::test]
async fn ollama_native_connection_cannot_publish_count_routes() -> Result<(), TestError> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let mut app = app::<false>()?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nCALLER_KEY=caller-fixture\nBEDROCK_CALLER_KEY=bedrock-caller\nOLLAMA_COUNT_FIXTURE=true\nOLLAMA_URL=http://{}\n",
            listener.local_addr()?
        ),
    )?;
    let error = app
        .boot()
        .await
        .expect_err("原生 Ollama 连接不提供计数端点");
    let detail = format!("{error:?}");
    assert!(detail.contains("公开模型 ollama-count 的端点"), "{detail}");
    assert!(
        timeout(Duration::from_millis(100), listener.accept())
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn root_aliases_are_opt_in() -> Result<(), TestError> {
    let mut app = app::<false>()?;
    fs::write(
        app.root().join(".env.testing"),
        "AI_GATEWAY_ENABLED=true\nCALLER_KEY=caller-fixture\nBEDROCK_CALLER_KEY=bedrock-caller\n",
    )?;
    assert_eq!(app.get("/models").await?.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        app.get("/v1/models").await?.status(),
        StatusCode::UNAUTHORIZED
    );
    Ok(())
}
