#[tokio::test]
async fn formal_remote_handler_settings() {
    use openrust::{
        foundation::Application,
        support::facades::{App, Facade, Log},
    };
    let temporary = tempfile::tempdir().unwrap();
    let receiver = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    receiver
        .set_read_timeout(Some(std::time::Duration::from_secs(3)))
        .unwrap();
    let mut app = Application::configure_at(temporary.path().into()).create();
    app.boot().await.unwrap();
    App::set_facade_application(Some(&app), async {
        let mut settings = {
            // DOC snippet
            settings
        };
        settings["handler_with"]["port"] = receiver.local_addr().unwrap().port().to_string().into();
        Log::build(&settings)
            .unwrap()
            .info("formal remote", &openrust::log::LogContext::new())
            .unwrap();
    })
    .await;
    let mut packet = [0; 2048];
    let count = receiver.recv(&mut packet).unwrap();
    let text = std::str::from_utf8(&packet[..count]).unwrap();
    assert!(
        text.contains(" orders ") && text.contains("formal remote"),
        "{text}"
    );
}
