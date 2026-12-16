use openrust::{
    config::{
        Environment, Section,
        social::{Credentials, Social},
    },
    container::Container,
    foundation::configuration::Routing,
    http::{Response, StatusCode},
    testing::TestApp,
};
use openrust_socialite::SocialiteServiceProvider;
use serde_json::{Value, json};

#[tokio::test]
async fn social_client_configuration_is_available_to_http_and_isolated_per_application() {
    fn app(client_id: &'static str, explicit: bool) -> TestApp {
        TestApp::create(|builder| {
            let builder = if explicit {
                builder.with_config(|_, _| {
                    Ok([
                        ("app".into(), json!({"locale":"en"})),
                        (
                            "social".into(),
                            json!({"github_url":"https://configured.example.test"}),
                        ),
                    ]
                    .into())
                })
            } else {
                builder.with_config(|_, _| Ok([("app".into(), json!({"locale":"en"}))].into()))
            };
            builder
                .with_envs([
                    ("GITHUB_ENTERPRISE_CLIENT_ID", client_id),
                    ("GITHUB_ENTERPRISE_CLIENT_SECRET", "fixture-value"),
                    (
                        "GITHUB_ENTERPRISE_REDIRECT_URI",
                        "/auth/github-enterprise/callback",
                    ),
                    ("INCOMPLETE_CLIENT_ID", "missing-secret"),
                    ("MICROSOFT_TENANT", "organizations"),
                ])
                .with_providers(vec![Box::new(SocialiteServiceProvider)])
                .with_route_files(Routing::default().api(
                    |router: &mut openrust::routing::Router| {
                        router.get("/social-configuration", || async {
                            let config: Section<Social> =
                                Container::get_instance().config()?.section()?;
                            let provider = config.client("GitHub-Enterprise");
                            let response = json!({
                                "client_id": provider.map(|client| client.client_id.as_str()),
                                "redirect": provider.and_then(|client| client.redirect.as_deref()),
                                "github_url": config.github_url,
                                "microsoft_tenant": config.microsoft_tenant,
                                "incomplete": config.client("incomplete").is_some(),
                                "debug_redacted": !format!("{config:?}").contains("fixture-value"),
                            });
                            Response::json(StatusCode::OK, response).map_err(openrust::Error::from)
                        });
                        Ok(())
                    },
                ))
        })
        .unwrap()
    }

    for client_id in ["consumer-one", "consumer-two"] {
        let result: Value = app(client_id, false)
            .get("/api/social-configuration")
            .await
            .unwrap()
            .assert_ok()
            .try_json()
            .unwrap();
        assert_eq!(
            result,
            json!({
                "client_id": client_id,
                "redirect": "/auth/github-enterprise/callback",
                "github_url": "https://github.com",
                "microsoft_tenant": "organizations",
                "incomplete": false,
                "debug_redacted": true,
            })
        );
    }
    let result: Value = app("ignored-environment", true)
        .get("/api/social-configuration")
        .await
        .unwrap()
        .assert_ok()
        .try_json()
        .unwrap();
    assert_eq!(result["client_id"], Value::Null);
    assert_eq!(result["github_url"], "https://configured.example.test");
    assert_eq!(result["microsoft_tenant"], "common");

    let environment: Environment = [("ID_CLIENT_ID", "id"), ("ID_CLIENT_SECRET", "key")]
        .into_iter()
        .collect();
    assert_eq!(Social::env_prefix("github-enterprise"), "GITHUB_ENTERPRISE");
    assert_eq!(
        Credentials::from_env(&environment, "ID").unwrap().redirect,
        None
    );
}
