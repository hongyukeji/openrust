use openrust::{
    auth::{
        Authenticatable, EmailVerification, MustVerifyEmail, Passwords, UserProvider, guard::Auth,
    },
    foundation::configuration::Routing,
    hash::{Password, PasswordHash},
    http::{AxumParts, HttpError, Json},
    routing::Router,
    testing::{MakesHttpRequests, TestApp},
};
use serde_json::json;
use std::sync::Mutex;

#[derive(Clone, MustVerifyEmail)]
struct Member {
    tenant: u64,
    email: String,
    email_verified_at: bool,
    password: Option<PasswordHash>,
}

impl Authenticatable for Member {
    type Id = (u64, u64);

    fn auth_id(&self) -> Self::Id {
        (self.tenant, 7)
    }
    fn auth_password(&self) -> Option<&PasswordHash> {
        self.password.as_ref()
    }
    fn remember_token(&self) -> Option<&str> {
        None
    }
}

struct Members(Mutex<Vec<Member>>);

impl UserProvider for Members {
    type User = Member;

    async fn find(&self, id: &(u64, u64)) -> openrust::Result<Option<Member>> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .iter()
            .find(|user| user.auth_id() == *id)
            .cloned())
    }

    async fn find_for_login(&self, email: &str) -> openrust::Result<Option<Member>> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .iter()
            .find(|user| user.email == email)
            .cloned())
    }

    async fn update_password(&self, user: &Member, hash: &PasswordHash) -> openrust::Result<()> {
        let mut users = self.0.lock().unwrap();
        let stored = users
            .iter_mut()
            .find(|stored| stored.auth_id() == user.auth_id() && stored.password == user.password)
            .ok_or(HttpError::Unauthenticated)?;
        stored.password = Some(hash.clone());
        Ok(())
    }

    async fn update_remember_token(&self, _: &Member, _: &str) -> openrust::Result<()> {
        panic!("重置密码不应签发记住登录令牌")
    }

    async fn mark_email_as_verified(&self, user: &Member) -> openrust::Result<()> {
        let mut users = self.0.lock().unwrap();
        let stored = users
            .iter_mut()
            .find(|stored| stored.auth_id() == user.auth_id() && stored.email == user.email)
            .ok_or(HttpError::Unauthenticated)?;
        assert!(!stored.email_verified_at);
        stored.email_verified_at = true;
        Ok(())
    }
}

#[openrust::auth::page(verify_email)]
async fn verify(
    AxumParts(verification): AxumParts<EmailVerification<Member>>,
) -> Result<Json<(u64, u64)>, HttpError> {
    Ok(Json(verification.verify().await?.auth_id()))
}

async fn verification_link(
    auth: Auth<Member>,
    verification: EmailVerification<Member>,
) -> Result<Json<String>, HttpError> {
    let user = auth.user().await?.ok_or(HttpError::Unauthenticated)?;
    Ok(Json(verification.url(&user)?))
}

async fn issue(
    AxumParts(passwords): AxumParts<Passwords<Member>>,
) -> openrust::Result<Json<String>> {
    let mut issued = None;
    passwords
        .send_reset_link_with("one@example.test", |user, token| {
            assert_eq!(user.auth_id(), (1, 7));
            issued = Some(token);
            async { Ok(()) }
        })
        .await?;
    Ok(Json(issued.unwrap()))
}

async fn reset(
    AxumParts(passwords): AxumParts<Passwords<Member>>,
    Json((email, token)): Json<(String, String)>,
) -> openrust::Result<Json<(u64, u64)>> {
    let user = passwords
        .reset(&email, &token, &Password::from("replacement-secret"))
        .await?;
    Ok(Json(user.auth_id()))
}

#[tokio::test]
async fn wrapped_members_keep_tenant_identity_for_verification_and_password_resets() {
    let member = |tenant, email: &str| Member {
        tenant,
        email: email.into(),
        email_verified_at: tenant == 2,
        password: None,
    };
    let first = member(1, "one@example.test");
    let second = member(2, "two@example.test");
    let users = Members(Mutex::new(vec![first.clone(), second.clone()]));
    let mut fixture = TestApp::create(move |builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"locale":"en","key":"a".repeat(32)})),
                    (
                        "cache".into(),
                        json!({"default":"array","stores":{"array":{"driver":"array"}}}),
                    ),
                    ("session".into(), json!({"driver":"array"})),
                    (
                        "hashing".into(),
                        json!({"driver":"bcrypt","bcrypt":{"rounds":4}}),
                    ),
                ]
                .into())
            })
            .with_services(move |services| {
                services.instance(users);
            })
            .with_auth(|auth, _| {
                auth.session::<Members>().discover(env!("CARGO_CRATE_NAME"));
            })
            .with_route_files(Routing::default().web(|router: &mut Router| {
                router.get("/verify/{id}/{hash}", verify);
                router.get("/verification-link", verification_link);
                router
                    .get("/protected", |auth: Auth<Member>| async move {
                        Ok::<_, HttpError>(Json(auth.id().await?))
                    })
                    .middleware_name("verified");
                router.post("/issue", issue);
                router.post("/reset", reset);
                router.post(
                    "/login",
                    |auth: Auth<Member>, Json(email): Json<String>| async move {
                        let user = auth
                            .attempt(&email, &Password::from("replacement-secret"))
                            .await?;
                        Ok::<_, HttpError>(Json(user.auth_id()))
                    },
                );
                router.get(
                    "/identity",
                    |AxumParts(auth): AxumParts<Auth<Member>>| async move {
                        Ok::<_, HttpError>(Json(
                            auth.user()
                                .await?
                                .ok_or(HttpError::Unauthenticated)?
                                .auth_id(),
                        ))
                    },
                );
                Ok(())
            }))
    })
    .unwrap();
    fixture.boot().await.unwrap();
    let app = fixture.app();
    let protected =
        || MakesHttpRequests::get(app, "/protected").header("accept", "application/json");
    protected().acting_as(&first).await.assert_status(403);
    protected()
        .acting_as(&second)
        .await
        .assert_ok()
        .assert_exact_json(json!([2, 7]));
    let post = |path: &str| {
        MakesHttpRequests::post(app, path)
            .header("sec-fetch-site", "same-origin")
            .header("accept", "application/json")
    };
    let response = post("/issue").await;
    let token = response.assert_ok().json();
    let change = |user: &Member| post("/reset").json(json!([user.email, token]));
    change(&second)
        .await
        .assert_status(422)
        .assert_json_validation_errors(&["email"]);
    let (first_reset, second_reset) = tokio::join!(async { change(&first).await }, async {
        change(&first).await
    });
    let (accepted, rejected) = if first_reset.status().is_success() {
        (first_reset, second_reset)
    } else {
        (second_reset, first_reset)
    };
    accepted.assert_ok().assert_exact_json(json!([1, 7]));
    rejected
        .assert_status(422)
        .assert_json_validation_errors(&["email"]);
    change(&first)
        .await
        .assert_status(422)
        .assert_json_validation_errors(&["email"]);
    post("/login").json(&second.email).await.assert_status(422);
    MakesHttpRequests::get(app, "/identity")
        .header("accept", "application/json")
        .await
        .assert_status(401);
    let signed_in = post("/login").json(&first.email).await;
    signed_in.assert_ok().assert_exact_json(json!([1, 7]));
    MakesHttpRequests::get(app, "/identity")
        .with_cookies_from(&signed_in)
        .await
        .assert_ok()
        .assert_exact_json(json!([1, 7]));
    protected()
        .with_cookies_from(&signed_in)
        .await
        .assert_status(403);

    let issued = MakesHttpRequests::get(app, "/verification-link")
        .with_cookies_from(&signed_in)
        .await;
    let link: String = serde_json::from_value(issued.assert_ok().json()).unwrap();
    let get = |path: &str| {
        MakesHttpRequests::get(app, path)
            .header("accept", "application/json")
            .with_cookies_from(&signed_in)
    };
    get(&format!("{link}&signature=duplicate"))
        .await
        .assert_status(403);
    protected()
        .with_cookies_from(&signed_in)
        .await
        .assert_status(403);
    for _ in 0..2 {
        get(&link)
            .await
            .assert_ok()
            .assert_exact_json(json!([1, 7]));
    }
    protected()
        .with_cookies_from(&signed_in)
        .await
        .assert_ok()
        .assert_exact_json(json!([1, 7]));
}
