use openrust::contracts::http::Kernel as _;
#[tokio::test]
async fn formal_password_tutorial_runs() {
    let root = tempfile::tempdir().unwrap();
    let app = Application::configure_at(root.path().into())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                serde_json::json!({"locale":"en","fallback_locale":"en"}),
            )]
            .into())
        })
        .with_providers(vec![Box::new(PasswordServiceProvider)])
        .with_route_files(openrust::foundation::configuration::Routing::new(|_| {
            let mut router = openrust::routing::Router::new();
            router.post("/password", store_password);
            Ok(router)
        }))
        .create();
    let mut kernel = openrust::foundation::http::Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    for (value, status, message) in [
        ("Abcdefgh123!", 201, ""),
        ("abcdefgh123!", 422, "uppercase"),
        ("Abcdefgh1234", 422, "symbol"),
    ] {
        let body = serde_json::json!({"password":value}).to_string();
        let request = http::Request::builder()
            .method("POST")
            .uri("/password")
            .header("accept", "application/json")
            .header("content-type", "application/json")
            .body(openrust::http::Body::from(body))
            .unwrap();
        let response = kernel.handle(&mut Request::from(request)).await;
        assert_eq!(response.status().as_u16(), status);
        let bytes = axum::body::to_bytes(response.into_parts().1, 65536)
            .await
            .unwrap();
        if status == 422 {
            assert!(String::from_utf8_lossy(&bytes).contains(message));
        }
    }
}
