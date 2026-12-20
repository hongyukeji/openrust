use super::*;
const TOKEN: &str = "hive-ocr-isolated-token";
const PRIVATE: &str = "ocr-source-must-stay-private";
const JOB: &str = "hive-ocr-task";
fn reply(mode: &str) -> Reply {
    let mut model = json!({
        "input":{"model_type":"OCR_MODERATION","id":JOB,"project_id":48174,
            "media":{"type":"PHOTO","num_frames":1,"duration":0,"uri":PRIVATE}},
        "output":[{"time":0,"frame_results":[{"block_text":PRIVATE,
            "classes":[{"class":"spam","score":0},{"class":"hate","score":0}]}]}]
    });
    match mode {
        "animated" => {
            model["input"]["media"] =
                json!({"type":"GIF","num_frames":2,"duration":0.18,"uri":PRIVATE});
            model["output"][0]["frame_results"][0]["classes"][1]["score"] = json!(2);
            model["output"].as_array_mut().unwrap().push(json!({"time":0.06,"frame_results":[{
                "block_text":PRIVATE,"classes":[{"class":"spam","score":0},{"class":"hate","score":3}],
                "pii_entities":[{"value":format!("{PRIVATE}@example.invalid")}],
                "text_filters":[{"value":PRIVATE}],"custom_classes":[{"class":PRIVATE,"value":PRIVATE}],
                "bounding_poly":[{"classes":[{"class":PRIVATE,"score":1}]}]
            }]}));
        }
        "unsupported" | "bad-score" => {
            model["output"][0]["frame_results"][0]["classes"][0]["score"] =
                json!(if mode == "unsupported" { -1 } else { 4 })
        }
        "still-no-text" => model["output"][0]["frame_results"] = json!([]),
        "unproven" => {
            model["input"]["media"]
                .as_object_mut()
                .unwrap()
                .remove("num_frames");
        }
        "empty-output" => model["output"] = json!([]),
        "malformed" => {
            model["output"][0]
                .as_object_mut()
                .unwrap()
                .remove("frame_results");
        }
        "wrong-model" => model["input"]["model_type"] = json!("BOUNDING_BOX"),
        "" => {}
        _ => panic!("未知测试场景 {mode}"),
    }
    Reply::json(
        json!({"id":JOB,"code":200,"project_id":48174,"status":[{"status":{"code":"0"},"response":model}]}),
    )
}
#[test]
fn privacy_and_coverage() {
    let allow = json!({"decision":"Allow","combined":null,"request_id":JOB,"labels":[],"visual":"Unavailable","ocr":"Complete"});
    let mut partial = allow.clone();
    partial["decision"] = Value::Null;
    partial["ocr"] = json!("Partial");
    let driver = ImageDriver {
        name: "hive-ocr",
        uri: "/api/v2/task/sync",
        secrets: vec![("FIXTURE_HIVE_OCR_TOKEN", TOKEN)],
        private: PRIVATE,
        files: [
            include_bytes!("../../../../moderation/fixtures/ocr0.png"),
            include_bytes!("../../../../moderation/fixtures/ocr1.png"),
        ],
        reply,
    };
    driver.exercise(&allow, 10, |s| {
        assert_eq!(s.version(1), allow);
        let risk = s.inline("animated", ANIMATION, 200);
        assert_eq!(risk["decision"], "Review");
        assert_eq!(risk["ocr"], "Partial");
        let labels = risk["labels"].as_array().unwrap();
        let mut names = labels
            .iter()
            .map(|label| label["provider"].as_str().unwrap())
            .collect::<Vec<_>>();
        names.sort_unstable();
        assert_eq!(
            names,
            ["custom_classes", "hate", "pii_entities", "text_filters"]
        );
        assert_eq!(
            labels
                .iter()
                .filter_map(|l| l.get("confidence").map(|c| c["value"].as_f64().unwrap()))
                .collect::<Vec<_>>(),
            [3.0]
        );
        let body = driver.files[0];
        for mode in ["unsupported", "unproven"] {
            assert_eq!(s.inline(mode, body, 200), partial);
        }
        assert_eq!(s.inline("still-no-text", body, 200), allow);
        partial["ocr"] = json!("Unavailable");
        assert_eq!(s.inline("empty-output", body, 200), partial);
        for mode in ["malformed", "wrong-model", "bad-score"] {
            assert_eq!(s.inline(mode, body, 502), json!({"error":"Protocol"}));
        }
    });
}
