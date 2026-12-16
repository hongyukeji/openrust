use super::*;

#[test]
fn rejects_invalid_workflow_declarations() {
    for (options, implementation, expected) in [
        ("", "impl Example {}", "需要 async handle"),
        (
            "",
            "impl Example { async fn handle(&self, run: &Run) {} }",
            "消费 self",
        ),
        (
            "",
            "impl Example { async fn handle(self, id: u32) {} }",
            "仅支持 &Run",
        ),
        ("", "impl Example { async fn handle(self) {} }", "需要 &Run"),
        (
            "",
            "impl Example { async fn handle(self, a: &Run, b: &Run) {} }",
            "只能接收一个 &Run",
        ),
        ("", "impl Trait for Example {}", "固有 impl"),
        ("tries = 3", "impl Example {}", "仅支持 name 和 queue"),
        (
            "name = \"a\", name = \"b\"",
            "impl Example {}",
            "重复的工作流选项",
        ),
    ] {
        let error = expand(
            options.parse().unwrap(),
            syn::parse_str(implementation).unwrap(),
        )
        .unwrap_err();
        assert!(error.to_string().contains(expected), "{error}");
    }
}
