#[path = "support/email_verification_identity.rs"]
mod fixture;
struct Core;
impl fixture::Flow for Core {}
#[tokio::test]
async fn verification_uses_primary_keys_not_email_auth_identifiers_with_real_http() {
    fixture::verify::<0, Core>().await;
    fixture::verify::<1, Core>().await;
    fixture::verify::<2, Core>().await;
}

use openrust::{
    auth::page,
    http::{HttpError, Response},
    routing::{Router, RoutingError},
    support::facades::Request,
};

#[page(verify_email)]
async fn verify_email_page() -> Result<Response, HttpError> {
    Request::instance()?.with_async(fixture::fulfill::<0>).await
}

#[page(verification_notice)]
async fn verification_notice() -> &'static str {
    "Verify your email"
}

struct Marked;

impl fixture::Flow for Marked {
    const MARKED: bool = true;

    fn register_routes<const K: u8>(router: &mut Router) -> Result<(), RoutingError> {
        router
            .get("/account/verify/{id}/{hash}", verify_email_page)?
            .middleware_name("auth:api")
            .middleware_name("signed");
        router.get("/account/confirm-email", verification_notice)?;
        router
            .get("/members", || "members")?
            .middleware_name("auth:api")
            .middleware_name("verified");
        Ok(())
    }
}

#[tokio::test]
async fn marked_verification_pages_drive_mail_and_middleware_over_tcp() {
    fixture::verify::<0, Marked>().await;
}
