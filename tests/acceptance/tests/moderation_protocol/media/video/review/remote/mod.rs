//! Sightengine 点播异步协议。所有闸门都在完整请求到达后才允许改变本地状态。
use super::*;
use std::{process::Stdio, sync::mpsc, thread};
const PRIVATE: &str = "sightengine-hidden-ocr-original";
const TASK: &str = "med_detailed";
const USER: &str = "local-sightengine-account";
fn accepted() -> Value {
    json!({"state":"Submitted","task":TASK})
}
fn submission(mode: &str) -> Reply {
    match mode {
        "accepted" | "lost-id" => Reply::json(json!({"status":"success","media":{
           "id":if mode=="accepted"{TASK}else{"invalid-media-id"},"uri":PRIVATE
        }})),
        "quota" => failure(429),
        _ => panic!("未知提交响应"),
    }
}
fn failure(code: u16) -> Reply {
    Reply {
        code,
        ..Reply::json(json!({"status":"failure","error":{"message":PRIVATE}}))
    }
}
fn lookup(state: &str) -> Reply {
    Reply::json(json!({
     "status":"success","request":{"id":"se-query-reference"},
     "output":{
       "media":{"id":TASK,"uri":PRIVATE},
       "data":{"status":state,"progress":0.6,"frames":[{
         "info":{"position":1.125},"violence":{"prob":0.96},
         "text":{"detected_categories":["email"],"detections":{"email":{"details":[{"match":PRIVATE}]}}}
       }]}
     }
    }))
}
struct Remote<'a> {
    supplier: Fixture,
    media: Media<'a>,
}
#[derive(Clone, Copy)]
enum Action<'a> {
    Submit(usize),
    Query,
    Lookup(&'a str),
    Cancel(&'a str),
}
impl Remote<'_> {
    fn verify(&self, op: Action, req: &Request) {
        let mut fields = match op {
            Action::Submit(index) => {
                assert_eq!(req.method, "POST");
                assert_eq!(req.uri, "/1.0/video/check.json");
                let mut params = text_form(req, "api_user", USER);
                self.media.check_download(
                    &params.remove("stream_url").unwrap(),
                    &self.media.versions[index],
                );
                for (key, val) in [
                    ("models", "violence,text-content-2.0"),
                    ("text_categories", "email"),
                    ("max_duration", "900"),
                ] {
                    assert_eq!(params.remove(key).as_deref(), Some(val));
                }
                params
            }
            Action::Cancel(task) => {
                assert_eq!(req.method, "DELETE");
                assert_eq!(req.uri, "/1.0/video/byid.json");
                let mut params = text_form(req, "api_user", USER);
                assert_eq!(params.remove("id").as_deref(), Some(task));
                params
            }
            Action::Query | Action::Lookup(_) => {
                let task = if let Action::Lookup(task) = op {
                    task
                } else {
                    TASK
                };
                assert_eq!(req.method, "GET");
                let (uri, params) = req.uri.split_once('?').unwrap();
                assert_eq!(uri, "/1.0/video/byid.json");
                let mut params = form(params.as_bytes());
                assert_eq!(params.remove("api_user").as_deref(), Some(USER));
                assert_eq!(params.remove("id").as_deref(), Some(task));
                params
            }
        };
        assert_eq!(fields.remove("api_secret").as_deref(), Some(SECRET));
        assert!(fields.is_empty());
    }
    fn call<T>(&self, op: Action, reply: Reply, invoke: impl FnOnce() -> T) -> T {
        let (v, reqs) = self.supplier.exchange(&[reply], invoke);
        self.verify(op, &reqs[0]);
        v
    }
    fn quiet<T>(&self, invoke: impl FnOnce() -> T) -> T {
        self.supplier.exchange(&[], invoke).0
    }
    fn paused<T, V: Send>(
        &self,
        op: Action,
        reply: Reply,
        invoke: impl FnOnce() -> V + Send,
        during: impl FnOnce() -> T,
    ) -> (V, T) {
        let (tx, rx) = mpsc::channel();
        let (result, requests) = self.supplier.respond(
            1,
            |_, _| {
                let (release, wait) = mpsc::channel();
                tx.send(release).unwrap();
                wait.recv_timeout(Duration::from_secs(20)).unwrap();
                reply.clone()
            },
            || {
                thread::scope(|s| {
                    let pending = s.spawn(invoke);
                    let release = rx.recv_timeout(Duration::from_secs(8)).unwrap();
                    let value = during();
                    release.send(()).unwrap();
                    (pending.join().unwrap(), value)
                })
            },
        );
        self.verify(op, &requests[0]);
        result
    }
}

impl App<'_> {
    fn process(&self, op: &str, review: &Value) -> Value {
        self.command(op, "app", "tenant", review)
    }
    fn update_check(&self, r: &Value, assignment: &str) {
        self.db.fixture_write(&format!(
            "UPDATE moderation_checks SET {assignment} WHERE id = '{}'",
            check_id(r)
        ));
    }
    fn expire(&self, r: &Value) {
        self.db.fixture_write(&format!(
            "UPDATE moderation_reviews SET deadline_at = 1 WHERE id = '{}'",
            id(r)
        ));
    }
    fn serve(&self, name: &str, cases: impl FnOnce()) {
        let log = self.root.join(name);
        let out = fs::File::create_new(&log).unwrap();
        let app = http::Server::launch_with_output(
            self.cmd().stderr(out.try_clone().unwrap()),
            out.into(),
        );
        cases();
        drop(app);
        let text = fs::read_to_string(log).unwrap();
        self.safe(&text);
        assert!(!text.contains(PRIVATE));
    }
    fn recache(&self, env: Option<(&str, &str)>) {
        for action in ["config:clear", "config:cache"] {
            let mut cmd = self.cmd();
            if let Some((key, v)) = env {
                cmd.env(key, v);
            }
            self.cli(&mut cmd, &[action]);
        }
    }
    fn stage_remote(&self, intent: &str, version: &str) -> Value {
        serde_json::from_str(&self.cli(
            &mut self.cmd(),
            &[CMD, "stage", "app", "tenant", intent, version],
        ))
        .unwrap()
    }
}

mod submit;

fn replace_account(app: &App, r: &Value) {
    let clause = format!("WHERE id='{}'", id(r));
    let mut profile: Value = serde_json::from_str(&app.single(&format!(
        "SELECT profile_revision FROM moderation_reviews {clause}"
    )))
    .unwrap();
    profile["account"] = json!("replacement-account");
    app.db.fixture_write(&format!(
        "UPDATE moderation_reviews SET profile_revision='{}' {clause}",
        profile.to_string().replace('\'', "''")
    ));
}
fn interrupt(
    app: &App,
    remote: &Remote,
    r: &Value,
    cmd: &str,
    op: Action,
    mut response: Reply,
    during: impl FnOnce(),
) {
    // 进程在上游已经收到请求后退出，回写时可能发现对端已断开。
    response.disconnected = true;
    let mut child = app
        .cmd()
        .args(["artisan", CMD, cmd, "app", "tenant", id(r)])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let (reached, wait) = mpsc::channel();
        let (release, receiver) = mpsc::channel();
        let receiver = std::sync::Mutex::new(receiver);
        let (_, requests) = remote.supplier.respond(
            1,
            |_, _| {
                reached.send(()).unwrap();
                receiver
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(20))
                    .unwrap();
                response.clone()
            },
            || {
                wait.recv_timeout(Duration::from_secs(8)).unwrap();
                child.kill().unwrap();
                assert!(!child.wait().unwrap().success());
                during();
                release.send(()).unwrap();
            },
        );
        remote.verify(op, &requests[0]);
    }));
    if let Err(e) = outcome {
        let _ = child.kill();
        let _ = child.wait();
        std::panic::resume_unwind(e);
    }
}

mod cancel;

mod association;
mod direct;
