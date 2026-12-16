use std::marker::PhantomData;

use openrust::{
    auth::{Authenticatable, MustVerifyEmail, RememberToken, UserProvider, page},
    foundation::{BootstrapError, configuration::Routing},
    hash::PasswordHash,
    routing::Router,
    testing::TestApp,
};
use serde_json::json;

#[derive(Clone, Authenticatable, MustVerifyEmail)]
struct Member {
    id: u64,
    email: String,
    email_verified_at: bool,
    password: Option<PasswordHash>,
    remember_token: Option<RememberToken>,
}

#[derive(Clone, Authenticatable)]
struct GuestAccount {
    id: u64,
    password: Option<PasswordHash>,
    remember_token: Option<RememberToken>,
}

struct Accounts<U>(PhantomData<fn() -> U>);

impl<U: Authenticatable<Id = u64> + openrust::contracts::auth::Authenticatable> UserProvider
    for Accounts<U>
{
    type User = U;

    async fn find(&self, _: &u64) -> openrust::Result<Option<U>> {
        panic!("HTTP 启动校验无需读取用户")
    }

    async fn find_for_login(&self, _: &str) -> openrust::Result<Option<U>> {
        panic!("HTTP 启动校验无需读取用户")
    }

    async fn update_password(&self, _: &U, _: &PasswordHash) -> openrust::Result<()> {
        panic!("HTTP 启动校验无需更新用户")
    }

    async fn update_remember_token(&self, _: &U, _: &str) -> openrust::Result<()> {
        panic!("HTTP 启动校验无需更新用户")
    }
}

#[page(verification_notice)]
async fn prompt() -> &'static str {
    "prompt"
}

#[page(verify_email)]
async fn verify() -> &'static str {
    "verify"
}

fn application<P: UserProvider>(register_pages: bool) -> TestApp {
    TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    json!({"locale":"en","key":"a".repeat(32),"url":"http://example.test"}),
                )]
                .into())
            })
            .with_auth(|auth, _| {
                auth.session::<P>();
            })
            .with_route_files(Routing::default().routes(move |router: &mut Router| {
                router.get("/public", || "public");
                if register_pages {
                    router.get("/verify", prompt);
                    router.get("/verify/{id}/{hash}", verify);
                }
                Ok(())
            }))
    })
    .unwrap()
}

#[tokio::test]
async fn derived_users_require_a_page_for_http_even_after_console_boot() {
    let mut app = application::<Accounts<Member>>(false);
    app.artisan(["list"]).await.assert_successful();
    let Err(failure) = app.get("/public").await else {
        panic!("无验证页不能启动 HTTP");
    };
    let Some(BootstrapError::AuthenticationFailed { problems }) =
        failure.downcast_ref::<BootstrapError>()
    else {
        panic!("非预期错误：{failure}");
    };
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("Member") && problems[0].contains("page(verify_email)"));
    app.artisan(["route:list"]).await.assert_successful();

    application::<Accounts<Member>>(true)
        .get("/public")
        .await
        .unwrap()
        .assert_ok();
}

#[tokio::test]
async fn native_accounts_without_the_derive_cannot_mark_email_pages() {
    let mut app = application::<Accounts<GuestAccount>>(true);
    let Err(failure) = app.get("/public").await else {
        panic!("无派生不能使用验证页");
    };
    let Some(BootstrapError::AuthenticationFailed { problems }) =
        failure.downcast_ref::<BootstrapError>()
    else {
        panic!("非预期错误：{failure}");
    };
    assert_eq!(problems.len(), 2);
    assert!(problems[0].contains("page(verification_notice)"));
    assert!(problems[1].contains("page(verify_email)"));
    app.artisan(["route:list"]).await.assert_successful();

    application::<Accounts<GuestAccount>>(false)
        .get("/public")
        .await
        .unwrap()
        .assert_ok();
}
