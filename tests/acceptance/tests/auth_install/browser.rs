//! 仅连接本机应用与独立 Mailpit，浏览器的 Cookie 和 CSRF 随会话切换。
use super::{App, Kind, totp};
use acceptance::Scratch;
use serde_json::{Value, json};
use std::{
    fs,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};
use url::Url;

fn ok_data(mut response: Value) -> Value {
    assert_eq!(response["success"], true);
    assert_eq!(response["code"], "ok");
    response["data"].take()
}

struct Client<'a> {
    app: &'a App,
    temp: Scratch,
    token: String,
}
impl<'a> Client<'a> {
    fn new(app: &'a App) -> Self {
        let temp = Scratch::new("auth-client");
        fs::File::create_new(temp.path().join("jar")).unwrap();
        Self {
            app,
            temp,
            token: String::new(),
        }
    }
    fn call(&self, method: &str, path: &str, data: Value, status: u16) -> Value {
        let mut cmd = Command::new("curl");
        let jar = self.temp.path().join("jar");
        let result = self.temp.path().join("reply");
        cmd.args([
            "--disable",
            "--silent",
            "--show-error",
            "--max-time",
            "10",
            "--noproxy",
            "*",
            "--proto",
            "=http",
            "--header",
            "Accept: application/json",
            "--cookie",
        ])
        .arg(&jar)
        .arg("--cookie-jar")
        .arg(&jar)
        .args([
            "--request",
            method,
            "--write-out",
            "%{http_code}",
            "--output",
        ])
        .arg(&result);
        if !self.token.is_empty() {
            cmd.arg("--header")
                .arg(format!("X-CSRF-TOKEN: {}", self.token));
        }
        if !data.is_null() {
            let form = self.temp.path().join("data");
            fs::write(&form, data.to_string()).unwrap();
            cmd.args([
                "--header",
                "Content-Type: application/json",
                "--data-binary",
            ])
            .arg(format!("@{}", form.display()));
        }
        let out = cmd
            .arg(format!("{}{path}", self.app.origin))
            .output()
            .unwrap();
        assert!(out.status.success(), "HTTP 客户端失败");
        let body = fs::read(result).unwrap();
        let actual = String::from_utf8(out.stdout).unwrap();
        if actual != status.to_string() {
            let reply = serde_json::from_slice::<Value>(&body).unwrap_or_default();
            panic!(
                "{method} {} 应返回 {status}，实际 {actual}，错误代码 {:?}",
                path.split('?').next().unwrap(),
                reply["code"].as_str(),
            );
        }
        if body.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&body).unwrap()
        }
    }
    fn post(&self, path: &str, data: Value, status: u16) -> Value {
        self.call("POST", path, data, status)
    }
    fn get(&self, path: &str) -> Value {
        self.call("GET", path, Value::Null, 200)
    }
    fn state(&mut self) -> Value {
        let result = self.get("/fortify-acceptance-state");
        self.token = result["csrf"].as_str().unwrap().to_string();
        assert!(!self.token.is_empty());
        result
    }
    fn bearer(&self) {
        let pair = self.get("/api/init-auth-tokens");
        for (route, guard) in [
            ("/api/user", "sanctum"),
            ("/api/init-passport-user", "passport"),
        ] {
            for kind in ["sanctum", "passport"] {
                let token = pair[kind].as_str().unwrap();
                assert!(!token.is_empty());
                let result = super::http::request(
                    ([127, 0, 0, 1], self.app.port).into(),
                    "GET",
                    route,
                    "application/json",
                    [("Authorization", format!("Bearer {token}").as_str())],
                    "",
                    std::time::Duration::from_secs(5),
                )
                .unwrap();
                assert_eq!(result.status(), if guard == kind { 200 } else { 401 });
            }
        }
    }
    fn register(&mut self) {
        let guest = self.state();
        let token = std::mem::take(&mut self.token);
        self.post("/register", json!({}), 403);
        self.token = token;
        self.post("/register", json!({}), 422);
        let mut registration = json!({"name":"Alice","email":"Alice@Example.test","password":"first-secret","password_confirmation":"bad"});
        self.post("/register", registration.clone(), 422);
        registration["password_confirmation"] = json!("first-secret");
        self.post("/register", registration, 201);
        let user = self.state();
        assert!(!user["user"].is_null());
        assert_ne!(guest["session"], user["session"]);
        assert_ne!(guest["csrf"], user["csrf"]);
        assert_eq!(user["email"], "alice@example.test");
        assert_eq!(user["verified"], false);
        if self.app.kind == Kind::Init {
            self.bearer();
        }
        let verify = self.app.link(1, "/email/verify/");
        self.call(
            "GET",
            verify.strip_prefix(&self.app.origin).unwrap(),
            Value::Null,
            204,
        );
        assert_eq!(self.state()["verified"], true);
        let profile = "/user/profile-information";
        self.call(
            "PUT",
            profile,
            json!({"name":"Alice","email":"invalid"}),
            422,
        );
        self.call(
            "PUT",
            profile,
            json!({"name":"Alice New","email":"new@example.test"}),
            200,
        );
        assert_eq!(self.state()["verified"], false);
        self.app.messages(2);
    }
    fn password_and_recovery(&mut self) {
        let mut change = json!({"password":"second-secret","password_confirmation":"second-secret","current_password":"wrong"});
        let error = self.call("PUT", "/user/password", change.clone(), 422);
        assert_eq!(
            error["errors"]["current_password"],
            json!(["The provided password does not match your current password."])
        );
        change["current_password"] = json!("first-secret");
        self.call("PUT", "/user/password", change, 200);
        let confirm = json!({"password":"second-secret"});
        self.post("/user/confirm-password", confirm.clone(), 201);
        assert_eq!(
            ok_data(self.get("/user/confirmed-password-status"))["confirmed"],
            true
        );
        self.post("/user/two-factor-authentication", Value::Null, 200);
        let secret = ok_data(self.get("/user/two-factor-secret-key"));
        let codes = ok_data(self.get("/user/two-factor-recovery-codes"));
        assert_eq!(codes.as_array().unwrap().len(), 8);
        let step = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            / 30;
        self.post(
            "/user/confirmed-two-factor-authentication",
            json!({"code":totp(secret["secretKey"].as_str().unwrap(),step)}),
            200,
        );
        self.post("/logout", json!({}), 204);
        assert!(self.state()["user"].is_null());
        let result = self.post(
            "/login",
            json!({"email":"new@example.test","password":"second-secret"}),
            200,
        );
        assert_eq!(ok_data(result), json!({"two_factor":true}));
        assert!(self.state()["user"].is_null());
        self.post(
            "/two-factor-challenge",
            json!({"recovery_code":codes[0]}),
            204,
        );
        assert!(!self.state()["user"].is_null());
        self.post("/user/confirm-password", confirm, 201);
        self.call("DELETE", "/user/two-factor-authentication", json!({}), 200);
        self.post("/logout", json!({}), 204);
        assert!(self.state()["user"].is_null());
        self.post("/forgot-password", json!({"email":"new@example.test"}), 200);
        let reset = Url::parse(&self.app.link(3, "/reset-password/")).unwrap();
        let mut data = json!({"email":"new@example.test","token":reset.path_segments().unwrap().next_back().unwrap(),"password":"third-secret","password_confirmation":"wrong"});
        self.post("/reset-password", data.clone(), 422);
        data["password_confirmation"] = json!("third-secret");
        self.post("/reset-password", data.clone(), 200);
        self.post("/reset-password", data, 422);
        assert!(self.state()["user"].is_null());
        self.post(
            "/login",
            json!({"email":"new@example.test","password":"second-secret"}),
            422,
        );
        self.post(
            "/login",
            json!({"email":"new@example.test","password":"third-secret"}),
            200,
        );
        assert_eq!(self.state()["email"], "new@example.test");
    }
}
pub(super) fn check(app: &App) {
    let mut session = Client::new(app);
    session.register();
    session.password_and_recovery();
    let mut other = Client::new(app);
    other.state();
    for status in [422, 422, 422, 422, 422, 429] {
        other.post(
            "/login",
            json!({"email":"blocked@example.test","password":"wrong"}),
            status,
        );
    }
    other.post(
        "/login",
        json!({"email":"independent@example.test","password":"wrong"}),
        422,
    );
}
