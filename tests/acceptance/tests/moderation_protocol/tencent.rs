//! 按供应商的请求规范独立校验 TC3 签名、临时凭据和实际发送的 JSON。
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};

pub(super) const PRIVATE: &str = "fixture-keyword-must-stay-private";
pub(super) const CURRENT: [(&str, &str); 3] = [
    ("FIXTURE_TENCENT_ID", "fixture-tencent-id"),
    ("FIXTURE_TENCENT_SECRET", "fixture-tencent-secret"),
    ("FIXTURE_TENCENT_TOKEN", "fixture-tencent-token"),
];
pub(super) const ROTATED: [(&str, &str); 3] = [
    ("FIXTURE_TENCENT_ID", "rotated-tencent-id"),
    ("FIXTURE_TENCENT_SECRET", "rotated-tencent-secret"),
    ("FIXTURE_TENCENT_TOKEN", "rotated-tencent-token"),
];
fn sign(key: &[u8], value: &str) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).unwrap();
    mac.update(value.as_bytes());
    mac.finalize().into_bytes().to_vec()
}
pub(super) fn verify(req: &Request, action: &str, service: &str, rotated: bool) -> Value {
    assert_eq!(req.method, "POST");
    assert_eq!(req.uri, "/");
    let [(_, id), (_, secret), (_, token)] = if rotated { ROTATED } else { CURRENT };
    let headers = &req.headers;
    let mime = "application/json; charset=utf-8";
    assert_eq!(headers["content-type"], mime);
    assert_eq!(headers["x-tc-action"], action);
    assert_eq!(
        headers["x-tc-version"],
        if service == "vm" {
            "2021-09-22"
        } else {
            "2020-12-29"
        }
    );
    assert_eq!(headers["x-tc-region"], "ap-guangzhou");
    assert_eq!(headers["x-tc-token"], token);
    let timestamp = headers["x-tc-timestamp"].parse::<i64>().unwrap();
    let day = time::OffsetDateTime::from_unix_timestamp(timestamp)
        .unwrap()
        .date()
        .to_string();
    let scope = format!("{day}/{service}/tc3_request");
    let canonical = format!(
        "POST\n/\n\ncontent-type:{mime}\nhost:{}\n\ncontent-type;host\n{}",
        headers["host"],
        hex::encode(Sha256::digest(&req.body))
    );
    let message = format!(
        "TC3-HMAC-SHA256\n{timestamp}\n{scope}\n{}",
        hex::encode(Sha256::digest(canonical))
    );
    let date_key = sign(format!("TC3{secret}").as_bytes(), &day);
    let key = sign(&sign(&date_key, service), "tc3_request");
    let signature = hex::encode(sign(&key, &message));
    assert_eq!(
        headers["authorization"],
        format!(
            "TC3-HMAC-SHA256 Credential={id}/{scope}, SignedHeaders=content-type;host, Signature={signature}"
        )
    );
    serde_json::from_slice(&req.body).unwrap()
}

pub(super) fn image(req: &Request, body: &[u8], remote: bool) -> Option<String> {
    let params = verify(req, "ImageModeration", "ims", false);
    assert_eq!(params.as_object().unwrap().len(), 3);
    assert_eq!(params["Type"], "IMAGE");
    assert_eq!(params["BizType"], "images");
    if remote {
        return Some(params["FileUrl"].as_str().unwrap().to_owned());
    }
    assert_eq!(
        STANDARD
            .decode(params["FileContent"].as_str().unwrap())
            .unwrap(),
        body
    );
    None
}

fn text_reply(text: &str, _: &str, _: &str) -> Reply {
    let mut data = json!({"RequestId":"tms-reference","BizType":"comments","Label":"Normal","Suggestion":"Pass",
        "SubLabel":"","Score":0,"DetailResults":null});
    match text {
        "detail" => {
            data["DetailResults"] = json!([
                {"Label":"Ad","Suggestion":"Pass","Score":0},
                {"Label":"Illegal","SubLabel":"Drug","Suggestion":"Block","Score":87,"Keywords":[PRIVATE]}
            ])
        }
        "unknown-label" => {
            data["Label"] = json!("NewRisk");
            data["Score"] = json!(12);
        }
        "bad-score" => data["Score"] = json!(101),
        "wrong-policy" => data["BizType"] = json!("other"),
        "missing" => {
            data.as_object_mut().unwrap().remove("Suggestion");
        }
        "unknown-verdict" => data["Suggestion"] = json!("FutureVerdict"),
        "auth-error" | "limit-error" => {
            data = json!({"Error":{"Code":if text=="auth-error"{"AuthFailure.SignatureFailure"}else{"RequestLimitExceeded"},"Message":PRIVATE}})
        }
        "bad-json" => return raw(b"invalid".to_vec()),
        _ => {}
    }
    cloud_reply(text, json!({"Response":data}))
}

#[test]
fn text() {
    let driver = Driver {
        name: "tencent",
        key: CURRENT[1].0,
        secret: CURRENT[1].1,
        rotated: ROTATED[1].1,
        private: PRIVATE,
        original: "原文、ASCII + / 🌍",
        id: "tms-reference",
        uri: "/",
        reply: text_reply,
        verify: |req, text, language, _, secret| {
            let params = verify(req, "TextModeration", "tms", secret == ROTATED[1].1);
            let mut expected =
                json!({"Type":"TEXT","BizType":"comments","Content":STANDARD.encode(text)});
            if !language.is_empty() {
                expected["SourceLanguage"] = json!(language.split('-').next().unwrap());
            }
            assert_eq!(params, expected);
        },
    };
    driver.exercise(19,|s|{
        let clean=driver.allowed();
        assert_eq!(s.post(driver.original,"zh-Hant","",200,true),clean);
        s.invalid("English","en","");
        assert_eq!(s.post("English","en-US","tencent-english",200,true),clean);
        s.invalid("français","fr","");
        assert_eq!(s.request(&"🙂".repeat(10000),200),clean);
        s.invalid(&"🙂".repeat(10001),"","");
        assert_eq!(s.request("detail",200),json!({"decision":"Block","request_id":"tms-reference","labels":[
            {"category":"contraband","provider":"Illegal/Drug","confidence":{"value":87,"maximum":100}}
        ]}));
        assert_eq!(s.request("unknown-label",200)["decision"],"Review");
        s.errors(&[("unauthorized",401,"Unauthorized"),("auth-error",401,"Unauthorized"),
            ("rate",429,"Throttled"),("limit-error",429,"Throttled"),("unavailable",502,"ServiceUnavailable"),
            ("redirect",400,"Rejected"),("bad-json",502,"Protocol"),("missing",502,"Protocol"),("bad-score",502,"Protocol"),
            ("wrong-policy",502,"Protocol"),("unknown-verdict",502,"Protocol"),("timeout",504,"Timeout")]);
    });
}
