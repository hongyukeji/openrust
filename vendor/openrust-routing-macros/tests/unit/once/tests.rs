use super::*;

#[test]
fn rejects_invalid_signatures_and_borrowed_arguments() {
    for (input, reason) in [
        ("fn team() {}", "安全异步函数"),
        ("async fn team<T>() {}", "安全异步函数"),
        ("async unsafe fn team() {}", "安全异步函数"),
        ("async fn team(&self) {}", "self"),
        ("async fn user(name: &str) {}", "所有权"),
        ("async fn user(names: Vec<&str>) {}", "所有权"),
        ("async fn user(name: Cow<'_, str>) {}", "所有权"),
    ] {
        let error = expand(syn::parse_str(input).unwrap()).unwrap_err();
        assert!(error.to_string().contains(reason), "{input}: {error}");
    }
    assert!(expand(syn::parse_str("async fn user(name: &'static str) {}").unwrap()).is_ok());
}
