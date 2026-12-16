use serde_json::json;

use super::*;

#[test]
fn escapes_html_in_json() {
    let json = html_safe_json(&json!({ "html": "</script><b>&" }));

    assert!(!json.contains("</script>"));
    assert_eq!(
        serde_json::from_str::<Value>(&json).unwrap(),
        json!({ "html": "</script><b>&" })
    );
}

#[test]
fn wraps_unsafe_integers() {
    let value = encode_big_integers(json!({ "id": u64::MAX, "small": 1, "negative": i64::MIN }));

    assert_eq!(value["id"], json!({ "$bigint": "18446744073709551615" }));
    assert_eq!(value["small"], 1);
    assert_eq!(value["negative"], json!({ "$bigint": "-9223372036854775808" }));
    assert_eq!(
        decode_big_integers(value),
        json!({ "id": u64::MAX, "small": 1, "negative": i64::MIN })
    );
}
