use openrust::{
    auth::social::Provider,
    database::{self, Json as DatabaseJson},
    foundation::configuration::Routing,
    http::Json,
    routing::{Params, Router},
    testing::TestApp,
};
use serde_json::{Value, json};

async fn round_trip(Params(provider): Params<Provider>) -> openrust::Result<Json<Value>> {
    database::query!("CREATE TEMP TABLE account_providers (provider TEXT)")
        .statement()
        .await?;
    let missing: Option<Provider> = None;
    database::query!("INSERT INTO account_providers VALUES ({provider}), ({missing})")
        .statement()
        .await?;
    let stored = database::query!("SELECT provider FROM account_providers ORDER BY rowid")
        .select_as::<Option<Provider>>()
        .await?;
    let providers = vec![Provider::GOOGLE, Provider::GITHUB, Provider::MICROSOFT];
    let DatabaseJson(decoded) = database::query!("SELECT {providers}")
        .scalar::<DatabaseJson<Vec<Provider>>>()
        .await?
        .unwrap();
    Ok(Json(json!({
        "provider": provider,
        "stored": stored,
        "providers": decoded,
    })))
}

#[tokio::test]
async fn route_parameter_round_trips_as_a_database_provider_name() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en"})),
                    ("database".into(), json!({
                        "default": "sqlite",
                        "connections": {"sqlite": {"driver": "sqlite", "database": ":memory:", "max_connections": 1}},
                    })),
                ].into())
            })
            .with_routing(Routing::default().api(|router: &mut Router| {
                router.get("/social/{provider}", round_trip)?;
                Ok(())
            }))
    }).unwrap();
    let response = app.get("/api/social/work-sso").await.unwrap();
    assert_eq!(
        response.assert_ok().json::<Value>().unwrap(),
        json!({
            "provider": "work-sso",
            "stored": ["work-sso", null],
            "providers": ["google", "github", "microsoft"],
        })
    );
}
