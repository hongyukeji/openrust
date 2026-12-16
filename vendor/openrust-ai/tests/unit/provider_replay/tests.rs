use super::*;
use serde_json::json;

#[test]
fn provider_replay_omits_native_media_blocks() {
    let anthropic = json!([
        {"type":"thinking","thinking":"example","signature":"fixture"},
        {"type":"tool_use","id":"call","name":"lookup","input":{}},
        {"type":"image","source":{"type":"base64","data":"AA=="}}
    ]);
    let gemini = json!({"parts":[
        {"functionCall":{"name":"lookup","args":{}},"thoughtSignature":"fixture"},
        {"inlineData":{"mimeType":"image/png","data":"AA=="}}
    ]});
    for content in [&anthropic, &gemini] {
        assert!(ProviderReplay::capture(Some("scope"), "model", Some(content), true).is_none());
    }
}
