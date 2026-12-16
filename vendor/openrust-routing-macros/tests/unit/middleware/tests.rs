use super::expand;

#[test]
fn middleware_rejects_incompatible_signatures() {
    for (input, message) in [
        (
            "fn guard(request: &mut Request, next: Next<'_>) -> Response {}",
            "安全异步函数",
        ),
        (
            "async fn guard(next: Next<'_>, request: &mut Request) -> Response {}",
            "连续的 &mut Request 与 Next",
        ),
        (
            "async fn guard(request: &mut Request, next: Next<'_>) {}",
            "必须返回 Response",
        ),
        (
            "async fn _1guard(request: &mut Request, next: Next<'_>) -> Response {}",
            "有效的中间件类型名",
        ),
    ] {
        let function = syn::parse_str(input).unwrap();
        assert!(expand(function).unwrap_err().to_string().contains(message));
    }
}
