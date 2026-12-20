//! 用真实 Artisan 子进程对接回环服务，检查协议、诊断脱敏和每次调用的事件。
use super::{
    App, Value,
    fixture::{Fixture, Reply, Request},
    fs, json, run,
};
use sha2::{Digest, Sha256};
use std::time::Duration;
mod basic;
mod cloud;
mod signed;

const ORIGINAL: &str = "  SYNTHETIC_SECRET_INPUT 你好 ";
const TEXT: &str = "SYNTHETIC_SECRET_OUTPUT bonjour";
const KEY: &str = "SYNTHETIC_SECRET_KEY";
const ACCOUNT: &str = "SYNTHETIC_SECRET_ACCOUNT";
const STS: &str = "SYNTHETIC_SECRET_STS";
const APP_ID: &str = "2015063000000001";
fn error_body() -> Value {
    json!({"error":"SYNTHETIC_SECRET_ECHO","message":ORIGINAL})
}
fn translated(language: Option<&str>) -> Value {
    json!({"text":TEXT,"source":language})
}
fn patch(original: &Value, changes: Value) -> Value {
    let mut result = original.clone();
    result
        .as_object_mut()
        .unwrap()
        .extend(changes.as_object().unwrap().clone());
    result
}
fn pairs(bytes: &[u8]) -> Vec<(String, String)> {
    let mut pairs: Vec<_> = form_urlencoded::parse(bytes).into_owned().collect();
    pairs.sort();
    pairs
}

#[derive(Clone)]
struct Case {
    uri: &'static str,
    form: bool,
    check: fn(&Case, &Request, &Value),
    body: Value,
    auth: Option<String>,
    reply: Reply,
}
impl Case {
    fn new(uri: &'static str, body: Value, response: Value) -> Self {
        Self {
            uri,
            body,
            auth: None,
            reply: Reply::json(response),
            form: false,
            check: Self::verify_payload,
        }
    }
    fn response(&self, code: u16, body: Value) -> Self {
        let mut case = self.clone();
        case.reply = Reply {
            code,
            ..Reply::json(body)
        };
        case
    }
    fn verify(&self, request: &Request) {
        assert_eq!(request.method, "POST");
        let split = |uri: &str| {
            let (path, query) = uri.split_once('?').unwrap_or((uri, ""));
            (path.to_owned(), pairs(query.as_bytes()))
        };
        assert_eq!(split(&request.uri), split(self.uri));
        let kind = request.headers["content-type"].split(';').next().unwrap();
        let data: Value = if self.form {
            assert_eq!(kind, "application/x-www-form-urlencoded");
            let mut fields = json!({});
            for (key, value) in pairs(&request.body) {
                assert!(fields.get(&key).is_none());
                fields[key] = json!(value);
            }
            fields
        } else {
            assert_eq!(kind, "application/json");
            serde_json::from_slice(&request.body).unwrap()
        };
        (self.check)(self, request, &data);
    }
    fn verify_payload(&self, request: &Request, data: &Value) {
        assert_eq!(*data, self.body);
        assert_eq!(request.header("authorization"), self.auth.as_deref());
    }
}
struct Suite {
    app: App,
    http: Fixture,
}
impl Suite {
    fn new() -> Self {
        let mut app = App::new("translate_app", "sqlite");
        app.settings.extend([
            ("TRANSLATE_TEST_KEY", KEY.into()),
            ("TRANSLATE_DRIVER", "protocol".into()),
            ("TRANSLATE_TEST_AK", ACCOUNT.into()),
            ("TRANSLATE_TEST_STS", STS.into()),
            ("TRANSLATE_TEST_APP_ID", APP_ID.into()),
            (
                "TRANSLATE_TEST_OBSERVATIONS",
                app.path("observations.log").to_str().unwrap().into(),
            ),
        ]);
        Self {
            app,
            http: Fixture::new(),
        }
    }
    fn profile(&self, driver: &str, path: &str, options: Value) -> Value {
        patch(
            &json!({"driver":driver,"base_url":format!("{}{path}",self.http.url()),"timeout_ms":3000}),
            options,
        )
    }
    fn observations(&self) -> String {
        let file = self.app.path("observations.log");
        if file.exists() {
            fs::read_to_string(file).unwrap()
        } else {
            String::new()
        }
    }
    fn invoke(
        &self,
        profile: &Value,
        cases: &[Case],
        args: &[&str],
        expected: Result<Value, &str>,
        events: &[&str],
    ) {
        let before = self.observations();
        let out = self.app.path("stdout");
        let err = self.app.path("stderr");
        let mut cmd = self.app.command();
        cmd.args(["artisan", "--no-ansi"])
            .args(args)
            .env(
                "TRANSLATE_TEST_PROFILES",
                json!({"protocol":profile}).to_string(),
            )
            .stdout(fs::File::create(&out).unwrap())
            .stderr(fs::File::create(&err).unwrap());
        let replies = cases.iter().map(|c| c.reply.clone()).collect::<Vec<_>>();
        let (status, requests) = self.http.exchange(&replies, || run(&mut cmd, 12));
        for (case, request) in cases.iter().zip(requests.iter()) {
            case.verify(request);
        }
        let stdout = fs::read_to_string(out).unwrap();
        let stderr = fs::read_to_string(err).unwrap();
        match expected {
            Ok(value) => {
                assert_eq!(status.code(), Some(0), "{stderr}");
                if !value.is_null() {
                    assert_eq!(serde_json::from_str::<Value>(&stdout).unwrap(), value);
                }
            }
            Err(error) => {
                let diagnostic = stdout + &stderr;
                assert!(!diagnostic.contains("SYNTHETIC_SECRET"));
                assert_eq!(status.code(), Some(1), "{diagnostic}");
                assert!(
                    diagnostic.contains(error),
                    "期望 {error}，收到 {diagnostic}"
                );
            }
        }
        let after = self.observations();
        assert_eq!(
            after
                .strip_prefix(&before)
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            events
        );
    }
    fn finish(&self, n: usize, digest: &str) {
        let trace = self.observations();
        assert_eq!(trace.lines().count(), n);
        assert_eq!(hex::encode(Sha256::digest(trace)), digest);
    }
}

struct Driver<'a> {
    suite: &'a Suite,
    profile: Value,
    exchange: Case,
    target: &'static str,
    oauth: Option<Case>,
}
impl<'a> Driver<'a> {
    fn new(suite: &'a Suite, profile: Value, exchange: Case) -> Self {
        Self {
            suite,
            profile,
            exchange,
            target: "zh-Hant",
            oauth: None,
        }
    }
    fn request(
        &self,
        profile: &Value,
        case: Case,
        target: &str,
        source: Option<&str>,
        expected: Result<Value, &str>,
    ) {
        let mut args = vec!["translate:request", ORIGINAL, target];
        if let Some(source) = source {
            args.push(source);
        }
        let events = if case.reply.delay.is_zero() {
            ["request", "response"]
        } else {
            ["request", "failure"]
        };
        let cases: Vec<_> = self.oauth.iter().cloned().chain([case]).collect();
        self.suite.invoke(profile, &cases, &args, expected, &events);
    }
    fn auto(&self, value: Value) {
        self.request(
            &self.profile,
            self.exchange.clone(),
            self.target,
            None,
            Ok(value),
        );
    }
    fn reject(&self, profile: &Value, target: &str, error: &str) {
        self.suite.invoke(
            profile,
            &[],
            &["translate:request", ORIGINAL, target],
            Err(error),
            &[],
        );
    }
    fn error(&self, status: u16, body: Value, category: &str) {
        self.request(
            &self.profile,
            self.exchange.response(status, body),
            self.target,
            None,
            Err(category),
        );
    }
    fn errors(&self, entries: &[(u16, &str)]) {
        for &(code, category) in entries {
            self.error(code, error_body(), category);
        }
    }
    fn timeout(&self, ms: u64) {
        let mut case = self.exchange.clone();
        case.reply.delay = Duration::from_millis(450);
        self.request(
            &patch(&self.profile, json!({"timeout_ms":ms})),
            case,
            self.target,
            None,
            Err("Timeout"),
        );
    }
}
