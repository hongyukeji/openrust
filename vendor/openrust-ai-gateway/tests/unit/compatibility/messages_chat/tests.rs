use serde_json::json;

use super::StreamState;

#[test]
fn anthropic_tool_blocks_close_in_order_when_chat_arguments_interleave() {
    let mut state = StreamState::new("public".into(), true);
    let (first, _) = state.convert(&json!({"choices":[{"delta":{"tool_calls":[
        {"index":0,"id":"call_one","type":"function","function":{"name":"lookup","arguments":"{\"sku\":"}},
        {"index":1,"id":"call_two","type":"function","function":{"name":"lookup","arguments":"{\"sku\":"}}
    ]}}]})).unwrap();
    let first = first.concat();
    assert!(first.contains("call_one") && !first.contains("call_two"));
    let (second, _) = state
        .convert(&json!({"choices":[{"delta":{"tool_calls":[
        {"index":1,"function":{"arguments":"2}"}},
        {"index":0,"function":{"arguments":"1}"}}
    ]},"finish_reason":"tool_calls"}]}))
        .unwrap();
    assert_eq!(second.len(), 1);
    assert!(second.concat().contains("1}"));
    state
        .convert(&json!({"choices":[],"usage":{"prompt_tokens":5,"completion_tokens":2}}))
        .unwrap();
    let (last, terminal) = state.finish().unwrap();
    assert!(terminal);
    let last = last.concat();
    let closed = last.find("event: content_block_stop").unwrap();
    let opened = last.find("call_two").unwrap();
    assert!(closed < opened);
    assert!(last.contains("\"partial_json\":\"2}\""));
    assert!(last.contains("\"stop_reason\":\"tool_use\""));
    assert!(last.contains("event: message_stop"));
}
