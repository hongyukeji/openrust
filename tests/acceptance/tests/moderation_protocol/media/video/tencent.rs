use super::*;
use crate::tencent::{CURRENT, PRIVATE, verify};
pub(super) const TASK: &str = "vm-review-result";
const BIZ: &str = "video_profile";
fn response(value: Value) -> Reply {
    Reply::json(json!({"Response":value}))
}
fn submit(req: &Request, mode: &str) -> (String, Option<String>, Reply) {
    submit_with_callback(req, mode, None)
}
pub(super) fn submit_with_callback(
    req: &Request,
    mode: &str,
    callback: Option<(&str, &str)>,
) -> (String, Option<String>, Reply) {
    let mut body = verify(req, "CreateVideoModerationTask", "vm", false);
    if let Some((url, seed)) = callback {
        let values = body.as_object_mut().unwrap();
        assert_eq!(values.remove("CallbackUrl"), Some(json!(url)));
        assert_eq!(values.remove("Seed"), Some(json!(seed)));
    }

    let task = &body["Tasks"][0];
    let id = task["DataId"].as_str().unwrap();
    let reference = uuid::Uuid::parse_str(id).unwrap();
    assert_eq!(reference.get_version_num(), 4);
    assert_eq!(reference.get_variant(), uuid::Variant::RFC4122);
    let url = task["Input"]["Url"].as_str().unwrap();
    assert_eq!(
        body,
        json!({"BizType":BIZ,"Type":"VIDEO","Tasks":[{"DataId":id,"Input":{"Type":"URL","Url":url}}]})
    );
    let mut result = json!({"DataId":id,"TaskId":TASK,"Code":"OK","Message":PRIVATE});
    match mode {
        "wrong-reference" => result["DataId"] = json!("different"),
        "quota" => result["Code"] = json!("LimitExceeded"),
        "missing-id" => {
            result.as_object_mut().unwrap().remove("TaskId");
        }
        "accepted" => {}
        _ => panic!("未识别的提交场景"),
    }
    (
        url.into(),
        Some(id.into()),
        response(json!({"Results":[result],"RequestId":"vm-submit"})),
    )
}

pub(super) fn query(task: &str, origin: &str, cancelled: bool) -> Reply {
    let status = match task {
        "pending" if cancelled => "CANCELLED",
        "pending" | "pending-race" | "foreigner" => "PENDING",
        "running" => "RUNNING",
        "cancelled" => "CANCELLED",
        "failed" => "ERROR",
        "unknown-state" => "FUTURE",
        _ => "FINISH",
    };
    let mut data = json!({"TaskId":task,"Type":"VIDEO","BizType":BIZ,"Status":status,"RequestId":"vm-details","Suggestion":"Pass","Label":"Normal","Labels":null});
    match task {
        TASK => {
            data["ImageSegments"] = json!([{"OffsetTime":"1.125","Result":{
                "Label":"Terror","SubLabel":"Knife","Suggestion":"Review","Score":88,"Url":PRIVATE,
                "Results":[{"Label":"Ad","SubLabel":"Promotion","Suggestion":"Review","Score":95,"HitType":"text_rule","Text":PRIVATE,
                    "Details":[{"Label":"Ad","SubLabel":"Qr","Suggestion":"Review","Score":98,"Text":PRIVATE,"OcrHitInfos":[{"Keyword":PRIVATE}]}]}]
            }}]);
            data["AudioSegments"] = json!([{"OffsetTime":"0.1","Result":{
                "Label":"Abuse","SubLabel":"Insult","Score":93,"Suggestion":"Block","Duration":"700","Text":PRIVATE,"Url":PRIVATE,
                "TextResults":[{"Label":"Ad","Score":89,"Suggestion":"Review"}],
                "MoanResults":[{"Label":"Moan","Score":92,"Suggestion":"Review","StartTime":25,"EndTime":500}]
            }}]);
            data["SegmentCosUrlList"] = json!({"ImageAllUrl":format!("{origin}/should-not-fetch")});
        }
        "foreigner" => data["BizType"] = json!("another_profile"),
        "live" => data["Type"] = json!("LIVE_VIDEO"),
        "wrong-id" => data["TaskId"] = json!("another-task"),
        "bad-time" => {
            data["ImageSegments"] =
                json!([{"OffsetTime":"-1","Result":{"Label":"Normal","Suggestion":"Pass"}}])
        }
        "quota" => data = json!({"Error":{"Code":"RequestLimitExceeded","Message":PRIVATE}}),
        _ => {}
    }
    response(data)
}

pub(super) fn check(req: &Request, task: &str, cancel: bool) {
    assert_eq!(
        verify(req, "DescribeTaskDetail", "vm", false),
        json!({"TaskId":task,"ShowAllSegments":!cancel})
    );
}

fn cancel(s: &Video<'_>, task: &str, already: bool, status: u16) -> Value {
    let mut replies = vec![query(task, &s.service.url(), already)];
    match task {
        "pending" if !already => replies.push(response(json!({"RequestId":"vm-cancel"}))),
        "pending-race" => replies.push(response(
            json!({"Error":{"Code":"FailedOperation.TaskHasBeenRunning","Message":PRIVATE}}),
        )),
        _ => {}
    }
    let (out, calls) = s.service.exchange(&replies, || {
        s.post(
            &[("X-Fixture-Task", task), ("X-Fixture-Cancel", "1")],
            status,
        )
    });
    check(&calls[0], task, true);
    if let Some(req) = calls.get(1) {
        assert_eq!(
            verify(req, "CancelTask", "vm", false),
            json!({"TaskId":task})
        );
    }
    out
}
pub(super) fn evidence(items: &BTreeMap<&str, &Value>) {
    assert_eq!(items["Terror/Knife"]["span_ms"], json!([1125, 1125]));
    assert_eq!(items["Ad/Promotion"]["modality"], "Ocr");
    assert_eq!(
        items["Ad/Qr"]["confidence"],
        json!({"value":98,"maximum":100})
    );
    assert_eq!(items["Abuse/Insult"]["span_ms"], json!([100, 800]));
    assert_eq!(items["Moan"]["span_ms"], json!([125, 600]));
}
#[test]
fn submissions_cancellation_and_worker() {
    Provider {
        name: "tencent-video",
        task: TASK,
        private: PRIVATE,
        credentials: CURRENT,
        colors: ["green", "yellow"],
        invalid: &[("MODERATION_FIXTURE_TENCENT_BIZ", "bad-namespace")],
        override_after_cache: ("MODERATION_FIXTURE_TENCENT_BIZ", "ignored_after_cache"),
        submit,
        query,
        check,
    }
    .exercise(|s| {
        assert_eq!(
            s.submit(1, "quota", 429, None),
            json!({"error":"Throttled"})
        );
        for mode in ["wrong-reference", "missing-id"] {
            assert_eq!(
                s.submit(1, mode, 502, None),
                json!({"error":"SubmissionUnknown"})
            );
        }
        s.cases(
            &[
                ("pending", "Pending"),
                ("running", "Running"),
                ("cancelled", "Cancelled"),
                ("failed", "Failed"),
            ],
            &[
                ("foreigner", 502, "Protocol"),
                ("live", 502, "Protocol"),
                ("wrong-id", 502, "Protocol"),
                ("unknown-state", 502, "Protocol"),
                ("bad-time", 502, "Protocol"),
                ("quota", 429, "Throttled"),
            ],
        );
        assert_eq!(
            s.query("clean", 200)["assessment"].get("decision"),
            Some(&Value::Null)
        );
        for (task, status, error) in [
            ("running", 400, "Rejected"),
            ("foreigner", 502, "Protocol"),
            ("pending-race", 400, "Rejected"),
        ] {
            assert_eq!(cancel(s, task, false, status), json!({"error":error}));
        }
        for already in [false, true] {
            assert_eq!(
                cancel(s, "pending", already, 200),
                json!({"cancelled":true})
            );
        }
        let (out, calls) = s
            .service
            .exchange(&[query("pending", &s.service.url(), true)], || {
                s.post(&[("X-Fixture-Task", "pending")], 200)
            });
        check(&calls[0], "pending", false);
        assert_eq!(out, json!({"status":"Cancelled"}));
    });
}
