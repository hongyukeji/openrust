#[tokio::test]
async fn formal_request_id() {
    use axum::extract::FromRequestParts;
    let (mut parts, _) = axum::http::Request::builder()
        .header("X-Request-Id", "example:42")
        .body(())
        .unwrap()
        .into_parts();
    let id = RequestId::from_request_parts(&mut parts, &())
        .await
        .unwrap();
    assert_eq!(show(id).await, "example:42");
}
