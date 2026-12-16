use std::{sync::Arc, time::Duration};

use openrust::{
    contracts::http::Kernel as _,
    database::{self, query},
    foundation::configuration::Routing,
    http::{HttpError, Json, Request},
    routing::{Router, RoutingError},
    testing::TestApp,
    validation::{Query, Rule, Rules, Valid, ValidatesRequest},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Deserialize, Serialize, database::Json)]
struct Preferences {
    #[serde(alias = "language")]
    locale: String,
}

#[openrust::input]
struct Profile {
    preferences: Preferences,
    #[validate(required_if(preferences, json!({"locale":"fr"})))]
    confirm: Option<String>,
}

#[derive(Deserialize, Serialize, database::Json)]
#[serde(transparent)]
struct JsonSetting(Value);

#[openrust::input]
#[derive(Serialize, database::Json)]
struct StoredPreferences {
    locale: String,
    #[serde(default, skip_serializing)]
    #[validate(required, min_length(3))]
    request_code: String,
}

#[openrust::input]
#[validate(anyone)]
struct StorePreferences {
    preferences: StoredPreferences,
}

async fn persist(
    Valid(input): Valid<StorePreferences>,
) -> Result<Json<StoredPreferences>, HttpError> {
    let preferences = input.preferences;
    query!("CREATE TABLE IF NOT EXISTS validated_preferences (settings JSON NOT NULL)")
        .statement()
        .await?;
    let stored = query!(
        "INSERT INTO validated_preferences (settings) VALUES ({preferences}) RETURNING settings"
    )
    .scalar::<StoredPreferences>()
    .await?
    .expect("应返回写入的偏好设置");
    assert!(stored.request_code.is_empty());
    Ok(Json(stored))
}

#[openrust::input]
struct Settings {
    preferences: Preferences,
    #[validate(required_if(preferences, json!({"locale":"fr"})))]
    confirmation: Option<String>,
    #[validate(present)]
    preferences_override: Option<Preferences>,
    profile: Option<Profile>,
    subscriptions: Option<Vec<Preferences>>,
    #[validate(required_if(subscriptions, json!([{"locale":"fr"}])))]
    subscription_confirmation: Option<String>,
    marker: Option<JsonSetting>,
    #[validate(required_if(marker, true))]
    boolean_confirmation: Option<String>,
    #[validate(required_if(marker, 1.0))]
    numeric_confirmation: Option<String>,
    object_confirmation: Option<String>,
    markers: Option<Vec<JsonSetting>>,
    #[validate(required_if(markers, json!([true, 1.0])))]
    list_confirmation: Option<String>,
}

impl ValidatesRequest for Settings {
    async fn authorize(_: &mut Request) -> Result<bool, HttpError> {
        Ok(true)
    }

    async fn fluent_rules(&self, _: &mut Request, rules: Rules) -> Result<Rules, HttpError> {
        Ok(rules.field(
            "object_confirmation",
            [Rule::required_if_value(
                "marker",
                json!({"enabled": true, "revision": 1.0}),
            )],
        ))
    }
}

#[openrust::query]
struct PreferencesQuery {
    preferences: Preferences,
    #[validate(prohibited_if(preferences, json!({"locale":"fr"})))]
    confirm: String,
}

async fn store(Valid(input): Valid<Settings>) -> Result<Json<Preferences>, HttpError> {
    let preferences = input.preferences;
    let value = query!("SELECT {preferences}")
        .scalar::<Preferences>()
        .await?
        .expect("查询应返回 JSON 参数的值");
    Ok(Json(value))
}

fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.post("/preferences", store);
    router.post("/stored-preferences", persist);
    router.get(
        "/preferences",
        |Query(input): Query<PreferencesQuery>| async move { Json(input.preferences) },
    );
    Ok(())
}

#[tokio::test]
async fn validated_json_uses_the_canonical_serde_value_over_http() {
    let app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| Ok([
                ("app".into(), json!({"locale":"en","debug":true})),
                ("database".into(), json!({"default":"main","connections":{"main":{"driver":"sqlite","database":":memory:"}}})),
            ].into()))
            .with_route_files(Routing::default().api(routes))
    })
    .unwrap();
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let post = |body: Value| {
        client
            .post(format!("http://{address}/api/preferences"))
            .header("accept", "application/json")
            .json(&body)
            .send()
    };

    let persist = |request_code: &str| {
        client
            .post(format!("http://{address}/api/stored-preferences"))
            .header("accept", "application/json")
            .json(&json!({"preferences":{"locale":"en","request_code":request_code}}))
            .send()
    };
    let response = persist("ab").await.unwrap();
    assert_eq!(response.status(), 422);
    let errors = response.json::<Value>().await.unwrap();
    assert!(errors["errors"]["preferences.request_code"].is_array());
    let response = persist("abc").await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"locale":"en"})
    );

    for spelling in [
        json!({"locale":"fr"}),
        json!({"language":"fr","ignored":true}),
    ] {
        let response = post(json!({"preferences":spelling,"preferences_override":null}))
            .await
            .unwrap();
        let status = response.status();
        let body = response.text().await.unwrap();
        assert_eq!(status, 422, "{body}");
        let errors = serde_json::from_str::<Value>(&body).unwrap();
        assert!(errors["errors"]["confirmation"].is_array(), "{errors}");
        assert!(
            errors["errors"].get("preferences_override").is_none(),
            "{errors}"
        );
    }

    let missing = post(json!({"preferences":{"locale":"en"}})).await.unwrap();
    assert_eq!(missing.status(), 422);
    assert!(missing.json::<Value>().await.unwrap()["errors"]["preferences_override"].is_array());

    let invalid = post(json!({
        "preferences":{"locale":"en"},
        "preferences_override":null,
        "profile":{"preferences":{"language":"fr"}},
        "subscriptions":[{"language":"fr"}],
    }))
    .await
    .unwrap();
    let status = invalid.status();
    let body = invalid.text().await.unwrap();
    assert_eq!(status, 422, "{body}");
    let errors = serde_json::from_str::<Value>(&body).unwrap();
    assert!(errors["errors"]["profile.confirm"].is_array(), "{errors}");
    assert!(
        errors["errors"]["subscription_confirmation"].is_array(),
        "{errors}"
    );

    let valid = post(json!({
        "preferences":{"language":"fr"},
        "confirmation":"yes",
        "preferences_override":null,
        "profile":{"preferences":{"language":"fr"},"confirm":"yes"},
        "subscriptions":[{"language":"fr"}],
        "subscription_confirmation":"yes",
    }))
    .await
    .unwrap();
    let status = valid.status();
    let body = valid.text().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        json!({"locale":"fr"})
    );

    for (marker, confirmation) in [
        (json!("yes"), Some("boolean_confirmation")),
        (json!(true), Some("boolean_confirmation")),
        (json!(1), Some("numeric_confirmation")),
        (json!(1.0), Some("numeric_confirmation")),
        (json!({"enabled": "yes", "revision": 1.0}), None),
        (json!({"enabled": true, "revision": 1}), None),
        (
            json!({"enabled": true, "revision": 1.0}),
            Some("object_confirmation"),
        ),
    ] {
        let response = post(json!({
            "preferences":{"locale":"en"},
            "preferences_override":null,
            "marker":marker,
        }))
        .await
        .unwrap();
        let status = response.status();
        let body = response.text().await.unwrap();
        if let Some(confirmation) = confirmation {
            assert_eq!(status, 422, "{body}");
            let errors = serde_json::from_str::<Value>(&body).unwrap();
            assert!(errors["errors"][confirmation].is_array(), "{errors}");
        } else {
            assert_eq!(status, 200, "{body}");
        }
    }

    let response = post(json!({
        "preferences":{"locale":"en"},
        "preferences_override":null,
        "markers":["yes", 1],
    }))
    .await
    .unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert_eq!(status, 422, "{body}");
    let errors = serde_json::from_str::<Value>(&body).unwrap();
    assert!(errors["errors"]["list_confirmation"].is_array(), "{errors}");

    let get = || {
        client
            .get(format!("http://{address}/api/preferences"))
            .header("accept", "application/json")
    };
    let response = get()
        .query(&[("preferences[language]", "fr"), ("confirm", "yes")])
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert_eq!(status, 400, "{body}");
    assert!(serde_json::from_str::<Value>(&body).unwrap()["errors"]["confirm"].is_array());

    let response = get()
        .query(&[("preferences[language]", "en"), ("confirm", "yes")])
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        json!({"locale":"en"})
    );
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}
