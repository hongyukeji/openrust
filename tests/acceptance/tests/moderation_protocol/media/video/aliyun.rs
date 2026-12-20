use super::*;
use crate::aliyun::{CURRENT, verify};
const PRIVATE: &str = "private-ocr-or-transcript-marker";
pub(super) const TASK: &str = "clip-fixture";
fn envelope(code: Value, data: Value) -> Reply {
    Reply::json(
        json!({"Code":code,"Data":data,"RequestId":"aliyun-video-reference","Message":PRIVATE}),
    )
}
fn submit(req: &Request, mode: &str) -> (String, Option<String>, Reply) {
    submit_with_callback(req, mode, None)
}
pub(super) fn submit_with_callback(
    req: &Request,
    mode: &str,
    callback: Option<(&str, &str)>,
) -> (String, Option<String>, Reply) {
    let mut params = verify(req, "VideoModeration", "videoDetection", false);
    if let Some((url, seed)) = callback {
        let values = params.as_object_mut().unwrap();
        assert_eq!(values.remove("callback"), Some(json!(url)));
        assert_eq!(values.remove("seed"), Some(json!(seed)));
        assert_eq!(values.remove("cryptType"), Some(json!("SHA256")));
    }

    assert_eq!(params.as_object().unwrap().len(), 1);
    let code = match mode {
        "accepted" | "lost-response" | "unknown" => 200,
        "nearline" => 288,
        "quota" => 480,
        _ => panic!("未识别的场景"),
    };
    let mut reply = envelope(
        json!(code),
        if mode == "unknown" {
            json!({})
        } else {
            json!({"TaskId":TASK})
        },
    );
    if mode == "lost-response" {
        reply.delay = Duration::from_millis(800);
    }
    (params["url"].as_str().unwrap().into(), None, reply)
}
pub(super) fn query(task: &str, _: &str, cancel: bool) -> Reply {
    assert!(!cancel);
    let code = match task {
        "pending" => json!("288"),
        "running" => json!(280),
        "expired" => json!(409),
        "failed" => json!(407),
        "quota" => json!(403),
        "unauthorized" => json!(408),
        "server-failure" => json!(500),
        _ => json!(200),
    };
    let mut result = json!({"TaskId":task});
    if code == 200 || code == 280 {
        result["RiskLevel"] = json!("none");
        result["FrameResult"] =
            json!({"FrameNum":2,"FrameSummarys":[],"Frames":[],"RiskLevel":"none"});
        match task {
            TASK => {
                result["FrameResult"] = json!({"FrameNum":2,"RiskLevel":"medium",
                    "FrameSummarys":[{"Label":"violent_explosion"},{"Label":"logo_brand_lib"}],
                    "Frames":[{"Offset":1.125,"RiskLevel":"medium","TempUrl":PRIVATE,
                    "Results":[{"Service":"baselineCheck","TextInImage":{"OcrDatas":[PRIVATE]},
                    "Result":[{"Label":"violent_explosion","Confidence":88.25}]}]}]});
                result["AudioResult"] = json!({"RiskLevel":"medium","SliceDetails":[
                    {"StartTime":0.125,"EndTime":0.75,"Labels":"sexual_content","RiskLevel":"high",
                        "Text":PRIVATE,"Url":PRIVATE,"Extend":PRIVATE}]});
            }
            "wrong-task" => result["TaskId"] = json!("foreign-task"),
            "missing-risk" => {
                result.as_object_mut().unwrap().remove("RiskLevel");
            }
            "reversed-time" => {
                result["AudioResult"] =
                    json!({"SliceDetails":[{"StartTime":2,"EndTime":1,"Labels":"sexual_content"}]})
            }
            "manual-review" => result["ManualTaskId"] = json!("manual-work-remains"),
            _ => {}
        }
    }
    if matches!(task, "pending" | "expired" | "failed") {
        result = Value::Null;
    }
    envelope(code, result)
}
pub(super) fn evidence(items: &BTreeMap<&str, &Value>) {
    let visual = items["violent_explosion"];
    assert_eq!(visual["span_ms"], json!([1125, 1125]));
    assert_eq!(visual["modality"], "Visual");
    assert_eq!(visual["confidence"], json!({"value":88.25,"maximum":100}));
    let speech = items["sexual_content"];
    assert_eq!(speech["span_ms"], json!([125, 750]));
    assert_eq!(speech["modality"], "Speech");
    assert!(items["logo_brand_lib"].get("span_ms").is_none());
}
#[test]
fn streaming_states_and_queue() {
    Provider {
        name: "aliyun-video",
        task: TASK,
        private: PRIVATE,
        credentials: CURRENT,
        colors: ["blue", "red"],
        invalid: &[
            ("MODERATION_FIXTURE_VIDEO_SERVICE", "liveStreamDetection"),
            ("MODERATION_FIXTURE_VIDEO_REGION", "cn-shenzhen"),
        ],
        override_after_cache: (
            "MODERATION_FIXTURE_VIDEO_SERVICE",
            "unsupported-after-config-cache",
        ),
        submit,
        query,
        check: |req, task, _| {
            assert_eq!(
                verify(req, "VideoModerationResult", "videoDetection", false),
                json!({"taskId":task})
            )
        },
    }
    .exercise(|s| {
        assert_eq!(
            s.submit(0, "quota", 429, None),
            json!({"error":"Throttled"})
        );
        for mode in ["lost-response", "unknown"] {
            assert_eq!(
                s.submit(0, mode, 502, None),
                json!({"error":"SubmissionUnknown"})
            );
        }
        s.cases(
            &[
                ("pending", "Pending"),
                ("running", "Running"),
                ("expired", "Expired"),
                ("failed", "Failed"),
            ],
            &[
                ("quota", 429, "Throttled"),
                ("unauthorized", 401, "Unauthorized"),
                ("server-failure", 502, "ServiceUnavailable"),
                ("wrong-task", 502, "Protocol"),
                ("missing-risk", 502, "Protocol"),
                ("reversed-time", 502, "Protocol"),
            ],
        );
        let clean = s.query("silent", 200);
        assert_eq!(
            clean["assessment"]["coverage"],
            json!({"Visual":"Partial","Speech":"Unavailable","Ocr":"Unavailable"})
        );
        assert_eq!(clean["assessment"].get("decision"), Some(&Value::Null));
        assert_eq!(
            s.query("manual-review", 200)["assessment"]["decision"],
            "Review"
        );
    });
}
