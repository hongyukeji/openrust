use super::*;
use openrust::contracts::{container::Container as _, foundation::Application as _};
use openrust_admin::security::{BuiltinCaptcha, CaptchaPrompt, LoginCaptcha};
use std::sync::{Arc, Mutex};

// 仅在测试宿主记录实际渲染器生成的答案，HTTP 响应不携带答案。
#[derive(Default)]
struct Capture(Mutex<String>);
impl LoginCaptcha for Capture {
    fn generate(&self) -> Result<CaptchaPrompt, openrust::http::HttpError> {
        let prompt = BuiltinCaptcha.generate()?;
        *self.0.lock().unwrap() = prompt.answer.clone();
        Ok(prompt)
    }
}

async fn prompt(app: &mut TestApp, guest: &Client, capture: &Capture) -> serde_json::Value {
    let reply = app
        .call(guest.request("POST", "login/captcha", json!({})))
        .await
        .unwrap();
    reply.assert_ok();
    let body = reply.json();
    let data = &body["data"];
    assert_eq!(data.as_object().unwrap().len(), 4);
    assert_eq!(data["expires_in"], 120);
    assert!(
        data["image"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,iVBOR")
    );
    assert!(
        data["audio"]
            .as_str()
            .unwrap()
            .starts_with("data:audio/wav;base64,UklG")
    );
    assert!(data.get("answer").is_none());
    json!({"email":"admin@example.test","password":"session-fixture","captcha_id":data["id"],"captcha":capture.0.lock().unwrap().clone()})
}

#[tokio::test]
async fn image_code_is_private_refreshable_and_single_use() {
    let mut app = host(true).await;
    let capture = Arc::new(Capture::default());
    app.app()
        .container()
        .instance::<dyn LoginCaptcha>(capture.clone())
        .unwrap();
    let guest = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
    let peer = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
    app.call(guest.request("POST", "login/captcha", json!({})))
        .await
        .unwrap()
        .assert_status(404);
    let admin = Client::login(&mut app, "admin@example.test").await;
    let path = "settings/ui_security";
    let original = app
        .call(admin.request("GET", path, json!({})))
        .await
        .unwrap()
        .json()["data"]["values"]
        .clone();
    assert_eq!(original["login_captcha"], false);
    app.call(admin.request(
        "PATCH",
        path,
        json!({"original":original,"values":{"login_captcha":true}}),
    ))
    .await
    .unwrap()
    .assert_status(204);
    app.call(admin.request("POST", "login/captcha", json!({})))
        .await
        .unwrap()
        .assert_status(409);
    app.call(guest.request(
        "POST",
        "login",
        json!({"email":"admin@example.test","password":"session-fixture"}),
    ))
    .await
    .unwrap()
    .assert_status(422);
    app.call(guest.request(
        "POST",
        "login/code",
        json!({"method":"email_code","login":"admin@example.test"}),
    ))
    .await
    .unwrap()
    .assert_status(422);

    app.freeze_second().await.unwrap();
    let expired = prompt(&mut app, &guest, &capture).await;
    app.travel(121).seconds().await.unwrap();
    app.call(guest.request("POST", "login", expired))
        .await
        .unwrap()
        .assert_status(422);
    let old = prompt(&mut app, &guest, &capture).await;
    let latest = prompt(&mut app, &guest, &capture).await;
    assert_ne!(old["captcha_id"], latest["captcha_id"]);
    app.call(guest.request("POST", "login", old))
        .await
        .unwrap()
        .assert_status(422);
    let mut wrong = latest.clone();
    wrong["captcha"] = if latest["captcha"] == "12345" {
        json!("54321")
    } else {
        json!("12345")
    };
    app.call(guest.request("POST", "login", wrong))
        .await
        .unwrap()
        .assert_status(422);
    app.call(guest.request("POST", "login", latest))
        .await
        .unwrap()
        .assert_status(422);

    let mut bad_password = prompt(&mut app, &guest, &capture).await;
    let replay = bad_password.clone();
    bad_password["password"] = json!("wrong");
    app.call(guest.request("POST", "login", bad_password))
        .await
        .unwrap()
        .assert_status(401);
    app.call(guest.request("POST", "login", replay))
        .await
        .unwrap()
        .assert_status(422);
    let valid = prompt(&mut app, &guest, &capture).await;
    app.call(peer.request("POST", "login", valid.clone()))
        .await
        .unwrap()
        .assert_status(422);
    app.call(guest.request("POST", "login", valid))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.allowed", true)
        .assert_json_path("data.login_captcha", false);
}

#[derive(Default)]
struct Mailbox(Mutex<Option<String>>);

impl openrust_admin::security::LoginMailer for Mailbox {
    fn ready(&self) -> openrust::http::HttpFuture<'_, Result<bool, openrust::http::HttpError>> {
        Box::pin(async { Ok(true) })
    }
    fn send<'a>(
        &'a self,
        to: &'a str,
        code: &'a str,
    ) -> openrust::http::HttpFuture<'a, Result<(), openrust::http::HttpError>> {
        Box::pin(async move {
            assert_eq!(to, "admin@example.test");
            *self.0.lock().unwrap() = Some(code.to_owned());
            Ok(())
        })
    }
}

#[tokio::test]
async fn image_code_protects_delivery_without_repeating_the_challenge_at_sign_in() {
    let mut app = host(true).await;
    let capture = Arc::new(Capture::default());
    let mail = Arc::new(Mailbox::default());
    app.app()
        .container()
        .instance::<dyn LoginCaptcha>(capture.clone())
        .unwrap();
    app.app()
        .container()
        .instance::<dyn openrust_admin::security::LoginMailer>(mail.clone())
        .unwrap();
    let admin = Client::login(&mut app, "admin@example.test").await;
    let path = "settings/ui_security";
    let original = app
        .call(admin.request("GET", path, json!({})))
        .await
        .unwrap()
        .json()["data"]["values"]
        .clone();
    app.call(admin.request(
        "PATCH",
        path,
        json!({"original":original,"values":{"login_captcha":true,"email_code":true}}),
    ))
    .await
    .unwrap()
    .assert_status(204);
    let guest = Client::from(&app.get("/api/admin/v1/session").await.unwrap());
    let mut input = json!({"method":"email_code","login":"admin@example.test"});
    app.call(guest.request("POST", "login/code", input.clone()))
        .await
        .unwrap()
        .assert_status(422);
    assert!(mail.0.lock().unwrap().is_none());
    let issued = prompt(&mut app, &guest, &capture).await;
    let mut delivery = input.clone();
    for key in ["captcha_id", "captcha"] {
        delivery[key] = issued[key].clone();
    }
    app.call(guest.request("POST", "login/code", delivery.clone()))
        .await
        .unwrap()
        .assert_status(204);
    input["code"] = json!(mail.0.lock().unwrap().take().unwrap());
    app.call(guest.request("POST", "login/code", delivery))
        .await
        .unwrap()
        .assert_status(422);
    assert!(mail.0.lock().unwrap().is_none());
    app.call(guest.request("POST", "login", input))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.allowed", true);
}
