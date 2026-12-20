use super::*;
const JOB: &str = "sightengine-image";
fn reply(mode: &str) -> Reply {
    let private = &VALUES["sightengine"]["PRIVATE"];
    let mut out = json!({"status":"success","request":{"id":JOB},"media":{"uri":private},
        "violence":{"prob":0.05},"nudity":{"sexual_activity":0.02},"text":{"detected_categories":[],"detections":{}}});
    match mode {
        "unknown" => {
            return Reply {
                code: 400,
                ..Reply::json(json!({"status":"failure","error":{"message":private}}))
            };
        }
        "frames" => {
            out.as_object_mut().unwrap().remove("text");
            out["data"] = json!({"frames":[
                {"violence":{"prob":0.81},"text":{"detected_categories":["email"],"detections":{"email":{"details":[{"match":private}]}}}},
                {"violence":{"prob":0.93},"text":{"detected_categories":["insult"],"detections":{"insult":{"details":[{"match":private}]}}}}
            ]});
        }
        "wrong-score" => out["violence"]["prob"] = json!(1.01),
        "no-models" => {
            for name in ["violence", "nudity", "text"] {
                out.as_object_mut().unwrap().remove(name);
            }
        }
        "" => {}
        _ => panic!("未知测试场景 {mode}"),
    }
    Reply::json(out)
}
#[test]
fn multipart_and_ocr() {
    let partial = json!({"decision":null,"combined":null,"request_id":JOB,"labels":[],"visual":"Partial","ocr":"Partial"});
    let driver = ImageDriver {
        name: "sightengine-image",
        uri: "/1.0/check.json",
        secrets: vec![(
            "FIXTURE_SIGHTENGINE_SECRET",
            VALUES["sightengine"]["SECRET"].as_str().unwrap(),
        )],
        private: VALUES["sightengine"]["PRIVATE"].as_str().unwrap(),
        files: [
            include_bytes!("../../../../moderation/fixtures/sightengine0.png"),
            include_bytes!("../../../../moderation/fixtures/sightengine1.png"),
        ],
        reply,
    };
    driver.exercise(&partial, 7, |s| {
        let [original, changed] = driver.files;
        assert_eq!(s.inline("", original, 200), partial);
        assert_eq!(s.version(1), partial);
        s.invalid();
        let result = s.inline("frames", ANIMATION, 200);
        assert_eq!(result["decision"], "Review");
        assert_eq!(result["combined"], "Review");
        assert_eq!(result["ocr"], "Partial");
        assert_eq!(result["visual"], "Partial");
        let labels = result["labels"].as_array().unwrap();
        let findings = labels
            .iter()
            .map(|l| (l["provider"].as_str().unwrap(), l))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            findings.keys().copied().collect::<Vec<_>>(),
            [
                "text-content-2.0/email",
                "text-content-2.0/insult",
                "violence/prob"
            ]
        );
        let confidence = &findings["violence/prob"]["confidence"];
        assert_eq!(confidence["value"], 0.93);
        assert_eq!(confidence["maximum"].as_f64(), Some(1.));
        assert_eq!(confidence.as_object().unwrap().len(), 2);
        assert_eq!(
            s.inline("wrong-score", changed, 502),
            json!({"error":"Protocol"})
        );
        let mut empty = partial.clone();
        empty["visual"] = json!("Unavailable");
        empty["ocr"] = json!("Unavailable");
        assert_eq!(s.inline("no-models", changed, 200), empty);
        s.missing();
    });
}
