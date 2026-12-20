use super::*;
use crate::tencent::{CURRENT, PRIVATE};
const JOB: &str = "ims-image";
fn reply(mode: &str) -> Reply {
    let mut out = json!({"RequestId":JOB,"BizType":"images","Suggestion":"Pass","Label":"Normal","Score":0,"LabelResults":null});
    match mode {
        "unknown" => {
            out =
                json!({"Error":{"Code":"ResourceUnavailable.ImageDownloadError","Message":PRIVATE}})
        }
        "risk" => {
            out["LabelResults"] =
                json!([{"Label":"Terror","SubLabel":"Knife","Suggestion":"Review","Score":93}]);
            out["OcrResults"] = json!([{"Label":"Ad","SubLabel":"Promotion","Suggestion":"Block","Score":98,"Text":PRIVATE,
                "Details":[{"Text":PRIVATE,"Keywords":[PRIVATE]}]}]);
            out["ObjectResults"] =
                json!([{"Label":"Ad","SubLabel":"QR","Suggestion":"Review","Score":80}]);
            out["LibResults"] = json!([{"Label":"NewRisk","Suggestion":"Pass","Score":55}]);
        }
        "bad-score" => out["OcrResults"] = json!([{"Label":"Ad","Suggestion":"Block","Score":101}]),
        "wrong-policy" => out["BizType"] = json!("other"),
        "" => {}
        _ => panic!("未知测试场景 {mode}"),
    }
    Reply::json(json!({"Response":out}))
}
#[test]
fn private_versions_and_evidence() {
    let partial = json!({"decision":null,"combined":null,"request_id":JOB,"labels":[],"visual":"Partial","ocr":"Unavailable"});
    let driver = ImageDriver {
        name: "tencent-image",
        uri: "/",
        secrets: CURRENT.to_vec(),
        private: PRIVATE,
        files: [
            include_bytes!("../../../../moderation/fixtures/tencent0.png"),
            include_bytes!("../../../../moderation/fixtures/tencent1.png"),
        ],
        reply,
    };
    driver.exercise(&partial, 7, |s| {
        let [original, changed] = driver.files;
        assert_eq!(s.inline("", original, 200), partial);
        assert_eq!(s.version(1), partial);
        let (short, _) = s.supplier.exchange(&[], || {
            s.app.send_body(
                "POST",
                "/api/drivers/moderation/tencent-image",
                "application/json",
                [],
                "too short",
            )
        });
        assert_eq!(short.status(), 400);
        assert!(!short.body.contains(PRIVATE));
        assert!(
            serde_json::from_str::<Value>(&short.body).unwrap()["error"]
                .as_str()
                .unwrap()
                .starts_with("InvalidInput")
        );
        s.invalid();
        let [first, last] = s.images.versions.clone();
        let risk = s.post("risk", Some(&first), &[], 200);
        assert_eq!(risk["decision"], "Block");
        assert_eq!(risk["combined"], "Block");
        assert_eq!(risk["ocr"], "Partial");
        let labels = risk["labels"].as_array().unwrap();
        assert_eq!(labels.len(), 4);
        let evidence = labels
            .iter()
            .map(|v| {
                (
                    v["provider"].as_str().unwrap(),
                    v["confidence"]["value"].as_f64().unwrap(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            evidence,
            BTreeMap::from([
                ("Terror/Knife", 93.),
                ("Ad/Promotion", 98.),
                ("Ad/QR", 80.),
                ("NewRisk", 55.)
            ])
        );
        assert_eq!(
            s.inline("bad-score", changed, 502),
            json!({"error":"Protocol"})
        );
        assert_eq!(
            s.post("wrong-policy", Some(&last), &[], 502),
            json!({"error":"Protocol"})
        );
        assert_eq!(
            s.post("unknown", Some(UNKNOWN), &[], 502),
            json!({"error":"ServiceUnavailable"})
        );
    });
}
