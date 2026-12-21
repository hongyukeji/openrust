//! 只连接 Docker 临时实例。签名使用本地测试凭据，不读取宿主的云配置。
use super::service::Service;
use serde_json::{Value, json};
use std::{
    process::Command,
    thread,
    time::{Duration, Instant},
};

pub fn start() -> (Service, String) {
    let service = Service::start(
        "amazon/dynamodb-local@sha256:6ada631ec7aa5fc83446855eb17233e3dad184fec47477e8140c6c569cfe0c86",
        &[8000],
        &[
            "-jar",
            "DynamoDBLocal.jar",
            "-inMemory",
            "-sharedDb",
            "-disableTelemetry",
        ],
    );
    let url = format!("http://{}", service.address(8000));
    let deadline = Instant::now() + Duration::from_secs(30);
    for (table, key) in [("cache", "key"), ("custom_cache", "cache_id")] {
        let data = json!({"TableName":table,"BillingMode":"PAY_PER_REQUEST","AttributeDefinitions":[{"AttributeName":key,"AttributeType":"S"}],"KeySchema":[{"AttributeName":key,"KeyType":"HASH"}]});
        let value = call(&url, "CreateTable", data, Some(deadline));
        assert_eq!(value["TableDescription"]["TableName"], table, "{value}");
    }
    (service, url)
}

pub fn call(url: &str, action: &str, data: Value, deadline: Option<Instant>) -> Value {
    let addr: std::net::SocketAddr = url.strip_prefix("http://").unwrap().parse().unwrap();
    assert!(addr.ip().is_loopback());
    loop {
        let out = Command::new("curl")
            .args([
                "-qs",
                "--noproxy",
                "*",
                "--max-time",
                "10",
                "--aws-sigv4",
                "aws:amz:us-east-1:dynamodb",
                "--user",
                "fixture:local-only",
                "-H",
                &format!("X-Amz-Target: DynamoDB_20120810.{action}"),
                "-H",
                "Content-Type: application/x-amz-json-1.0",
                "--data-binary",
                &data.to_string(),
                url,
            ])
            .output()
            .unwrap();
        if out.status.success() {
            let value: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert!(value.get("__type").is_none(), "{action} {value}");
            return value;
        }
        assert!(
            deadline.is_some_and(|limit| Instant::now() < limit),
            "DynamoDB Local {action} 失败"
        );
        thread::sleep(Duration::from_millis(200));
    }
}
