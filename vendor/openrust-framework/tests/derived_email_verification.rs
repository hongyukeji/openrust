use std::sync::Arc;

use openrust::{
    auth::{
        self, AuthManager, Authenticatable, MustVerifyEmail, RememberToken, RequireVerifiedEmail,
        page,
    },
    contracts::{
        auth::Authenticatable as LegacyUser, container::Container as _,
        foundation::Application as _,
    },
    foundation::configuration::Routing,
    hash::PasswordHash,
    http::{Body, HttpError, Json},
    routing::Router,
    support::{Date, DateTimezone},
    testing::TestApp,
    time::{Timestamp, ZonedDateTime, civil::DateTime},
};
use serde_json::json;

#[derive(Clone, Authenticatable, MustVerifyEmail)]
struct Member {
    id: u64,
    #[auth(email)]
    address: String,
    #[auth(email_verified_at)]
    confirmed: bool,
    password: Option<PasswordHash>,
    remember_token: Option<RememberToken>,
}

macro_rules! clock_user {
    ($name:ident, $time:ty) => {
        #[derive(Clone, Authenticatable, MustVerifyEmail)]
        struct $name {
            id: i64,
            email: String,
            email_verified_at: Option<$time>,
            password: Option<PasswordHash>,
            remember_token: Option<RememberToken>,
        }

        impl $name {
            fn empty() -> Self {
                Self {
                    id: 7,
                    email: "member@example.test".into(),
                    email_verified_at: None,
                    password: None,
                    remember_token: None,
                }
            }
        }
    };
}

clock_user!(TimestampMember, Timestamp);
clock_user!(CivilMember, DateTime);
clock_user!(ZonedMember, ZonedDateTime);

#[page(verification_notice)]
async fn notice() -> &'static str {
    "Verify your email"
}

async fn clock() -> Result<Json<serde_json::Value>, HttpError> {
    let mut instant = TimestampMember::empty();
    let mut civil = CivilMember::empty();
    let mut zoned = ZonedMember::empty();
    auth::verify_of::<TimestampMember>().unwrap()(&mut instant);
    auth::verify_of::<CivilMember>().unwrap()(&mut civil);
    auth::verify_of::<ZonedMember>().unwrap()(&mut zoned);
    assert!(
        instant.has_verified_email() && civil.has_verified_email() && zoned.has_verified_email()
    );
    Ok(Json(json!({
        "instant":instant.email_verified_at.unwrap().to_string(),
        "civil":civil.email_verified_at.unwrap().to_string(),
        "timezone":zoned.email_verified_at.unwrap().time_zone().iana_name(),
    })))
}

fn app(with_notice: bool) -> TestApp {
    TestApp::create(|builder| {
        builder.with_config(|_, _| Ok([
            ("app".into(), json!({"locale":"en","url":"http://example.test","timezone":"Asia/Shanghai"})),
            ("auth".into(), json!({"guards":{"web":{"driver":"fixture-verification"}}})),
        ].into()))
        .registered(|app| {
            app.container().make::<AuthManager>()?.via_request("fixture-verification", |request| {
                let value = request.try_header("x-fixture-verification").map(|value|value.map(str::to_owned));
                Box::pin(async move {
                    let Some(value) = value? else {
                        return Ok(None);
                    };
                    Ok(Some(Box::new(Member {
                        id: 7,
                        address: "member@example.test".into(),
                        confirmed: value == "verified",
                        password: None,
                        remember_token: None,
                    }) as Box<dyn LegacyUser>))
                })
            });
            Ok(())
        })
        .with_routing(Routing::default().routes(move |router: &mut Router| {
            router.get("/protected", || "authorized")?.middleware(Arc::new(RequireVerifiedEmail));
            router.get("/legacy", || "authorized")?.middleware_name("verified");
            router.get("/clock", clock)?;
            if with_notice {
                router.get("/confirm-email", notice)?;
            }
            Ok(())
        }))
    }).unwrap()
}

fn request(path: &str, accept: &str, verified: Option<bool>) -> http::Request<Body> {
    let request = http::Request::get(path).header("accept", accept);
    let request = match verified {
        Some(true) => request.header("x-fixture-verification", "verified"),
        Some(false) => request.header("x-fixture-verification", "unverified"),
        None => request,
    };
    request.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn derived_users_follow_the_typed_and_named_verification_middleware() {
    assert!(auth::verify_of::<String>().is_none());
    let mut user = Member {
        id: 7,
        address: "Member@example.test".into(),
        confirmed: false,
        password: None,
        remember_token: None,
    };
    assert_eq!(user.email_for_verification(), "Member@example.test");
    assert!(!user.has_verified_email());
    auth::verify_of::<Member>().unwrap()(&mut user);
    assert!(user.has_verified_email());

    let mut application = app(true);
    application
        .call(request("/protected", "text/html", None))
        .await
        .unwrap()
        .assert_status(401);
    for uri in ["/protected", "/legacy"] {
        application
            .call(request(uri, "text/html", Some(false)))
            .await
            .unwrap()
            .assert_redirect_to("http://example.test/confirm-email");
        application
            .call(request(uri, "application/json", Some(false)))
            .await
            .unwrap()
            .assert_status(403);
        application
            .call(request(uri, "application/json", Some(true)))
            .await
            .unwrap()
            .assert_ok();
    }
    app(false)
        .call(request("/protected", "text/html", Some(false)))
        .await
        .unwrap()
        .assert_status(403);
}

#[tokio::test]
async fn derived_timestamp_fields_follow_the_application_clock() {
    let mut application = app(false);
    let fixed = "2026-01-31T18:12:00Z".parse::<Timestamp>().unwrap();
    application.travel_to(Date::from_utc(fixed, DateTimezone::UTC));
    application
        .get("/clock")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(&json!({
            "instant":"2026-01-31T18:12:00Z",
            "civil":"2026-02-01T02:12:00",
            "timezone":"Asia/Shanghai",
        }));
}
