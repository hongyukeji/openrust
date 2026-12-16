use super::{is_text_input, json};

#[test]
fn realtime_text_input_excludes_audio_and_tool_results() {
    let item = |kind, content| json!({"type":"conversation.item.create","item":{"type":kind,"content":content}});
    assert!(is_text_input(&item(
        "message",
        json!([{"type":"input_text","text":"你好"}]),
    )));
    for kind in ["input_audio", "audio"] {
        assert!(!is_text_input(&item(
            "message",
            json!([{"type":"input_text","text":"你好"},{"type":kind}]),
        )));
    }
    assert!(!is_text_input(&item("function_call_output", json!(null))));
    assert!(!is_text_input(&json!({"type":"response.create"})));
    assert!(!is_text_input(&json!({"type":"conversation.item.create"})));
}
