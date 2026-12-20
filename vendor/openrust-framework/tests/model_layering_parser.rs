#[path = "model_layering_parser/syntax.rs"]
mod syntax;
use serde_json::json;
use syntax::analyze;

#[test]
fn comments_and_quoted_chars() {
    assert_eq!(
        analyze(
            "let quote = '\"'; /* 外层 /* 内层 */ 注释 */ Db::connection(None);",
            false
        )
        .unwrap()["code_tokens"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| **v == "Db")
            .count(),
        1
    );
}

#[test]
fn syntax_and_hidden_scope_use_rust_ast() {
    let source = r#"struct User; impl Model for User { fn metadata() -> &'static ModelMetadata {
        static OTHER: ModelMetadata = ModelMetadata::new("other").hidden(&["unused"]);
        static METADATA: ModelMetadata = ModelMetadata::new("users").hidden(&["password", "two_factor_secret", "two_factor_recovery_codes"]);
        &METADATA
    }}"#;
    let value = analyze(source, true).unwrap();
    assert_eq!(
        value["hidden"],
        json!(["password", "two_factor_secret", "two_factor_recovery_codes"])
    );
    let normalized = value["normalized"].as_array().unwrap();
    assert!(!normalized.contains(&json!("\"two_factor_secret\"")));
    assert!(normalized.contains(&json!("\"unused\"")));
    let wrong = source.replace(".hidden(&[\"password\",", ".fillable(&[\"password\",");
    assert_eq!(analyze(&wrong, true).unwrap()["hidden_found"], false);
    let overridden = source.replace("&METADATA", "&OTHER");
    assert_eq!(
        analyze(&overridden, true).unwrap()["hidden"],
        json!(["unused"])
    );
}
