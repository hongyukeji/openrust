use openrust::testing::TestApp;
use openrust_reverb::ReverbServiceProvider;

#[tokio::test]
async fn captured_start_refuses_to_launch_a_server() {
    let mut app = TestApp::create(|builder| {
        builder.with_providers(vec![Box::new(ReverbServiceProvider)])
    })
    .unwrap();
    app.artisan(["reverb:start", "--port=0"])
        .await
        .assert_exit_code(1)
        .assert_output_contains("请通过应用可执行文件运行 reverb:start");
}
