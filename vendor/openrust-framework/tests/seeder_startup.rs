use openrust::{
    database::seeder,
    foundation::{Application, StartupError},
};

#[seeder(default)]
async fn first_default() -> openrust::Result<()> {
    panic!("冲突的默认播种器不应执行")
}

#[seeder(default)]
async fn second_default() -> openrust::Result<()> {
    panic!("冲突的默认播种器不应执行")
}

#[tokio::test]
async fn duplicate_default_seeders_report_the_two_functions() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_path_buf())
        .with_compiled_seeders(|seeders, _| {
            seeders.discover(env!("CARGO_CRATE_NAME"));
        })
        .try_create()
        .unwrap();

    let error = app.boot().await.unwrap_err();
    assert!(
        matches!(&error, StartupError::Seeders(cause)
            if cause.contains("默认播种函数重复登记")
                && cause.contains("first_default")
                && cause.contains("second_default")),
        "{error:?}"
    );
}

#[tokio::test]
async fn other_registration_errors_keep_their_lifecycle_context() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_path_buf())
        .registered(|_| Err(std::io::Error::other("注册回调失败").into()))
        .try_create()
        .unwrap();

    let error = app.boot().await.unwrap_err();
    let StartupError::LifecycleFailed { source } = error else {
        panic!("应报告生命周期错误：{error:?}")
    };
    assert_eq!(source.to_string(), "注册回调失败");
}
