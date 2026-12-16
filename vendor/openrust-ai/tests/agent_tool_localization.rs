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
