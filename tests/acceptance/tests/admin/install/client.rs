use super::*;
use std::cell::RefCell;
use std::collections::BTreeMap;

pub(super) struct Client<'a> {
    pub host: &'a Host,
    cookies: RefCell<BTreeMap<String, PathBuf>>,
    pub token: String,
    pub agent: String,
}
pub(super) const API: &str = "/api/admin/v1/";
pub(super) fn endpoint(path: &str) -> String {
    if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("{API}{path}")
    }
}
impl<'a> Client<'a> {
    pub fn new(host: &'a Host) -> Self {
        Self {
            host,
            cookies: RefCell::default(),
            token: String::new(),
            agent: "admin".to_owned(),
        }
    }
    pub fn fetch(
        &self,
        method: &str,
        path: &str,
        statuses: &[u16],
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> (String, Vec<u8>) {
        let path = endpoint(path);
        let tmp = Scratch::new("admin-request");
        let out = tmp.path().join("body");
        let cookie = self
            .cookies
            .borrow_mut()
            .entry(self.agent.clone())
            .or_insert_with(|| self.host.root.join(uuid::Uuid::new_v4().to_string()))
            .clone();
        let mut command = Command::new("curl");
        command
            .args([
                "-qsS",
                "--globoff",
                "--noproxy",
                "*",
                "--max-time",
                "5",
                "--dump-header",
                "-",
                "-o",
            ])
            .arg(&out)
            .arg("-b")
            .arg(&cookie)
            .arg("-c")
            .arg(cookie)
            .args(["-A", &self.agent, "-X", method]);
        let mut fields = String::new();
        for (k, v) in headers {
            assert!(!v.contains(['\r', '\n']));
            fields.push_str(&format!("{k}: {v}\n"));
        }
        fs::write(tmp.path().join("headers"), fields).unwrap();
        command.current_dir(tmp.path()).args(["-H", "@headers"]);
        if !body.is_empty() {
            fs::write(tmp.path().join("payload"), body).unwrap();
            command.args(["--data-binary", "@payload"]);
        }
        let result = command
            .arg(format!("{}{path}", self.host.base))
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{method} {} 请求失败（{}）{}",
            path.split('?').next().unwrap(),
            result.status,
            String::from_utf8_lossy(&result.stderr).trim()
        );
        let response = String::from_utf8(result.stdout).unwrap();
        let status = response
            .lines()
            .rfind(|s| s.starts_with("HTTP/"))
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<u16>()
            .unwrap();
        assert!(
            statuses.contains(&status),
            "{method} {} 返回 {status}，预期 {statuses:?}",
            path.split('?').next().unwrap()
        );
        (response, fs::read(out).unwrap())
    }
    pub fn raw(
        &self,
        method: &str,
        path: &str,
        statuses: &[u16],
        value: Value,
        token: &str,
    ) -> Vec<u8> {
        let data = if value.is_null() {
            vec![]
        } else {
            serde_json::to_vec(&value).unwrap()
        };
        self.fetch(
            method,
            path,
            statuses,
            &[
                ("Accept", "application/json"),
                ("Content-Type", "application/json"),
                ("X-CSRF-TOKEN", token),
            ],
            &data,
        )
        .1
    }
    pub fn call(&self, method: &str, path: &str, status: u16, value: Value, token: &str) -> Value {
        let data = self.raw(method, path, &[status], value, token);
        if data.is_empty() {
            Null
        } else {
            serde_json::from_slice(&data).unwrap_or_else(|_| json!({"bytes":B64.encode(data)}))
        }
    }
    pub fn get(&self, path: &str) -> Value {
        self.call("GET", path, 200, Null, "")["data"].take()
    }
    pub fn read(&self, path: &str) -> Value {
        self.call("GET", path, 200, Null, "")
    }
    pub fn deny(&self, path: &str, status: u16) {
        self.raw("GET", path, &[status], Null, "");
    }
    pub fn write(&self, method: &str, path: &str, status: u16, value: Value) -> Value {
        self.call(method, path, status, value, &self.token)
    }
    pub fn logout_and_check_previous_session(&self) {
        let jar = self.cookies.borrow().get(&self.agent).unwrap().clone();
        let previous = fs::read(&jar).unwrap();
        assert!(previous.contains(&b'\t'));
        self.write("POST", "logout", 204, json!({}));
        self.deny("me", 401);
        fs::write(jar, previous).unwrap();
        self.deny("me", 401);
    }

    pub fn assets(&self) {
        self.get("/up");
        let status = if self.host.mode.api { 404 } else { 200 };
        for url in ["/admin", "/admin/articles"] {
            self.deny(url, status);
        }
        for name in ["admin.js", "app.css"] {
            let response = self.raw("GET", &format!("/vendor/admin/{name}"), &[status], Null, "");
            if status == 200 {
                assert!(
                    response
                        == fs::read(
                            source()
                                .join("vendor/openrust-admin/resources/assets")
                                .join(name)
                        )
                        .unwrap(),
                    "嵌入资源有差异 {name}"
                );
            }
        }
        let views = self.host.root.join("resources/views");
        fs::create_dir_all(&views).unwrap();
        let template = if self.host.mode.inertia {
            "app.blade.html"
        } else {
            "welcome.blade.html"
        };
        fs::copy(
            source().join("resources/views").join(template),
            views.join(template),
        )
        .unwrap();
        let home = String::from_utf8(self.raw("GET", "/", &[200], Null, "")).unwrap();
        assert!(home.contains("<html") && !home.contains("/vendor/admin/"));
        if self.host.mode.inertia {
            use md5::{Digest, Md5};
            let manifest = fs::read(self.host.root.join("public/build/manifest.json")).unwrap();
            let v: Value = serde_json::from_slice(&manifest).unwrap();
            let entry = v["resources/js/app.tsx"]["file"].as_str().unwrap();
            assert!(
                home.contains(entry)
                    && !self
                        .raw("GET", &format!("/build/{entry}"), &[200], Null, "")
                        .is_empty()
            );
            let digest = hex::encode(Md5::digest(&manifest));
            let (headers, body) = self.fetch(
                "GET",
                "/",
                &[200],
                &[("X-Inertia", "true"), ("X-Inertia-Version", &digest)],
                &[],
            );
            assert!(
                headers
                    .lines()
                    .any(|h| h.eq_ignore_ascii_case("x-inertia: true"))
            );
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap()["component"],
                "Welcome"
            );
        }
        if status == 200 {
            assert!(
                String::from_utf8(self.raw("GET", "/admin/roles", &[200], Null, ""))
                    .unwrap()
                    .contains("/vendor/admin/admin.js?id=")
            );
        }
        for path in [
            "me",
            "me/devices",
            "avatars/1/1",
            "maintenance",
            "roles/members/2/devices",
            "roles/members/2/password",
            "permissions",
            "roles/scopes/users",
        ] {
            self.deny(path, 401);
        }
    }
}
impl Client<'_> {
    pub fn insert(&self, path: &str, value: Value) -> u64 {
        self.write("POST", path, 201, value)["data"]["id"]
            .as_u64()
            .unwrap()
    }
}
impl<'a> Client<'a> {
    // 为并发请求复制同一会话的 Cookie，避免两个 curl 进程同时写同一文件。
    pub fn fork(&self) -> Self {
        let mut other = Self::new(self.host);
        other.agent = self.agent.clone();
        other.token = self.token.clone();
        let path = self.host.root.join(uuid::Uuid::new_v4().to_string());
        fs::copy(&self.cookies.borrow()[&self.agent], &path).unwrap();
        other.cookies.get_mut().insert(self.agent.clone(), path);
        other
    }
}
