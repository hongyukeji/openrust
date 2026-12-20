#[test]
fn formal_pail_filter_example() {
    let mut line = serde_json::json!({"message":"payment failed","datetime":"2026-11-24T01:02:03+00:00","level_name":"ERROR","context":{},"channel":"tutorial","level":400,"extra":{}});
    assert!(select(&line.to_string()).unwrap());
    line["message"] = "other".into();
    assert!(!select(&line.to_string()).unwrap());
    line["message"] = "payment failed".into();
    line["level_name"] = "CRITICAL".into();
    assert!(!select(&line.to_string()).unwrap());
    assert!(select("broken-json").is_err());
}
