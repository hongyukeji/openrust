use super::*;
// 仅显式选择本次验收容器，绝不沿用开发库或其他测试的默认连接。
pub(super) fn connection() -> Option<Value> {
    let kind = std::env::var("CMS_TEST_DATABASE").ok()?;
    let (key, prefix, port) = match kind.as_str() {
        "mysql" => ("MYSQL", "mysql://root:", "3306/tcp"),
        "pgsql" => ("POSTGRES", "postgresql://acceptance:", "5432/tcp"),
        _ => panic!("未知的 CMS 验收数据库"),
    };
    assert_eq!(std::env::var(format!("REQUIRE_{key}")).as_deref(), Ok("1"));
    let id = std::env::var(format!("ACCEPTANCE_{key}_CONTAINER")).unwrap();
    let out = std::process::Command::new("docker")
        .args(["inspect", "--type", "container", &id])
        .output()
        .unwrap();
    assert!(out.status.success());
    let row = &serde_json::from_slice::<Value>(&out.stdout).unwrap()[0];
    assert!(
        row["Config"]["Labels"]["org.openrust.acceptance.run"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
    );
    assert!(
        row["HostConfig"]["Tmpfs"]
            .as_object()
            .is_some_and(|t| !t.is_empty())
    );
    let endpoint = &row["NetworkSettings"]["Ports"][port][0];
    assert_eq!(endpoint["HostIp"], "127.0.0.1");
    let port = endpoint["HostPort"]
        .as_str()
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let url = std::env::var(format!("TEST_{key}_URL")).unwrap();
    assert!(
        url.starts_with(prefix) && url.ends_with(&format!("@127.0.0.1:{port}/acceptance_fixture"))
    );
    Some(json!({"default":kind,"connections":{(kind):{"url":url}}}))
}

pub(super) async fn listen(app: &TestApp) -> (std::net::SocketAddr, tokio::task::JoinHandle<()>) {
    use openrust::contracts::http::Kernel as _;
    use std::sync::Arc;
    let mut kernel = app.http_kernel();
    kernel.bootstrap().await.unwrap();
    let kernel = Arc::new(kernel);
    let router = axum::Router::new().fallback(move |request: axum::extract::Request| {
        let kernel = kernel.clone();
        async move { kernel.handle_transport(request).await }
    });
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    (address, server)
}
