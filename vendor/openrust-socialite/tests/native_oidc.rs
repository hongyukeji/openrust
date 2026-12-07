use std::sync::Arc;

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use openrust::{
    auth::social::{self, Driver, Profile, Provider, Tokens},
    foundation::configuration::Routing,
    http::{
        Json, RedirectResponse,
        client::{Factory, Response},
    },
    routing::Params,
    testing::{MakesHttpRequests, TestApp},
    time::Timestamp,
};
use serde_json::{Value, json};

const TENANT: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";

async fn begin(Params(name): Params<Provider>) -> openrust::Result<RedirectResponse> {
    social::redirect(name)
}

async fn finish(Params(name): Params<Provider>) -> openrust::Result<Json<Value>> {
    let user = social::user(name).await?;
    Ok(Json(json!({"id": user.id, "email": user.verified_email()})))
}

struct Custom(bool);

impl Driver for Custom {
    fn authorize_url(&self) -> String {
        "https://custom.example.test/authorize".into()
    }
    fn token_url(&self) -> String {
        format!(
            "{}://custom.example.test/token",
            if self.0 { "https" } else { "http" }
        )
    }
    fn scopes(&self) -> &[&str] {
        &["openid"]
    }
    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, social::Error> {
        let claims = tokens.id_token()?;
        if claims["iss"] != "https://custom.example.test" {
            return Err(social::Error::Provider("测试签发方不符".into()));
        }
        Ok(Profile {
            id: claims["sub"].as_str().unwrap().to_owned(),
            raw: claims,
            ..Profile::default()
        })
    }
}

fn response(payload: Value) -> Response {
    Response::new(
        http::StatusCode::OK,
        http::HeaderMap::new(),
        payload.to_string(),
    )
}

fn signed(host: &str, code: &str) -> String {
    let (issuer, audience) = match host {
        "oauth2.googleapis.com" => ("https://accounts.google.com".to_owned(), "google-client"),
        "login.microsoftonline.com" => (
            format!("https://login.microsoftonline.com/{TENANT}/v2.0"),
            "microsoft-client",
        ),
        "custom.example.test" => ("https://custom.example.test".to_owned(), "custom-client"),
        _ => panic!("unexpected token endpoint"),
    };
    let now = Timestamp::now().as_second();
    let mut claims = json!({"iss":issuer,"aud":audience,"sub":"subject","tid":TENANT,"oid":"object",
        "iat":now,"exp":now + 300,"email":"identity@example.test","email_verified":true});
    match code {
        "audience" => claims["aud"] = json!("different-client"),
        "issuer" => claims["iss"] = json!("https://untrusted.example.test"),
        "expired" => claims["exp"] = json!(now - 60),
        "tenant" => claims["tid"] = json!("b8010110-72e2-4207-80fb-d9767386bd4f"),
        "tenant-mode" => {
            let tenant = "b8010110-72e2-4207-80fb-d9767386bd4f";
            claims["tid"] = json!(tenant);
            claims["iss"] = json!(format!("https://login.microsoftonline.com/{tenant}/v2.0"));
        }
        "party" => claims["aud"] = json!([audience, "other-client"]),
        "future" => claims["nbf"] = json!(now + 60),
        _ => {}
    }
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some(
        if code == "kid" {
            "unknown-key"
        } else {
            "test-key"
        }
        .into(),
    );
    let signing_key: &[u8] = if code == "signature" {
        include_bytes!("../../openrust-oidc/tests/fixtures/second.der")
    } else {
        include_bytes!("../../openrust-oidc/tests/fixtures/private.der")
    };
    encode(&header, &claims, &EncodingKey::from_rsa_der(signing_key)).unwrap()
}

#[tokio::test]
async fn native_oidc_routes_verify_signed_provider_claims_and_custom_direct_exchange() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"key":"k".repeat(32),"env":"testing","locale":"en"}),
                    ),
                    (
                        "session".into(),
                        json!({"driver":"array","cookie":"native_oidc","lottery":[0,100]}),
                    ),
                    (
                        "cache".into(),
                        json!({"default":"array","stores":{"array":{"driver":"array"}}}),
                    ),
                ]
                .into())
            })
            .with_envs([
                ("GOOGLE_CLIENT_ID", "google-client"),
                ("GOOGLE_CLIENT_SECRET", "test-secret"),
                ("MICROSOFT_CLIENT_ID", "microsoft-client"),
                ("MICROSOFT_CLIENT_SECRET", "test-secret"),
                ("MICROSOFT_TENANT", "consumers"),
                ("CUSTOM_CLIENT_ID", "custom-client"),
                ("CUSTOM_CLIENT_SECRET", "test-secret"),
                ("CLEARTEXT_CLIENT_ID", "custom-client"),
                ("CLEARTEXT_CLIENT_SECRET", "test-secret"),
            ])
            .with_services(|services| {
                services
                    .social()
                    .extend("custom", |_| Custom(true))
                    .extend("cleartext", |_| Custom(false));
            })
            .with_routing(
                Routing::default().web(|router: &mut openrust::routing::Router| {
                    router.get("/auth/{name}/redirect", begin)?;
                    router.get("/auth/{name}/callback", finish)?;
                    Ok(())
                }),
            )
    })
    .unwrap();
    let keys =
        serde_json::from_str::<Value>(include_str!("../../openrust-oidc/tests/fixtures/keys.json"))
            .unwrap()["keys"]
            .clone();
    let http = Arc::new(Factory::new().unwrap());
    http.prevent_stray_requests(true);
    http.fake(move |request| {
        let url = request.url();
        let host = url.host_str().unwrap();
        match (host, url.path()) {
            ("www.googleapis.com", "/oauth2/v3/certs") => Some(Ok(response(keys.clone()))),
            ("login.microsoftonline.com", "/consumers/discovery/v2.0/keys") => {
                let mut keys = keys.clone();
                keys["keys"][0]["issuer"] =
                    json!("https://login.microsoftonline.com/{tenantid}/v2.0");
                Some(Ok(response(keys)))
            }
            ("oauth2.googleapis.com", "/token")
            | ("login.microsoftonline.com", "/consumers/oauth2/v2.0/token")
            | ("custom.example.test", "/token") => {
                let body = request.body().and_then(|body| body.as_bytes()).unwrap();
                let code = url::form_urlencoded::parse(body)
                    .find(|(name, _)| name == "code")
                    .unwrap()
                    .1;
                let mut token = json!({"access_token":"fixture-access"});
                if code != "missing" {
                    token["id_token"] = json!(signed(host, &code));
                }
                Some(Ok(response(token)))
            }
            _ => None,
        }
    });
    app.instance(http).await.unwrap();
    let get = |path: &str| MakesHttpRequests::get(app.app(), path);
    for (name, code, status, id) in [
        ("google", "accepted", 200, "subject"),
        ("microsoft", "accepted", 200, "object"),
        ("custom", "accepted", 200, "subject"),
        ("cleartext", "accepted", 502, ""),
        ("google", "signature", 502, ""),
        ("google", "audience", 502, ""),
        ("google", "expired", 502, ""),
        ("google", "missing", 502, ""),
        ("google", "party", 502, ""),
        ("google", "future", 502, ""),
        ("microsoft", "tenant", 502, ""),
        ("microsoft", "issuer", 502, ""),
        ("microsoft", "tenant-mode", 502, ""),
        ("microsoft", "kid", 502, ""),
        ("custom", "audience", 502, ""),
    ] {
        let started = get(&format!("/auth/{name}/redirect")).await;
        let url = url::Url::parse(started.assert_status(302).header("location").unwrap()).unwrap();
        if name == "microsoft" {
            assert_eq!(url.path(), "/consumers/oauth2/v2.0/authorize");
        }
        let state = url.query_pairs().find(|(key, _)| key == "state").unwrap().1;
        let finished = get(&format!("/auth/{name}/callback?state={state}&code={code}"))
            .with_cookies_from(&started)
            .await;
        finished.assert_status(status);
        if status == 200 {
            let profile = finished.json::<Value>().unwrap();
            assert_eq!(profile["id"], id);
            if matches!(name, "google" | "microsoft") {
                assert_eq!(profile["email"], "identity@example.test");
            }
        }
    }
}
