use super::expand;

fn error(input: &str) -> String {
    expand(syn::parse_str(input).unwrap())
        .unwrap_err()
        .to_string()
}

#[test]
fn rejects_generic_and_non_struct_inputs() {
    assert!(error("struct Job<T> { value: T }").contains("can't be generic"));
    assert!(error("enum Job { A }").contains("only for structs"));
}

#[test]
fn rejects_unsupported_serde_attributes() {
    for (input, expected) in [
        (
            "struct Job { #[serde(skip)] note: String }",
            "#[serde(skip)]",
        ),
        (
            "struct Job { #[serde(default, with = \"x\")] note: String }",
            "#[serde(with)]",
        ),
        (
            "struct Job { #[serde(flatten)] note: String }",
            "#[serde(flatten)]",
        ),
        (
            "#[serde(rename_all = \"camelCase\")] struct Job { note: String }",
            "on the struct",
        ),
        (
            "struct Job { #[serde(default, default)] note: String }",
            "given twice",
        ),
        (
            "struct Job { #[serde(rename = \"one\", rename = \"two\")] note: String }",
            "given twice",
        ),
        (
            "struct Job(#[serde(default)] String);",
            "only on named fields",
        ),
    ] {
        let actual = error(input);
        assert!(actual.contains(expected), "{input}: {actual}");
    }
}
