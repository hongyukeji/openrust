//! 在两台本地副本之间切换，保留真实浏览器 Cookie、CSRF、密码确认与双因素挑战。
use super::{App, Replica, port};
use acceptance::Scratch;
use base64::{Engine, engine::general_purpose::STANDARD};
#[path = "../../../support/otp.rs"]
mod otp;
use otp::totp;
use serde_json::{Value, json};
use std::{
    fs,
    process::Command,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use url::Url;
use uuid::Uuid;
const PASSWORD: &str = "init-password-123";
const EMAIL: &str = "init@example.test";
const PROFILE: &str = "/user/profile";
const FACTOR: &str = "/user/two-factor-authentication";
const CONFIRM: &str = "/user/confirm-password";
const CODES: &str = "/user/two-factor-recovery-codes";

struct Browser(Scratch);
impl Browser {
    fn new() -> Self {
        let scratch = Scratch::new("session");
        fs::File::create_new(scratch.path().join("cookies")).unwrap();
        Self(scratch)
    }
    fn request(
        &self,
        origin: &Replica,
        path: &str,
        status: u16,
        method: &str,
        token: &str,
        data: Option<(&str, &[u8])>,
    ) -> Vec<u8> {
        let jar = self.0.path().join("cookies");
        let buf = self.0.path().join("body");
        let mut cmd = Command::new("curl");
        cmd.args([
            "--disable",
            "--noproxy",
            "*",
            "--silent",
            "--show-error",
            "--max-time",
            "8",
            "--proto",
            "=http",
            "--cookie",
        ])
        .arg(&jar)
        .arg("--cookie-jar")
        .arg(&jar)
        .arg("--output")
        .arg(&buf)
        .args([
            "--write-out",
            "%{http_code}",
            "--request",
            if method.is_empty() { "GET" } else { method },
            "--header",
            if method.is_empty() {
                "Accept: text/html"
            } else {
                "Accept: application/json"
            },
        ]);
        if !token.is_empty() {
            cmd.arg("--header").arg(format!("X-CSRF-TOKEN: {token}"));
        }
        if let Some((kind, body)) = data {
            let form = self.0.path().join("form");
            fs::write(&form, body).unwrap();
            cmd.arg("--header")
                .arg(format!("Content-Type: {kind}"))
                .arg("--data-binary")
                .arg(format!("@{}", form.display()));
        }
        let out = cmd.arg(format!("{}{path}", origin.url)).output().unwrap();
        assert!(
            out.status.success(),
            "{path} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            status.to_string(),
            "{path}"
        );
        fs::read(buf).unwrap()
    }
    fn html(&self, r: &Replica, path: &str) -> String {
        String::from_utf8(self.request(r, path, 200, "", "", None))
            .unwrap()
            .replace("&amp;", "&")
            .replace("&#x2F;", "/")
            .replace("&#47;", "/")
    }
    fn csrf(&self, r: &Replica, path: &str) -> String {
        regex::Regex::new(r#"name="_token"\s+value="([^"]+)""#)
            .unwrap()
            .captures(&self.html(r, path))
            .expect("缺少 CSRF 字段")[1]
            .to_owned()
    }
    fn json(
        &self,
        r: &Replica,
        path: &str,
        status: u16,
        method: &str,
        token: &str,
        data: Value,
    ) -> Value {
        let payload = data.to_string();
        let content = (!data.is_null()).then_some(("application/json", payload.as_bytes()));
        let buf = self.request(r, path, status, method, token, content);
        if buf.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&buf).unwrap()
        }
    }
    fn post(&self, r: &Replica, path: &str, status: u16, token: &str, data: Value) -> Value {
        self.json(r, path, status, "POST", token, data)
    }
    fn confirm(&self, r: &Replica, token: &str) {
        self.post(r, CONFIRM, 201, token, json!({"password":PASSWORD}));
    }
    fn login(&self, r: &Replica) -> Value {
        self.post(
            r,
            "/login",
            200,
            &self.csrf(r, "/login"),
            json!({"email":EMAIL,"password":PASSWORD}),
        )
    }
    fn avatar(&self, app: &App, a: &Replica, b: &Replica) {
        let token = self.csrf(a, PROFILE);
        let photo = "/user/profile-photo";
        let boundary = Uuid::new_v4().simple().to_string();
        let png=STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap();
        let mut uploaded = Vec::new();
        for (image, status) in [(b"invalid".as_slice(), 422), (&png, 423), (&png, 200)] {
            if status == 200 {
                self.confirm(a, &token);
            }
            let form = format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"photo\"; filename=\"avatar.png\"\r\nContent-Type: image/png\r\n\r\n"
            );
            let payload = [
                form.as_bytes(),
                image,
                format!("\r\n--{boundary}--\r\n").as_bytes(),
            ]
            .concat();
            let kind = format!("multipart/form-data; boundary={boundary}");
            uploaded = self.request(a, photo, status, "POST", &token, Some((&kind, &payload)));
        }
        let data: Value = serde_json::from_slice(&uploaded).unwrap();
        let url = Url::parse(data["data"]["avatar_url"].as_str().unwrap()).unwrap();
        let avatar = url.path();
        assert!(avatar.starts_with("/storage/profile-photos/"));
        assert!(
            self.html(b, PROFILE)
                .contains(&format!("{}{avatar}", b.url))
        );
        assert_eq!(self.request(b, avatar, 200, "", "", None), png);
        let removed = self.json(b, photo, 202, "DELETE", &token, json!({}));
        let cleanup = &removed["meta"]["cleanup"];
        assert_eq!(cleanup["status"], "pending");
        assert!(cleanup["receipt"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(!self.html(a, PROFILE).contains(avatar));
        let stored = app
            .root
            .join("storage/app/public")
            .join(avatar.strip_prefix("/storage/").unwrap());
        assert_eq!(fs::read(&stored).unwrap(), png);
        app.cli(&["queue:work", "database", "--queue=user-resources", "--once"]);
        assert!(!stored.exists());
        self.request(b, avatar, 404, "", "", None);
    }
    fn second_factor(&self, a: &Replica, b: &Replica) {
        let token = self.csrf(a, PROFILE);
        self.confirm(a, &token);
        self.post(a, FACTOR, 200, &token, json!({}));
        let codes = |r, status| self.json(r, CODES, status, "GET", "", Value::Null);
        codes(b, 423);
        self.confirm(b, &token);
        let result = codes(b, 200);
        let recovery = result["data"]["recovery_codes"].as_array().unwrap();
        assert_eq!(recovery.len(), 8);
        assert_eq!(
            recovery
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            8
        );
        let result = self.json(
            b,
            "/user/two-factor-secret-key",
            200,
            "GET",
            "",
            Value::Null,
        );
        let secret = result["data"]["secretKey"].as_str().unwrap();
        let now = || {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs()
        };
        let step = now() / 30;
        self.post(
            a,
            "/user/confirmed-two-factor-authentication",
            200,
            &token,
            json!({"code":totp(secret,step)}),
        );
        let guest = Browser::new();
        assert_eq!(guest.login(a)["data"]["two_factor"], json!(true));
        let challenge = "/two-factor-challenge";
        let csrf = guest.csrf(b, challenge);
        guest.post(b, challenge, 422, &csrf, json!({"code":"invalid"}));
        guest.json(a, PROFILE, 401, "GET", "", Value::Null);
        thread::sleep(Duration::from_secs(
            ((step + 1) * 30 + 1).saturating_sub(now()),
        ));
        guest.post(
            b,
            challenge,
            200,
            &csrf,
            json!({"code":totp(secret,now()/30)}),
        );
        guest.html(a, PROFILE);
        self.confirm(b, &token);
        self.json(b, FACTOR, 200, "DELETE", &token, json!({}));
        self.confirm(a, &token);
        assert_eq!(codes(a, 200)["data"], json!([]));
    }
}
pub fn check(app: &App) {
    let browser = Browser::new();
    let a = app.replica(app.port, false);
    browser.html(&a, "/");
    let csrf = browser.csrf(&a, "/register");
    browser.post(&a,"/register",201,&csrf,json!({"name":"Init Acceptance","email":EMAIL,"password":PASSWORD,"password_confirmation":PASSWORD}));
    let token = browser.csrf(&a, PROFILE);
    let b = app.replica(port(), false);
    browser.html(&b, PROFILE);
    assert!(
        browser
            .html(&b, "/user/sessions")
            .contains("class=\"device-meta\"")
    );
    browser.post(&b, "/logout", 204, &token, json!({}));
    browser.login(&a);
    browser.html(&b, PROFILE);
    let id = format!(
        "01{}",
        Uuid::new_v4().simple().to_string()[..24].to_uppercase()
    );
    app.execute(
        &["install:verify", "enqueue", &id],
        &[("APP_PORT", &a.port.to_string())],
        Some(0),
    );
    app.execute(
        &[
            "queue:work",
            "redis",
            &format!("--queue=openrust:init:{id}"),
            "--once",
        ],
        &[("APP_PORT", &b.port.to_string())],
        Some(0),
    );
    app.cli(&["install:verify", "check", &id]);
    browser.avatar(app, &a, &b);
    browser.post(&a, FACTOR, 404, &browser.csrf(&a, PROFILE), json!({}));
    b.stop();
    a.stop();
    let a = app.replica(port(), true);
    let b = app.replica(port(), true);
    browser.second_factor(&a, &b);
    b.stop();
    a.stop();
}
