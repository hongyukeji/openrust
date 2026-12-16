use super::column_accessor;

#[test]
fn column_accessors_preserve_rust_names_and_reject_mixed_case() {
    for name in ["created_at", "r#type"] {
        let field = syn::parse_str(name).unwrap();
        assert_eq!(column_accessor(&field).unwrap(), name);
    }
    let field = syn::parse_quote!(createdAt);
    assert!(
        column_accessor(&field)
            .unwrap_err()
            .to_string()
            .contains("snake_case")
    );
}
