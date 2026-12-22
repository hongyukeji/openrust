//! Hive V2 送审与 V1 查单协议。每次调用都匹配请求数量、项目凭据、私有版本或分页偏移。
use super::*;
pub(super) const PROJECT: u32 = 48175;
pub(super) const TOKEN: &str = "fixture-hive-video-project-token";
pub(super) const OCR: &str = "fixture-hive-video-ocr-project-token";
pub(super) const SPEECH: &str = "fixture-hive-video-speech-project-token";
pub(super) const TASK: &str = "dd52c0d0-9ec7-11ea-98a3-4b92424b8366";
pub(super) const CALLBACK: &str = "https://moderation-callback.fixture.invalid/api/hive";
pub(super) const PRIVATE: &str = "hidden-hive-frame-reference";
pub(super) const RETRY_SECONDS: i64 = 120;
const OTHER: &str = "b9388470-a078-11ea-a390-db89c3c0393a";
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Model {
    Visual,
    Ocr,
    Speech,
}
impl Model {
    fn identity(self) -> (u32, &'static str, &'static str) {
        match self {
            Self::Visual => (PROJECT, TOKEN, "CATEGORIZATION"),
            Self::Ocr => (48176, OCR, "OCR_MODERATION"),
            Self::Speech => (48177, SPEECH, "TRANSCRIPTION"),
        }
    }
    fn output(self, mode: &str, offset: usize) -> Value {
        match self {
            Self::Visual => {
                if matches!(mode, "paged" | "capped" | "pending-later")
                    && (offset == 0 || mode == "capped")
                {
                    return Value::Array((0..64).map(|i|json!({"time":offset+i,"classes":[{"class":"general_nsfw","score":0.1}]})).collect());
                }
                if mode == "too-many" {
                    return Value::Array((0..65).map(|i| json!({"time":i,"classes":[]})).collect());
                }
                if mode == "empty" {
                    return json!([]);
                }
                let class =
                    json!({"class":"gun_in_hand","score":if mode=="bad-score"{1.5}else{0.97}});
                json!([{"time":if mode=="bad-time"{-1.0}else if offset==64{64.5}else{2.25},
 "media_link":format!("https://restricted.fixture.invalid/{PRIVATE}"),
 "classes":vec![class;if mode=="duplicate-class"{2}else{1}]}])
            }
            Self::Ocr => {
                let results = json!([{"block_text":PRIVATE,"pii_entities":[{"match":PRIVATE}],"classes":[{"class":"hate","score":if mode=="bad-score"{9}else{2}},{"class":"violence","score":-1}]}]);
                json!([{"time":if mode=="bad-time"{-1.0}else{1.44},"frame_results":if mode=="empty"{json!([])}else{results}}])
            }
            Self::Speech => {
                let results = json!([{"start_char_index":2,"end_char_index":18,"classes":[{"class":"violence","score":if mode=="bad-score"{9}else{3}},{"class":"hate","score":-1}]}]);
                json!([{"transcript":PRIVATE,"words":[{"time":2.25,"alternatives":[{"text":PRIVATE}]}],"classifications":if mode=="empty"{json!([])}else{results}}])
            }
        }
    }
    fn summary(self, mode: &str, offset: usize) -> Reply {
        let (project, _, model) = self.identity();
        let input = if matches!(mode, "cached" | "wrong-input") {
            OTHER
        } else {
            TASK
        };
        let model = match (mode, self) {
            ("wrong-model", Self::Visual) => "OCR_MODERATION",
            ("wrong-model", _) => "CATEGORIZATION",
            _ => model,
        };
        let mut r = Reply::json(
            json!({"id":TASK,"project_id":project,"status":[{"status":{"code":"0"},"response":{"input":{"id":input,"project_id":project,"model_type":model},"output":self.output(mode,offset)}}]}),
        );
        match mode {
            "cached" => r.body["from_cache"] = json!(true),
            "pending-later" if offset > 0 => r.body["status"] = json!([]),
            "pending" => r.body["status"] = json!([]),
            "accepted" => {
                r.code = 202;
                r.body = json!({});
            }
            "wrong-task" => r.body["id"] = json!(OTHER),
            "wrong-project" => r.body["project_id"] = json!(project + 1),
            "rate" | "retry-rate" => {
                r.code = 429;
                if mode == "retry-rate" {
                    r.retry_after = vec![RETRY_SECONDS.to_string()];
                }
            }
            _ => (),
        }
        r
    }
}
pub(super) struct Hive<'a> {
    pub supplier: Fixture,
    pub media: Media<'a>,
    pub model: Model,
    pub callback: String,
    pub pages: std::cell::Cell<usize>,
}
impl Hive<'_> {
    pub fn quiet<T>(&self, invoke: impl FnOnce() -> T) -> T {
        self.supplier.exchange(&[], invoke).0
    }
    pub fn submit<T>(&self, index: usize, mode: &str, invoke: impl FnOnce() -> T) -> T {
        let (project, token, _) = self.model.identity();
        let mut r = Reply::json(json!({"id":TASK,"project_id":project,"callback":self.callback}));
        match mode {
            "wrong-project" => r.body["project_id"] = json!(project + 1),
            "wrong-callback" => r.body["callback"] = json!(format!("{}/other", self.callback)),
            "missing-id" => {
                r.body.as_object_mut().unwrap().remove("id").unwrap();
            }
            "nil-id" => r.body["id"] = json!("00000000-0000-0000-0000-000000000000"),
            "auth" => r.code = 403,
            "server" => r.code = 503,
            "rate" => r.body = json!({"code":429,"error":TOKEN}),
            "malformed" => r.raw = Some(vec![b'{']),
            "timeout" => r.delay = Duration::from_millis(1300),
            "accepted" => (),
            _ => panic!("未知送审模式"),
        }
        let (result, reqs) = self.supplier.exchange(&[r], invoke);
        let req = &reqs[0];
        assert_eq!(req.method, "POST");
        assert_eq!(req.uri, "/api/v2/task/async");
        assert_eq!(req.headers["authorization"], format!("Token {token}"));
        assert_eq!(
            req.headers["content-type"],
            "application/x-www-form-urlencoded"
        );
        let mut params = form(&req.body);
        assert_eq!(params.remove("callback_url").unwrap(), self.callback);
        self.media
            .check_download(&params.remove("url").unwrap(), &self.media.versions[index]);
        assert!(params.is_empty());
        result
    }
    pub fn query<T>(&self, mode: &str, invoke: impl FnOnce() -> T) -> T {
        let n = match mode {
            "paged" | "pending-later" => 2,
            "capped" => 4,
            _ => 1,
        };
        let replies: Vec<_> = (0..n).map(|i| self.model.summary(mode, 64 * i)).collect();
        let (result, reqs) = self.supplier.exchange(&replies, invoke);
        self.verify_queries(&reqs);
        result
    }

    pub fn query_with_hint<T: Send>(
        &self,
        query: impl FnOnce() -> T + Send,
        hint: impl FnOnce(),
    ) -> T {
        use std::{sync::mpsc, thread};
        let (arrived, ready) = mpsc::channel();
        let model = self.model;
        let (result, reqs) = self.supplier.respond(
            1,
            |_, _| {
                let (release, pending) = mpsc::channel();
                arrived.send(release).unwrap();
                pending.recv_timeout(Duration::from_secs(20)).unwrap();
                model.summary("pending", 0)
            },
            || {
                thread::scope(|scope| {
                    let lookup = scope.spawn(query);
                    let release = ready.recv_timeout(Duration::from_secs(10)).unwrap();
                    hint();
                    release.send(()).unwrap();
                    lookup.join().unwrap()
                })
            },
        );
        self.verify_queries(&reqs);
        result
    }

    fn verify_queries(&self, requests: &[Request]) {
        for (i, req) in requests.iter().enumerate() {
            assert_eq!(req.method, "GET");
            assert_eq!(
                req.headers["authorization"],
                format!("Token {}", self.model.identity().1)
            );
            let (path, query) = req.uri.split_once('?').unwrap();
            assert_eq!(path, "/api/v1/task");
            let mut params = form(query.as_bytes());
            assert_eq!(params.remove("task_id").unwrap(), TASK);
            assert_eq!(params.remove("frame_offset").unwrap(), (i * 64).to_string());
            assert_eq!(params.remove("frame_limit").unwrap(), "64");
            assert!(params.is_empty());
        }
        self.pages.set(self.pages.get() + requests.len());
    }
}
