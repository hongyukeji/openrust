//! 用独立的签名计算核对 ACS3、短期凭据和表单中的业务参数。
use super::*;
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, sync::Mutex};
pub(super) const CURRENT: [(&str, &str); 3] = [
    ("FIXTURE_ALIYUN_ID", "initial-access-identity"),
    ("FIXTURE_ALIYUN_SECRET", "initial-isolated-key"),
    ("FIXTURE_ALIYUN_TOKEN", "initial-isolated-token"),
];
pub(super) const ROTATED: [(&str, &str); 3] = [
    ("FIXTURE_ALIYUN_ID", "rotated-access-identity"),
    ("FIXTURE_ALIYUN_SECRET", "rotated-isolated-key"),
    ("FIXTURE_ALIYUN_TOKEN", "rotated-isolated-token"),
];
static NONCES: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));
static DATE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$").unwrap());
pub(super) fn verify(req: &Request, action: &str, service: &str, rotated: bool) -> Value {
    let [(_, id), (_, key), (_, token)] = if rotated { ROTATED } else { CURRENT };
    let h = &req.headers;
    assert_eq!(req.method, "POST");
    assert_eq!(req.uri, "/");
    assert_eq!(h["content-type"], "application/x-www-form-urlencoded");
    let digest = hex::encode(Sha256::digest(&req.body));
    assert_eq!(h["x-acs-content-sha256"], digest);
    assert_eq!(h["x-acs-action"], action);
    assert_eq!(h["x-acs-version"], "2022-03-02");
    assert!(DATE.is_match(&h["x-acs-date"]));
    assert_eq!(h["x-acs-security-token"], token);
    assert!(
        NONCES
            .lock()
            .unwrap()
            .insert(h["x-acs-signature-nonce"].clone())
    );
    let names = [
        "content-type",
        "host",
        "x-acs-action",
        "x-acs-content-sha256",
        "x-acs-date",
        "x-acs-security-token",
        "x-acs-signature-nonce",
        "x-acs-version",
    ];
    let headers = names
        .iter()
        .map(|&name| format!("{name}:{}\n", h[name]))
        .collect::<String>();
    let signed = names.join(";");
    let canonical = format!("POST\n/\n\n{headers}\n{signed}\n{digest}");
    let message = format!(
        "ACS3-HMAC-SHA256\n{}",
        hex::encode(Sha256::digest(canonical))
    );
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).unwrap();
    mac.update(message.as_bytes());
    let signature = hex::encode(mac.finalize().into_bytes());
    assert_eq!(
        h["authorization"],
        format!("ACS3-HMAC-SHA256 Credential={id},SignedHeaders={signed},Signature={signature}")
    );
    let fields = form(&req.body);
    assert_eq!(fields.len(), 2);
    assert_eq!(fields["Service"], service);
    serde_json::from_str(&fields["ServiceParameters"]).unwrap()
}
fn reply(text: &str, _: &str, _: &str) -> Reply {
    let code = match text {
        "business-permission" => 408,
        "quota" => 588,
        "business-timeout" => 581,
        _ => 200,
    };
    let data = match text {
        "risk" => {
            json!({"Labels":"sexual_content, future_label","Reason":r#"{"riskLevel":"high"}"#})
        }
        "low" => json!({"labels":"ad","reason":r#"{"riskLevel":"low"}"#}),
        "incomplete-reason" => json!({"Labels":"","Reason":r#"{"riskTips":"fixture"}"#}),
        "missing" => json!({}),
        "bad-reason" => {
            return Reply::json(
                json!({"Code":200,"Data":{"Labels":"","Reason":"invalid"},"RequestId":"req"}),
            );
        }
        "broken" => return raw(b"broken json".to_vec()),
        "oversized" => return raw(vec![b' '; 1024 * 1024 + 1]),
        _ => json!({"Labels":""}),
    };
    cloud_reply(
        text,
        json!({"Code":code,"Data":data,"RequestId":"job-reference"}),
    )
}
#[test]
fn text() {
    let driver = Driver {
        name: "aliyun",
        key: CURRENT[1].0,
        secret: CURRENT[1].1,
        rotated: ROTATED[1].1,
        private: CURRENT[1].1,
        original: "原文 ＋ / ~ 🙂",
        id: "job-reference",
        uri: "/",
        reply,
        verify: |req, text, _, _, secret| {
            assert_eq!(
                verify(
                    req,
                    "TextModeration",
                    "comment_detection",
                    secret == ROTATED[1].1
                ),
                json!({"content":text})
            );
        },
    };
    driver.exercise(20,|s|{
        let clean=driver.allowed();
        assert_eq!(s.request(driver.original,200),clean);
        assert_eq!(s.post(driver.original,"zh-hans","",200,true),clean);
        s.invalid("langage hors profil","fr","");
        assert_eq!(s.request(&"🙂".repeat(600),200),clean);
        s.invalid(&"🙂".repeat(601),"","");
        assert_eq!(s.request("risk",200),json!({"decision":"Block","request_id":"job-reference","labels":[
            {"category":"sexual","provider":"sexual_content"},{"category":"unknown","provider":"future_label"}]}));
        for name in ["low","incomplete-reason"]{assert_eq!(s.request(name,200)["decision"],"Review");}
        s.errors(&[("unauthorized",401,"Unauthorized"),("business-permission",401,"Unauthorized"),
            ("rate",429,"Throttled"),("quota",429,"Throttled"),("unavailable",502,"ServiceUnavailable"),
            ("redirect",400,"Rejected"),("broken",502,"Protocol"),("missing",502,"Protocol"),
            ("bad-reason",502,"Protocol"),("oversized",502,"Protocol"),("timeout",504,"Timeout"),
            ("business-timeout",504,"Timeout")]);
    });
}
