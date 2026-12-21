//! 一次构建驱动组合，多个真实服务验收共用同一批测试二进制。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/redis_service.rs"]
pub mod cache;
#[path = "driver_runtime/dynamodb.rs"]
mod dynamodb;
#[path = "../../support/dynamodb_local.rs"]
mod dynamodb_local;
#[path = "../../support/http_request.rs"]
pub mod fixture;
#[path = "../../support/object_storage.rs"]
pub mod objects;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "driver_runtime/smtp.rs"]
mod smtp;
#[path = "driver_runtime/storage.rs"]
mod storage;
use acceptance::{Scratch, run, source};
use serde_json::Value;
use service::Service;
use std::{
    fs,
    process::Command,
    thread,
    time::{Duration, Instant},
};

const FEATURES: &str = "redis,s3,sqs,ses,sesv2,dynamodb,grpc,avif,search,scout";
const CASES: &[(&str, usize, &[&str])] = &[
    (
        "configuration",
        1,
        &["application_configuration_loads_all_sections_and_typed_overrides"],
    ),
    ("config_cache", 5, &[]),
    ("grpc", 5, &[]),
    ("images", 28, &[]),
    ("image_limits", 4, &[]),
    ("cloud", 3, &["sqs"]),
    ("queue_worker", 1, &["sqs"]),
    (
        "mail_notifications",
        3,
        &[
            "ses_transports_resolve",
            "artisan_delivers_through_ses_v2",
            "mail_provider_adapters_and_composites",
        ],
    ),
    (
        "search",
        4,
        &[
            "sqlite_indexed_search",
            "model_search_paginates",
            "model_search_respects",
            "typed_search_controls",
        ],
    ),
    ("search_write_sync", 1, &["sqlite_model_write_sync"]),
    (
        "integration",
        3,
        &[
            "scout_database_driver_filters",
            "observer_waits_for_outer_commit",
            "native_queue_reloads_latest_models",
        ],
    ),
];
struct Binaries(Vec<Value>);
impl Binaries {
    fn test(&self, target: &str) -> Command {
        let mut cmd = Command::new(artifacts::binary(&self.0, target));
        cmd.current_dir(source());
        cmd
    }
}
fn check(cmd: &mut Command, seconds: u64, count: usize) {
    let output = Scratch::new("driver");
    let path = output.path().join("result");
    let status = run(cmd.stdout(fs::File::create_new(&path).unwrap()), seconds);
    let stdout = fs::read_to_string(path).unwrap();
    print!("{stdout}");
    // gRPC 进程测试自行用 --ignored 启动这一个服务端夹具。
    let grpc = std::path::Path::new(cmd.get_program())
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("grpc-");
    let ignored = usize::from(grpc);
    if grpc {
        assert!(stdout.contains("test process::grpc_entry_fixture ... ignored,"));
    }

    assert!(
        status.success()
            && stdout.contains(&format!(
                "test result: ok. {count} passed; 0 failed; {ignored} ignored;"
            )),
        "{:?} {status}",
        cmd.get_program()
    );
}
static SUITE: std::sync::LazyLock<Binaries> = std::sync::LazyLock::new(|| {
    let mut args = vec![
        "test",
        "--quiet",
        "--no-run",
        "-p",
        "openrust",
        "-p",
        "openrust-framework",
        "-p",
        "openrust-scout",
        "--features",
        FEATURES,
    ];
    for name in ["cache", "filesystem_s3", "queues"]
        .into_iter()
        .chain(CASES.iter().map(|x| x.0))
    {
        args.extend(["--test", name]);
    }
    Binaries(artifacts::build(&args))
});

#[test]
fn dynamodb_local() {
    dynamodb::tables(&SUITE)
}
#[test]
fn dynamodb_partial_failures() {
    dynamodb::partial_batches(&SUITE)
}
#[test]
fn seaweedfs() {
    storage::s3(&SUITE)
}
#[test]
fn driver_contracts() {
    let suite = &*SUITE;
    for &(name, count, filters) in CASES {
        eprintln!("{name}");
        check(suite.test(name).args(filters), 240, count);
    }
}

#[test]
fn redis_cache() {
    let suite = &*SUITE;
    let expected = "redis@sha256:e490f9a6ba3361161b216cfd6f2fc4126c6e41d63b4c3611fb36dd3f14757030";
    let redis = || cache::redis_image(expected, 20);
    let cache = redis();
    let lock = redis();
    assert_ne!(cache.id(), lock.id());
    let cases = [
        "redis_cache_shares_values_and_owner_checked_locks",
        "redis_tags_physically_flush_values_and_prune_stale_indexes",
        "artisan_redis_lock_flush_uses_selected_database_and_preserves_tagged_values",
        "redis_lock_flush_distinguishes_servers_from_aliases",
        "scoped_lock_callbacks_release_redis_ownership",
        "cache_concurrency_shares_redis_slots_between_applications",
    ];
    let mut cmd = suite.test("cache");
    cmd.env(
        "TEST_FAILOVER_REDIS_URL",
        format!("redis://{}", cache.address(6379)),
    )
    .env(
        "TEST_LOCK_REDIS_URL",
        format!("redis://{}", lock.address(6379)),
    );
    for flag in [
        "REQUIRE_REDIS_LOCK_SERVERS",
        "REQUIRE_CACHE_REDIS",
        "REQUIRE_CACHE_FAILOVER",
        "CACHE_CALLBACK_FIXTURE_REQUIRED",
        "CACHE_CONCURRENCY_FIXTURES_REQUIRED",
    ] {
        cmd.env(flag, "1");
    }
    check(
        cmd.args(["--exact", "--test-threads=1"]).args(cases),
        180,
        cases.len(),
    );
}
#[test]
fn sqs() {
    let suite = &*SUITE;
    let names = [
        "default",
        "retried",
        "expired",
        "redelivery",
        "retry-window-batch",
    ];
    let temp = Scratch::new("elasticmq");
    let config = temp.path().join("elasticmq.conf");
    let mut data = String::from("include classpath(\"application.conf\")\n");
    for name in names {
        data.push_str(&format!("queues.{name} {{}}\n"));
    }
    fs::write(&config, data).unwrap();
    let service = Service::elasticmq(&config);
    let endpoint = format!("http://{}", service.address(9324));
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let response = Command::new("curl")
            .args([
                "-fs",
                "--noproxy",
                "*",
                "--max-time",
                "3",
                &format!("{endpoint}/?Action=ListQueues"),
            ])
            .output()
            .unwrap();
        if response.status.success()
            && names.iter().all(|name| {
                String::from_utf8_lossy(&response.stdout).contains(&format!("/{name}<"))
            })
        {
            break;
        }
        assert!(Instant::now() < deadline, "未创建所有 ElasticMQ 队列");
        thread::sleep(Duration::from_millis(200));
    }
    check(
        suite
            .test("queues")
            .args(["--exact", "sqs_relative_retry_window_over_http"])
            .env("TEST_RETRY_SQS_ENDPOINT", endpoint)
            .env("REQUIRE_QUEUE_RETRY_SQS", "1"),
        90,
        1,
    );
}
