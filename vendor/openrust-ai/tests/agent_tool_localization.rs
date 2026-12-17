mod support;

use openrust::{
    foundation::configuration::Routing,
    http::{HttpError, Response, StatusCode},
    json_schema::{JsonSchemaTypeFactory, Type},
    support::facades::{Lang, Route},
    testing::TestApp,
};
use openrust_ai::{Agent, AgentTool, CanActAsTool, LoadSkill, SimilaritySearch, Skill, Tool};
use serde_json::Value;

struct ChildAgent;

impl Agent for ChildAgent {
    fn instructions(&self) -> &str {
        ""
    }
}

impl CanActAsTool for ChildAgent {
    fn name(&self) -> &str {
        "custom_agent"
    }

    fn description(&self) -> &str {
        "Custom tool description"
    }
}

#[tokio::test]
async fn shared_agent_tool_obeys_concurrent_http_locales_overrides_and_fallback()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use futures_util::StreamExt;
    use openrust::contracts::http::Kernel as _;
    use std::{
        fs,
        sync::{Arc, LazyLock},
    };

    static TOOL: LazyLock<AgentTool<ChildAgent>> = LazyLock::new(|| AgentTool::new(ChildAgent));
    let app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/schema", || async {
                    let description = TOOL.localized_description().into_owned();
                    tokio::task::yield_now().await;
                    let schema = Type::from(TOOL.schema(JsonSchemaTypeFactory)).to_array().unwrap();
                    Response::json(StatusCode::OK, serde_json::json!({
                        "description":description,"task":schema["properties"]["task"]["description"]
                    }))
                }).map(drop)
            }))
    })?;
    let overrides = app.app().lang_path("vendor/ai/fr");
    fs::create_dir_all(&overrides)?;
    fs::write(
        overrides.join("tools.json"),
        r#"{"agent":{"task":"Tâche personnalisée"}}"#,
    )?;
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await?;
    let kernel = Arc::new(kernel);
    let mut requests = Vec::new();
    for locale in [
        "ar", "de", "en", "es", "fr", "hi", "id", "it", "ja", "ko", "nl", "pt", "ru", "th", "tr",
        "vi", "zh-Hans", "zh-Hant", "sv",
    ] {
        let catalog = if locale == "sv" { "en" } else { locale };
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("lang")
            .join(catalog)
            .join("tools.json");
        let mut expected: Value = serde_json::from_slice(&fs::read(path)?)?;
        if locale == "fr" {
            expected["agent"]["task"] = "Tâche personnalisée".into();
        }
        let request = http::Request::get("/schema")
            .header("accept-language", locale)
            .body(Default::default())?;
        let kernel = kernel.clone();
        requests.push(async move {
            let response = kernel.handle_transport(request).await;
            assert_eq!(response.status(), StatusCode::OK, "{locale}");
            let mut stream = response.into_body().into_data_stream();
            let mut bytes = Vec::new();
            while let Some(chunk) = stream.next().await {
                bytes.extend_from_slice(&chunk?);
            }
            let result: Value = serde_json::from_slice(&bytes)?;
            assert_eq!(
                result["description"],
                expected["agent"]["description"]
                    .as_str()
                    .unwrap()
                    .replace(":agent", "ChildAgent"),
                "{locale}"
            );
            assert_eq!(result["task"], expected["agent"]["task"], "{locale}");
            Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
        });
    }
    futures_util::future::try_join_all(requests).await?;
    Ok(())
}

#[tokio::test]
async fn built_in_tool_metadata_uses_the_request_locale_and_keeps_tool_contracts()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let default = AgentTool::new(ChildAgent);
    assert!(default.description().contains("ChildAgent"));
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(support::config)
            .with_route_files(Routing::default().web(|| {
                Route::get("/tools", || async {
                    let default = AgentTool::new(ChildAgent);
                    let custom = ChildAgent.into_tool();
                    let search = SimilaritySearch::using(|_| Box::pin(async { Ok(Vec::new()) }));
                    let custom_search =
                        SimilaritySearch::using(|_| Box::pin(async { Ok(Vec::new()) }))
                            .with_description("Search the catalog.");
                    let skill = LoadSkill::new([Skill::new(
                        "fixture",
                        "Catalog instructions",
                        "Keep this body private.",
                    )]);
                    assert_eq!(default.name(), "ChildAgent");
                    assert_eq!(custom.name(), "custom_agent");
                    for locale in [
                        "ar", "de", "en", "es", "fr", "hi", "id", "it", "ja", "ko", "nl", "pt",
                        "ru", "th", "tr", "vi", "zh-Hans", "zh-Hant",
                    ] {
                        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                            .join("lang")
                            .join(locale)
                            .join("tools.json");
                        let catalog: Value =
                            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
                        Lang::with_locale(locale, async {
                            let text = &catalog["agent"];
                            let expected = text["description"]
                                .as_str()
                                .unwrap()
                                .replace(":agent", "ChildAgent");
                            assert_eq!(default.localized_description(), expected, "{locale}");
                            assert_eq!(AgentTool::new(ChildAgent).description(), expected);
                            assert_eq!(custom.localized_description(), "Custom tool description");
                            for tool in [&default, &custom] {
                                let schema = Type::from(tool.schema(JsonSchemaTypeFactory))
                                    .to_array()
                                    .unwrap();
                                assert_eq!(
                                    schema["properties"]["task"]["description"],
                                    text["task"]
                                );
                                assert_eq!(schema["required"], serde_json::json!(["task"]));
                            }
                            let text = &catalog["similarity_search"];
                            assert_eq!(
                                search.localized_description(),
                                text["description"].as_str().unwrap()
                            );
                            assert_eq!(
                                custom_search.localized_description(),
                                "Search the catalog."
                            );
                            let schema = Type::from(search.schema(JsonSchemaTypeFactory))
                                .to_array()
                                .unwrap();
                            assert_eq!(schema["properties"]["query"]["description"], text["query"]);
                            assert_eq!(schema["required"], serde_json::json!(["query"]));

                            let text = &catalog["load_skill"];
                            let description = format!(
                                "{}\n\n{}\n- fixture: Catalog instructions",
                                text["description"].as_str().unwrap(),
                                text["available"].as_str().unwrap()
                            );
                            assert_eq!(skill.localized_description(), description);
                            let schema = Type::from(skill.schema(JsonSchemaTypeFactory))
                                .to_array()
                                .unwrap();
                            assert_eq!(schema["properties"]["name"]["description"], text["name"]);
                            assert_eq!(schema["properties"]["path"]["description"], text["path"]);
                            assert_eq!(
                                schema["properties"]["name"]["enum"],
                                serde_json::json!(["fixture"])
                            );
                            assert_eq!(schema["required"], serde_json::json!(["name"]));
                        })
                        .await
                        .unwrap();
                    }
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })
                .map(drop)
            }))
    })?;
    assert_eq!(app.get("/tools").await?.status(), StatusCode::OK);
    Ok(())
}
