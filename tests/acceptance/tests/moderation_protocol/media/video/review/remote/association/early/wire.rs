//! 仅使用临时账号，按真实请求字节构造签名。错误表单也按宽松解码值正确签名。
use super::*;
use sha2::{Digest, Sha256};
const TENCENT: [&str; 3] = [
    "vm-local-test-seed-01",
    "vm-local-test-seed-02",
    "vm-local-test-seed-other",
];
const ALIYUN: [&str; 3] = [
    "aliyun_video_seed_01",
    "aliyun_video_seed_02",
    "aliyun_video_seed_other",
];
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Provider {
    Sight,
    Tencent,
    Aliyun,
}
use Provider::*;
impl Provider {
    pub fn task(self) -> &'static str {
        match self {
            Sight => TASK,
            Tencent => tencent::TASK,
            Aliyun => aliyun::TASK,
        }
    }
    fn seeds(self) -> [&'static str; 3] {
        match self {
            Sight => unreachable!(),
            Tencent => TENCENT,
            Aliyun => ALIYUN,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Sight => "sightengine",
            Tencent => "tencent",
            Aliyun => "aliyun",
        }
    }
    fn url(self) -> String {
        format!(
            "https://callback.example.test/api/drivers/moderation/{}-callback",
            self.name()
        )
    }
    pub fn configure(self, app: &mut App<'_>) {
        let (creds, endpoint, url, enable) = match self {
            Sight => return,
            Tencent => (
                crate::tencent::CURRENT,
                "MODERATION_FIXTURE_TENCENT_VIDEO",
                "MODERATION_FIXTURE_TENCENT_CALLBACK_URL",
                "MODERATION_CALLBACK_FIXTURE_TENCENT",
            ),
            Aliyun => (
                crate::aliyun::CURRENT,
                "MODERATION_FIXTURE_ALIYUN_VIDEO",
                "MODERATION_FIXTURE_ALIYUN_CALLBACK_URL",
                "MODERATION_CALLBACK_FIXTURE_ALIYUN",
            ),
        };
        let [(_, identity), (_, secret), (_, token)] = creds;
        for (suffix, seed) in ["video.r1", "video.r2", "other.r1"]
            .into_iter()
            .zip(self.seeds())
        {
            let path = app
                .root
                .join(format!("credentials/{}-{suffix}.json", self.name()));
            let data = if self == Tencent {
                json!({"secret_id":identity,"secret_key":secret,"security_token":token,"video_callback_seed":seed})
            } else {
                json!({"access_key_id":identity,"access_key_secret":secret,"security_token":token,"video_callback_seed":seed})
            };
            secret_file(&path, data);
        }
        app.private.extend(self.seeds());
        app.private.extend([secret, token]);
        app.env.extend([
            (endpoint, app.endpoint.clone()),
            (url, self.url()),
            (enable, "1".into()),
            (
                "MODERATION_FIXTURE_DURABLE_VIDEO_PROFILE",
                format!("{}-videos", self.name()),
            ),
        ]);
    }
    pub fn submitted(self, req: &Request) -> (String, Option<String>, Reply) {
        match self {
            Tencent => {
                tencent::submit_with_callback(req, "accepted", Some((&self.url(), TENCENT[1])))
            }
            Aliyun => aliyun::submit_with_callback(req, "accepted", Some((&self.url(), ALIYUN[1]))),
            Sight => (String::new(), None, submission("accepted")),
        }
    }
    pub fn check_query<T>(self, remote: &Remote, invoke: impl FnOnce() -> T) -> T {
        match self {
            Sight => remote.call(Action::Query, lookup("finished"), invoke),
            Tencent => {
                let (value, requests) = remote.supplier.exchange(
                    &[tencent::query(self.task(), &remote.supplier.url(), false)],
                    invoke,
                );
                tencent::check(&requests[0], self.task(), false);
                value
            }
            Aliyun => {
                let (value, requests) = remote
                    .supplier
                    .exchange(&[aliyun::query(self.task(), "", false)], invoke);
                assert_eq!(
                    crate::aliyun::verify(
                        &requests[0],
                        "VideoModerationResult",
                        "videoDetection",
                        false
                    ),
                    json!({"taskId":self.task()})
                );
                value
            }
        }
    }
    pub fn post(self, app: &App<'_>, proxy: &Ingress, marker: &str, fault: &str, previous: bool) {
        let other = marker == "other";
        if self == Sight {
            return sight(app, proxy, "finished", marker, other, fault);
        }
        let seed = self.seeds()[if other {
            2
        } else if previous {
            0
        } else {
            1
        }];
        let mut headers = vec![];
        let mut path = format!("/api/drivers/moderation/{}-callback", self.name());
        if other {
            path.push_str("-other");
        }
        let signed;
        let data = if self == Tencent {
            let status = if marker == "fragment" {
                "RUNNING"
            } else {
                "FINISH"
            };
            let policy = if marker == "policy" {
                "different_policy"
            } else {
                "video_profile"
            };
            let kind = if marker == "live" {
                "LIVE_VIDEO"
            } else {
                "VIDEO"
            };
            let mut raw=serde_json::to_string_pretty(&json!({"TaskId":self.task(),"Type":kind,"Status":status,"BizType":policy,"AudioText":marker,"Suggestion":"Pass"})).unwrap();
            signed = hex::encode(Sha256::digest(format!("{seed}{raw}")));
            headers.push(("Content-Type", "application/json"));
            if fault != "missing" {
                headers.push(("X-Signature", &signed));
                if fault == "duplicate" {
                    headers.push(("X-Signature", &signed));
                }
            }
            if fault == "changed" {
                raw.push(' ');
            }
            raw
        } else {
            let content_type = if fault == "wrong-type" {
                "text/plain"
            } else {
                "application/x-www-form-urlencoded; charset=UTF-8"
            };
            headers.push(("Content-Type", content_type));
            if fault == "duplicate-content-type" {
                headers.push(("Content-Type", content_type));
            }
            let code = match marker {
                "fragment" => json!(280),
                "unsupported-status" => json!(599),
                _ => json!("200"),
            };
            let suffix = match fault {
                "bad-escape" => "%ZZ",
                "bad-utf8" => "�",
                _ => "",
            };
            let mut content=serde_json::to_string_pretty(&json!({"Data":{"TaskId":self.task(),"RiskLevel":"none"},"Code":code,"Message":format!("{marker}{suffix} 字幕 + & /")})).unwrap();
            let uid = if other || fault == "wrong-uid" {
                "9999900000000000"
            } else {
                "1234500000000000"
            };
            let checksum = hex::encode(Sha256::digest(format!("{uid}{seed}{content}")));
            if fault == "changed" {
                content.push(' ');
            }
            let mut form = form_urlencoded::Serializer::new(String::new());
            form.append_pair("content", &content);
            if fault != "missing" {
                form.append_pair("checksum", &checksum);
                if fault == "duplicate" {
                    form.append_pair("checksum", &checksum);
                }
            }
            let raw = form.finish();
            assert!(raw.contains("%2B"));
            match fault {
                "bad-escape" => {
                    assert!(raw.contains("%25ZZ"));
                    raw.replace("%25ZZ", "%ZZ")
                }
                "bad-utf8" => {
                    assert!(raw.contains("%EF%BF%BD"));
                    raw.replace("%EF%BF%BD", "%FF")
                }
                _ => raw,
            }
        };
        let (code, result) = proxy.post(&path, &headers, data.as_bytes());
        app.safe(&result);
        assert_eq!(
            code,
            match fault {
                "bad-utf8" => 400,
                "" => 200,
                _ => 500,
            },
            "{fault}: {result}"
        );
    }
}
