#[test]
fn rejects_invalid_queue_middleware() {
    for (input, expected) in [
        ("fn check(next: Next) -> Result<()> {}", "安全异步"),
        ("async fn check<T>(next: Next) -> Result<()> {}", "无泛型"),
        ("async fn check(attempt: &Attempt) -> Result<()> {}", "Next"),
        ("async fn check(next: Next) {}", "必须返回"),
        (
            "async fn check(id: i64, next: Next) -> Result<()> {}",
            "Next 后",
        ),
        (
            "async fn check(a: &Attempt, b: &Attempt, next: Next) -> Result<()> {}",
            "只能接收一个",
        ),
        (
            "async fn check(next: Next, key: &str) -> Result<()> {}",
            "所有权",
        ),
    ] {
        let result = super::expand(syn::parse_str(input).unwrap()).unwrap_err();
        assert!(result.to_string().contains(expected), "{input}: {result}");
    }
}
