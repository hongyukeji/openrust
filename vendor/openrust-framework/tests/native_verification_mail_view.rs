use openrust::{
    auth::{ResetPasswordEmail, VerificationEmail},
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    http::{HttpError, Json},
    mail::Mail,
    routing::Router,
    testing::TestApp,
};
use serde_json::{Value, json};

const LINK: &str = "http://example.test/email/verify/7/mock?expires=100&signature=example";

async fn mail(language: &str) -> Result<Json<Value>, HttpError> {
    let sent = Mail::to("test@example.test")?
        .locale(language)
        .send(&VerificationEmail { url: LINK.into() })
        .await?
        .expect("隔离数组传输返回已发送邮件");
    Ok(Json(json!({
        "html":sent.message.get_html_body(),
        "text":sent.message.get_text_body(),
        "subject":sent.message.envelope().subject,
    })))
}

fn application(override_view: bool) -> TestApp {
    let app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([
                    ("app".into(), json!({"name":"Fixture","locale":"en"})),
                    (
                        "mail".into(),
                        json!({"default":"array","mailers":{"array":{"transport":"array"}},"from":{"address":"mail@example.test"}}),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().routes(|router: &mut Router| {
                router.get("/mail/en", || mail("en"));
                router.get("/mail/zh-hant", || mail("zh-Hant"));
                router.get("/mail/reset", || async {
                    let message = ResetPasswordEmail {
                        url: "https://example.test/reset?token=fixture-secret&email=test%40example.test".into(),
                        token: "fixture-secret".into(),
                    };
                    assert!(!format!("{message:?}").contains("fixture-secret"));
                    let sent = Mail::to("test@example.test")?
                        .send(&message)
                        .await?
                        .unwrap();
                    Ok::<_, HttpError>(Json(json!({
                        "html": sent.message.get_html_body(),
                        "text": sent.message.get_text_body(),
                        "subject": sent.message.envelope().subject,
                    })))
                });
                Ok(())
            }))
    })
    .unwrap();
    if override_view {
        let path = app
            .app()
            .base_path()
            .join("resources/views/vendor/auth/verify-email.blade.html");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            r#"<x-mail::message>
Custom verification, {{ $minutes }} minutes.

<x-mail::button :url="$url">Confirm email</x-mail::button>
</x-mail::message>"#,
        )
        .unwrap();
    }
    app
}

#[tokio::test]
async fn reset_email_renders_the_link_without_exposing_it_in_debug() {
    let mut app = application(false);
    let response = app.get("/mail/reset").await.unwrap();
    response
        .assert_ok()
        .assert_json_path("subject", json!("Reset your password"));
    for (part, separator) in [("html", "&amp;"), ("text", "&")] {
        let body = response.json_at(Some(part)).unwrap();
        let body = body.as_str().unwrap();
        assert!(body.contains("This link expires in 60 minutes."));
        assert!(body.contains(&format!(
            "token=fixture-secret{separator}email=test%40example.test"
        )));
    }
}

#[tokio::test]
async fn verification_email_renders_localized_default_and_per_application_override() {
    let mut stock = application(false);
    let mut custom = application(true);
    let default_mail = stock.get("/mail/en").await.unwrap();
    default_mail
        .assert_ok()
        .assert_json_path("subject", json!("Verify your email address"));
    let localized = stock.get("/mail/zh-hant").await.unwrap();
    localized.assert_ok();
    let custom_mail = custom.get("/mail/en").await.unwrap();
    custom_mail
        .assert_ok()
        .assert_json_path("subject", json!("Verify your email address"));
    for part in ["html", "text"] {
        let default_body = default_mail.json_at(Some(part)).unwrap();
        let localized_body = localized.json_at(Some(part)).unwrap();
        let custom_body = custom_mail.json_at(Some(part)).unwrap();
        let default_body = default_body.as_str().unwrap();
        let localized_body = localized_body.as_str().unwrap();
        let custom_body = custom_body.as_str().unwrap();
        assert!(default_body.contains("This link expires in 60 minutes."));
        assert!(localized_body.contains("此連結將在 60 分鐘後失效。"));
        assert!(custom_body.contains("Custom verification, 60 minutes."));
        assert!(!custom_body.contains("This link expires"));
        let link = if part == "html" {
            LINK.replace('&', "&amp;")
        } else {
            LINK.to_owned()
        };
        for body in [default_body, localized_body, custom_body] {
            assert!(body.contains(&link), "{body}");
        }
    }
}
