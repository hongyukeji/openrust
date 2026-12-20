use super::{Binaries, Service, check, fixture::Request};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::Write,
    net::TcpListener,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

pub(super) fn tables(suite: &Binaries) {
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
        loop {
            // 签名仅用于一次性本地实例，禁止读取本机配置或访问云服务。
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
                    "X-Amz-Target: DynamoDB_20120810.CreateTable",
                    "-H",
                    "Content-Type: application/x-amz-json-1.0",
                    "--data-binary",
                    &data.to_string(),
                    &url,
                ])
                .output()
                .unwrap();
            if out.status.success() {
                let value: Value = serde_json::from_slice(&out.stdout).unwrap();
                assert_eq!(value["TableDescription"]["TableName"], table, "{value}");
                break;
            }
            assert!(
                table == "cache" && Instant::now() < deadline,
                "DynamoDB Local 未就绪"
            );
            thread::sleep(Duration::from_millis(200));
        }
    }
    check(
        suite
            .test("cache")
            .env("DYNAMODB_FIXTURE_REQUIRED", "1")
            .env("DYNAMODB_FIXTURE_ENDPOINT", url)
            .args([
                "--exact",
                "dynamodb_cache_batches_expiry_counters_and_locks_use_the_real_table",
                "dynamodb_cache_uses_custom_attributes_for_conditions_and_batch_keys",
            ]),
        120,
        2,
    );
}

#[derive(Default)]
struct Batch {
    writes: Vec<Vec<String>>,
    reads: Vec<Vec<String>>,
    items: BTreeMap<String, Value>,
}
fn key(row: &Value) -> String {
    row["key"]["S"].as_str().unwrap().to_owned()
}
impl Batch {
    fn reply(&mut self, req: Request) -> Value {
        let data: Value = serde_json::from_slice(&req.body).unwrap();
        let batch = &data["RequestItems"]["retry_cache"];
        match req
            .header("x-amz-target")
            .unwrap()
            .rsplit('.')
            .next()
            .unwrap()
        {
            "BatchWriteItem" => {
                let entries = batch.as_array().unwrap();
                let rows = entries.iter().map(|v| &v["PutRequest"]["Item"]);
                let keys = rows.clone().map(key).collect::<Vec<_>>();
                let retry = keys.len() > 1 || keys == ["retry:always-throttled"];
                self.writes.push(keys);
                let count = entries.len() - usize::from(retry);
                for item in rows.take(count) {
                    self.items.insert(key(item), item.clone());
                }
                if retry {
                    json!({"UnprocessedItems":{"retry_cache":&entries[count..]}})
                } else {
                    json!({"UnprocessedItems":{}})
                }
            }
            "BatchGetItem" => {
                let entries = batch["Keys"].as_array().unwrap();
                let keys = entries.iter().map(key).collect::<Vec<_>>();
                let count = usize::from(keys.len() > 1);
                let found = keys[count..]
                    .iter()
                    .filter_map(|k| self.items.get(k))
                    .collect::<Vec<_>>();
                self.reads.push(keys);
                let pending = if count > 0 {
                    json!({"retry_cache":{"Keys":&entries[..count]}})
                } else {
                    json!({})
                };
                json!({"Responses":{"retry_cache":found},"UnprocessedKeys":pending})
            }
            op => panic!("意外请求 {op}"),
        }
    }
}

pub(super) fn partial_batches(suite: &Binaries) {
    let socket = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    socket.set_nonblocking(true).unwrap();
    let url = format!("http://{}", socket.local_addr().unwrap());
    let done = AtomicBool::new(false);
    let mut state = Batch::default();
    thread::scope(|scope| {
        let child = scope.spawn(|| {
            let result = std::panic::catch_unwind(|| {
                check(
                    suite
                        .test("cache")
                        .env("DYNAMODB_FIXTURE_REQUIRED", "1")
                        .env("DYNAMODB_RETRY_ENDPOINT", &url)
                        .args([
                            "--exact",
                            "dynamodb_cache_retries_partial_batches_and_reports_exhaustion",
                        ]),
                    120,
                    1,
                )
            });
            done.store(true, Ordering::Release);
            if let Err(e) = result {
                std::panic::resume_unwind(e)
            }
        });
        while !done.load(Ordering::Acquire) {
            match socket.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    let data = state.reply(Request::read(&mut stream)).to_string();
                    write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/x-amz-json-1.0\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{data}",data.len()).unwrap();
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(2))
                }
                Err(e) => panic!("{e}"),
            }
        }
        child.join().unwrap();
    });
    let mut first = state.writes[0].clone();
    first.sort();
    assert_eq!(first, ["retry:first", "retry:second"]);
    assert_eq!(state.writes.len(), 9);
    assert_eq!(state.writes[1], state.writes[0][1..]);
    assert!(
        state.writes[2..]
            .iter()
            .all(|rows| rows == &["retry:always-throttled"])
    );
    assert_eq!(
        state.reads,
        [
            vec!["retry:first", "retry:second", "retry:absent"],
            vec!["retry:first"]
        ]
    );
}
