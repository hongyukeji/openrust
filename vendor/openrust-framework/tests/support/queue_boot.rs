use openrust::{
    contracts::{foundation::Application as _, http::Kernel as _},
    testing::TestApp,
};

pub async fn assert_rejected(create: impl Fn() -> TestApp, expected: &str) {
    let app = create();
    let error = app.http_kernel().bootstrap().await.unwrap_err();
    assert!(error.to_string().contains(expected), "{error}");
    assert!(!app.app().is_booted());
    for args in [vec!["list"], vec!["queue:work", "--once", "--sleep=0"]] {
        let mut app = create();
        let result = app.artisan(args).await;
        result.assert_exit_code(1);
        assert!(result.stderr.contains(expected), "{result:?}");
        assert!(!app.app().is_booted());
    }
}
