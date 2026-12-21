use super::http;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) struct Session<'a> {
    pub(super) server: &'a http::Server,
    pub(super) cookies: BTreeMap<String, String>,
    pub(super) token: String,
    pub(super) prefix: &'static str,
}

impl<'a> Session<'a> {
    pub(super) fn login(server: &'a http::Server, user: &str) -> Self {
        Self::login_at(server, user, "/api")
    }
    pub(super) fn login_at(server: &'a http::Server, user: &str, prefix: &'static str) -> Self {
        assert!(matches!(prefix, "/api" | "/service"));
        let mut session = Self {
            prefix,
            server,
            cookies: BTreeMap::new(),
            token: String::new(),
        };
        session.call("GET", "session", Value::Null, 200);
        let login = session.call(
            "POST",
            "login",
            json!({"email":format!("{user}@example.test"),"password":"admin-session-fixture"}),
            200,
        );
        assert_eq!(login["allowed"], true);
        assert_eq!(login["csrf_token"], session.token);
        session
    }

    pub(super) fn call(&mut self, method: &str, path: &str, body: Value, status: u16) -> Value {
        let mut reply = self.envelope(method, path, body, status);
        if status == 204 {
            return Value::Null;
        }
        reply["data"].take()
    }

    pub(super) fn request(&self, method: &str, path: &str, body: Value) -> http::Reply {
        self.request_with_agent(method, path, body, None)
    }

    pub(super) fn request_with_agent(
        &self,
        method: &str,
        path: &str,
        body: Value,
        user_agent: Option<&str>,
    ) -> http::Reply {
        let cookies = self
            .cookies
            .values()
            .cloned()
            .collect::<Vec<_>>()
            .join("; ");
        let mut headers = vec![("Content-Type", "application/json")];
        let host = format!("localhost:{}", self.server.address.port());
        if let Some(agent) = user_agent {
            headers.push(("User-Agent", agent));
        }
        if self.prefix == "/service" {
            headers.push(("Host", &host));
        }
        if !cookies.is_empty() {
            headers.push(("Cookie", &cookies));
        }
        if !self.token.is_empty() {
            headers.push(("X-CSRF-TOKEN", &self.token));
        }
        let data = if body.is_null() {
            String::new()
        } else {
            body.to_string()
        };
        self.server.send_body(
            method,
            &format!("{}/admin/v1/{path}", self.prefix),
            "application/json",
            headers,
            &data,
        )
    }
    pub(super) fn envelope(&mut self, method: &str, path: &str, body: Value, status: u16) -> Value {
        let reply = self.request(method, path, body);
        assert_eq!(reply.status(), status, "{method} {path}");
        self.accept(&reply)
    }
    pub(super) fn accept(&mut self, reply: &http::Reply) -> Value {
        let status = reply.status();
        for cookie in reply.values("set-cookie") {
            let pair = cookie.split(';').next().unwrap();
            self.cookies
                .insert(pair.split_once('=').unwrap().0.to_owned(), pair.to_owned());
        }
        if status == 204 {
            return Value::Null;
        }
        let result = serde_json::from_str::<Value>(&reply.body).unwrap();
        let data = &result["data"];
        if let Some(csrf) = data["csrf_token"].as_str() {
            self.token = csrf.to_owned();
        }
        result
    }
}
