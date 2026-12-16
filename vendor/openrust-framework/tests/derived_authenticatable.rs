use openrust::{
    auth::{
        __private::DerivedAuthenticatable, AuthIdentifier, AuthManager, Authenticatable,
        Authenticated, RememberToken, guard::Auth,
    },
    contracts::{
        auth::Authenticatable as LegacyUser, container::Container as _,
        foundation::Application as _,
    },
    foundation::configuration::Routing,
    hash::{self, Password, PasswordHash},
    http::{Body, HttpError, Json},
    routing::Router,
    testing::TestApp,
};
use serde_json::json;

#[derive(Clone, Authenticatable)]
struct NamedUser {
    #[auth(id)]
    member_key: String,
    #[auth(username)]
    handle: String,
    #[auth(password)]
    credential: Option<PasswordHash>,
    #[auth(remember_token)]
    remembered: Option<RememberToken>,
}

#[derive(Clone, Authenticatable)]
struct ConventionalUser {
    id: i32,
    email: String,
    password: PasswordHash,
    remember_token: RememberToken,
}

#[derive(Clone, Authenticatable)]
struct ExternalUser<
    Id: Clone
        + serde::Serialize
        + serde::de::DeserializeOwned
        + PartialEq
        + Send
        + Sync
        + openrust::auth::__private::AuthId
        + 'static,
> {
    id: Id,
    password: Option<PasswordHash>,
    remember_token: Option<RememberToken>,
}

#[test]
fn conventional_and_named_credentials_use_typed_fields_and_keep_legacy_access() {
    let mut user = ConventionalUser {
        id: -8,
        email: "member@example.test".into(),
        password: "example hash".into(),
        remember_token: "example token".into(),
    };
    assert_eq!(user.auth_id(), -8);
    assert_eq!(user.get_auth_identifier(), AuthIdentifier::Integer(-8));
    assert_eq!(ConventionalUser::LOGIN_FIELD, "email");
    assert_eq!(ConventionalUser::USERNAME, Some("email"));
    assert_eq!(ConventionalUser::EMAIL, Some("email"));
    assert_eq!(user.email, "member@example.test");
    assert_eq!(user.get_auth_identifier_name(), "id");
    assert_eq!(user.get_auth_password_name(), "password");
    assert_eq!(user.get_remember_token_name(), "remember_token");
    DerivedAuthenticatable::set_password(&mut user, PasswordHash::from("updated hash"));
    LegacyUser::set_remember_token(&mut user, None);
    assert_eq!(user.auth_password().unwrap().as_str(), "updated hash");
    assert_eq!(user.remember_token(), Some(""));

    let mut user = NamedUser {
        member_key: "005".into(),
        handle: "member".into(),
        credential: None,
        remembered: None,
    };
    assert_eq!(user.auth_id(), "005");
    assert_eq!(
        user.get_auth_identifier(),
        AuthIdentifier::String("005".into())
    );
    assert_eq!(NamedUser::LOGIN_FIELD, "handle");
    assert_eq!(NamedUser::USERNAME, Some("handle"));
    assert_eq!(NamedUser::EMAIL, None);
    assert_eq!(NamedUser::username_field(), "handle");
    assert_eq!(user.get_auth_identifier_name(), "member_key");
    assert_eq!(user.get_auth_password_name(), "credential");
    assert_eq!(user.get_remember_token_name(), "remembered");
    assert_eq!(user.auth_password(), None);
    DerivedAuthenticatable::set_remember_token(&mut user, "replacement".into());
    assert_eq!(user.get_remember_token(), Some("replacement"));
    LegacyUser::set_remember_token(&mut user, None);
    assert_eq!(user.get_remember_token(), None);

    let uuid = uuid::Uuid::nil();
    let user = ExternalUser {
        id: uuid,
        password: None,
        remember_token: None,
    };
    assert_eq!(user.auth_id(), uuid);
    assert_eq!(
        user.get_auth_identifier(),
        AuthIdentifier::String(uuid.to_string())
    );
    assert_eq!(ExternalUser::<uuid::Uuid>::USERNAME, None);
    let ulid = ulid::Ulid::from(1_u128);
    let user = ExternalUser {
        id: ulid,
        password: None,
        remember_token: None,
    };
    assert_eq!(user.auth_id(), ulid);
    assert_eq!(
        user.get_auth_identifier(),
        AuthIdentifier::String(ulid.to_string())
    );
}

async fn identity(
    Authenticated(user): Authenticated<NamedUser>,
    auth: Auth<NamedUser>,
) -> Result<Json<serde_json::Value>, HttpError> {
    let id: Option<String> = auth.id().await?;
    Ok(Json(json!({
        "native":user.auth_id(),
        "guard":id,
        "handle":user.handle,
        "verified":auth.check_password(&Password::from("fixture password")).await?,
    })))
}

#[tokio::test]
async fn derived_user_reaches_the_actual_authentication_extractors() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en"})),
                    (
                        "auth".into(),
                        json!({"guards":{"web":{"driver":"fixture-identity"}}}),
                    ),
                    (
                        "hashing".into(),
                        json!({"driver":"bcrypt","bcrypt":{"rounds":4}}),
                    ),
                ]
                .into())
            })
            .registered(|app| {
                let auth = app.container().make::<AuthManager>()?;
                auth.via_request("fixture-identity", |request| {
                    let accepted = request.headers().contains_key("x-fixture-member");
                    Box::pin(async move {
                        if !accepted {
                            return Ok(None);
                        }
                        let user = NamedUser {
                            member_key: "0007".into(),
                            handle: "fixture".into(),
                            credential: Some(hash::make("fixture password").await?),
                            remembered: None,
                        };
                        Ok(Some(Box::new(user) as Box<dyn LegacyUser>))
                    })
                });
                Ok(())
            })
            .with_route_files(Routing::default().routes(|router: &mut Router| {
                router.get("/identity", identity);
                Ok(())
            }))
    })
    .unwrap();
    let request = |authenticated: bool| {
        let request = http::Request::get("/identity").header("accept", "application/json");
        if authenticated {
            request
                .header("x-fixture-member", "1")
                .body(Body::empty())
                .unwrap()
        } else {
            request.body(Body::empty()).unwrap()
        }
    };
    app.call(request(false)).await.unwrap().assert_status(401);
    app.call(request(true))
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!({
            "native":"0007", "guard":"0007", "handle":"fixture", "verified":true,
        }));
}
