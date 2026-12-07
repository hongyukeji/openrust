use std::panic::{AssertUnwindSafe, catch_unwind};

use openrust::{
    auth::social::{self, Driver, Profile, Provider, Tokens, User},
    foundation::configuration::Routing,
    http::{Json, RedirectResponse},
    routing::{Params, Router},
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::{Value, json};

async fn start(Params(name): Params<Provider>) -> openrust::Result<RedirectResponse> {
    social::redirect(name)
}

async fn finish(Params(name): Params<Provider>) -> openrust::Result<Json<Value>> {
    let user = social::user(name).await?;
    Ok(Json(json!({
        "provider": user.provider,
        "id": user.id,
        "name": user.name,
        "email": user.email.as_ref().map(|email| &email.address),
        "verified_email": user.verified_email(),
        "token": user.token.access,
        "raw": user.raw,
    })))
}

struct WorkDriver;

impl Driver for WorkDriver {
    fn authorize_url(&self) -> String {
        panic!("替身不得访问授权端点")
    }
    fn token_url(&self) -> String {
        panic!("替身不得访问令牌端点")
    }
    fn scopes(&self) -> &[&str] {
        panic!("替身不得读取供应商范围")
    }
    async fn user(&self, _tokens: &Tokens<'_>) -> Result<Profile, social::Error> {
        panic!("替身不得访问用户资料端点")
    }
}

fn application() -> TestApp {
    TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en", "env":"testing"})),
                    ("social".into(), json!({"clients": {}})),
                ]
                .into())
            })
            .with_services(|services| {
                services.social().extend("work-sso", |_| WorkDriver);
            })
            .with_routing(Routing::default().api(|router: &mut Router| {
                router.get("/social/{name}/redirect", start)?;
                router.get("/social/{name}/callback", finish)?;
                Ok(())
            }))
    })
    .unwrap()
}

#[tokio::test]
async fn social_fake_is_application_local_and_restores_previous_behavior() {
    let mut first = application();
    first.boot().await.unwrap();
    let mut second = application();
    second.boot().await.unwrap();
    let app = first.app();
    let other = second.app();
    let outer = app
        .scope(async {
            social::fake()
                .with(
                    Provider::GITHUB,
                    User::fake("outer")
                        .name("Avery")
                        .verified_email("avery@example.test")
                        .raw(json!({"organization":"fixture"})),
                )
                .with(
                    "work-sso",
                    User::fake("work").unverified_email("work@example.test"),
                )
                .denied(Provider::GOOGLE)
        })
        .await;

    let redirect = MakesHttpRequests::get(app, "/api/social/github/redirect").await;
    redirect
        .assert_status(302)
        .assert_header("location", "https://social.fake/github/authorize");
    let inertia = MakesHttpRequests::get(app, "/api/social/work-sso/redirect")
        .header("x-inertia", "true")
        .await;
    inertia.assert_status(409).assert_header(
        "x-inertia-location",
        "https://social.fake/work-sso/authorize",
    );
    outer.assert_redirected(Provider::GITHUB);
    outer.assert_redirected("work-sso");
    assert!(
        catch_unwind(AssertUnwindSafe(
            || outer.assert_redirected(Provider::GOOGLE)
        ))
        .is_err()
    );
    assert!(format!("{outer:?}").contains("github"));

    let github = MakesHttpRequests::get(app, "/api/social/github/callback").await;
    assert_eq!(
        github.assert_ok().json::<Value>().unwrap(),
        json!({
            "provider":"github", "id":"outer", "name":"Avery", "email":"avery@example.test",
            "verified_email":"avery@example.test", "token":"fake-token", "raw":{"organization":"fixture"},
        })
    );
    let work = MakesHttpRequests::get(app, "/api/social/work-sso/callback").await;
    let work = work.assert_ok().json::<Value>().unwrap();
    assert_eq!(work["provider"], "work-sso");
    assert_eq!(work["email"], "work@example.test");
    assert_eq!(work["verified_email"], Value::Null);
    MakesHttpRequests::get(app, "/api/social/google/callback")
        .await
        .assert_status(403);
    MakesHttpRequests::get(app, "/api/social/unknown/redirect")
        .await
        .assert_status(404);
    MakesHttpRequests::get(app, "/api/social/unknown/callback")
        .await
        .assert_status(404);
    MakesHttpRequests::get(other, "/api/social/github/redirect")
        .await
        .assert_status(404);

    let inner = app
        .scope(async { social::fake().with(Provider::GITHUB, User::fake("inner")) })
        .await;
    let callback = MakesHttpRequests::get(app, "/api/social/github/callback").await;
    assert_eq!(callback.assert_ok().json::<Value>().unwrap()["id"], "inner");
    MakesHttpRequests::get(app, "/api/social/microsoft/callback")
        .await
        .assert_status(500);
    drop(inner);
    let restored = MakesHttpRequests::get(app, "/api/social/github/callback").await;
    assert_eq!(restored.assert_ok().json::<Value>().unwrap()["id"], "outer");
    let final_fake = app
        .scope(async { social::fake().denied(Provider::GITHUB) })
        .await;
    drop(outer);
    MakesHttpRequests::get(app, "/api/social/github/callback")
        .await
        .assert_status(403);
    drop(final_fake);
    MakesHttpRequests::get(app, "/api/social/github/redirect")
        .await
        .assert_status(404);
    MakesHttpRequests::get(app, "/api/social/github/callback")
        .await
        .assert_status(404);
}
