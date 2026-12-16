use super::*;

#[test]
fn incomplete_tool_history_replays_only_answered_calls_before_final_text() {
    let steps = json!([{
        "tool_calls":[
            {"id":"answered","name":"lookup","arguments":{"key":"a"}},
            {"id":"missing","name":"lookup","arguments":{"key":"b"}}
        ],
        "tool_results":[{"id":"answered","name":"lookup","result":"lookup failed","failed":true}]
    }]);
    let result = replay_steps(
        Message::assistant("Use another key"),
        &steps.to_string(),
        false,
    )
    .unwrap();
    assert_eq!(result.len(), 3);
    assert_eq!(result[0].tool_calls[0].id, "answered");
    assert_eq!(result[0].tool_calls.len(), 1);
    assert_eq!(result[1].role, MessageRole::ToolResult);
    assert!(result[1].tool_results[0].failed);
    assert_eq!(result[2], Message::assistant("Use another key"));
}
