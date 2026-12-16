use super::*;

#[test]
fn invalid_rows_have_actionable_errors() {
    for (input, message) in [
        ("enum Record { One }", "requires a named-field struct"),
        ("struct Record(i64);", "requires a named-field struct"),
        ("struct Record;", "requires a named-field struct"),
        (
            "#[db(rename = \"records\")] struct Record { id: i64 }",
            "doesn't support container `#[db]` attributes",
        ),
        (
            "struct Record { #[db(default)] id: i64 }",
            "supports `#[db(rename",
        ),
        (
            "struct Record { #[db(rename = \"a\", rename = \"b\")] id: i64 }",
            "duplicate `FromRow` `rename`",
        ),
        (
            "struct Record { #[db] id: i64 }",
            "expected attribute arguments",
        ),
        (
            "struct Record { #[db(rename = 1)] id: i64 }",
            "expected string literal",
        ),
        (
            "struct Record { #[db(json, json)] value: String }",
            "duplicate `FromRow` `json`",
        ),
        (
            "struct Record { #[db(json)] #[db(json)] value: String }",
            "duplicate `FromRow` `json`",
        ),
        (
            "struct Record { #[db(json = true)] value: String }",
            "expected `,`",
        ),
    ] {
        let error = expand(syn::parse_str(input).unwrap())
            .unwrap_err()
            .to_string();
        assert!(error.contains(message), "{input}: {error}");
    }
}
