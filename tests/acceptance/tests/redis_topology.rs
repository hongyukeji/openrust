//! 通过真实主从、单哨兵与三哨兵复验连接恢复和多数派切换。
#[path = "../../support/child.rs"]
mod child;
#[path = "../../support/docker_service.rs"]
pub mod service;
use acceptance::{Scratch, run, source};
use service::Service;
use std::{
    fs,
    io::Write,
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn wait(seconds: u64, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while !ready() {
        assert!(Instant::now() < deadline, "Redis 拓扑未就绪");
        thread::sleep(Duration::from_millis(150));
    }
}

fn probes() -> std::collections::BTreeMap<String, PathBuf> {
    let tmp = Scratch::new("redis-build");
    let file = tmp.path().join("cargo.jsonl");
    let mut cmd = acceptance::cargo();
    let names = ["alignment_services", "redis_sentinel"];
    cmd.current_dir(source()).args([
        "test",
        "--locked",
        "-p",
        "openrust-framework",
        "--features",
        "redis",
        "--no-run",
        "--message-format=json-render-diagnostics",
    ]);
    for name in names {
        cmd.args(["--test", name]);
    }
    cmd.stdout(fs::File::create_new(&file).unwrap());
    assert!(run(&mut cmd, 600).success());
    let mut executables = std::collections::BTreeMap::new();
    for line in fs::read_to_string(file).unwrap().lines() {
        let item = serde_json::from_str::<serde_json::Value>(line).unwrap();
        let Some(name) = item["target"]["name"].as_str() else {
            continue;
        };
        if names.contains(&name)
            && let Some(file) = item["executable"].as_str()
        {
            let path = PathBuf::from(file).canonicalize().unwrap();
            assert!(path.starts_with(acceptance::target_dir()));
            assert!(executables.insert(name.to_owned(), path).is_none());
        }
    }
    assert_eq!(executables.len(), names.len());
    executables
}

fn probe(test: &str) -> &'static std::path::Path {
    static TARGETS: std::sync::OnceLock<std::collections::BTreeMap<String, PathBuf>> =
        std::sync::OnceLock::new();
    &TARGETS.get_or_init(probes)[test]
}
#[test]
fn readonly_recovery() {
    let binary = probe("alignment_services");
    let node = Service::start(
        "redis@sha256:e490f9a6ba3361161b216cfd6f2fc4126c6e41d63b4c3611fb36dd3f14757030",
        &[6379, 6380],
        &[
            "sh",
            "-ec",
            r#"
 mkdir /data/replica
 redis-server --port 6379 --save "" --repl-diskless-sync-delay 0 &
 exec redis-server --port 6380 --dir /data/replica --save "" --replicaof 127.0.0.1 6379
 "#,
        ],
    );
    wait(20, || {
        let info = node.cli("6380", &["INFO", "replication"]);
        info.lines().any(|s| s == "master_link_status:up")
            && info.lines().any(|s| s == "master_sync_in_progress:0")
    });
    let url = format!("redis://{}", node.address(6379));
    let tmp = Scratch::new("redis-recovery");
    let output = tmp.path().join("cases");
    let result = run(
        Command::new(binary)
            .args(["--include-ignored", "redis_"])
            .env("TEST_REDIS_RECOVERY_URL", &url)
            .env("ALIGNMENT_REDIS_URL", &url)
            .env(
                "TEST_REDIS_REPLICA_URL",
                format!("redis://{}", node.address(6380)),
            )
            .stdout(fs::File::create_new(&output).unwrap()),
        120,
    );
    let text = fs::read_to_string(output).unwrap();
    println!("{text}");
    assert!(result.success());
    for case in [
        "connectors_resolve_dependencies_and_discard_superseded_results",
        "connector_cycle_across_threads_releases_waiters_and_allows_retry",
        "readonly_reconnects_once_and_keeps_the_writable_connection",
        "lost_replies_retry_reads_but_never_replay_writes",
        "shared_connection_recovers_from_timeout_and_idle_disconnect",
        "typed_names_are_independent_of_repository_fields",
        "purge_rebuilds_named_connections_and_custom_connectors_keep_old_arcs_usable",
    ] {
        assert!(
            text.contains(&format!("redis_{case} ... ok")),
            "缺少 {case}"
        );
    }
}
struct Consumer(Child);
impl Drop for Consumer {
    fn drop(&mut self) {
        if self.0.try_wait().is_ok_and(|s| s.is_none()) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
#[test]
fn one_sentinel() {
    takeover(1)
}
#[test]
fn three_sentinels() {
    takeover(3)
}

fn takeover(count: usize) {
    let binary = probe("redis_sentinel");
    let sockets = (0..count + 2)
        .map(|_| TcpListener::bind(("127.0.0.1", 0)).unwrap())
        .collect::<Vec<_>>();
    let ports = sockets
        .iter()
        .map(|s| s.local_addr().unwrap().port())
        .collect::<Vec<_>>();
    drop(sockets);
    let node = Service::mirrored("redis:8", &ports, &["sleep", "300"]);
    for &port in &ports {
        assert_eq!(node.address(port).port(), port);
    }
    let ports = ports.iter().map(u16::to_string).collect::<Vec<_>>();
    let (primary, replica, watchers) = (&ports[0], &ports[1], &ports[2..]);
    for p in [primary, replica] {
        let name = format!("{p}.rdb");
        let mut args = vec![
            "redis-server",
            "--port",
            p.as_str(),
            "--protected-mode",
            "no",
            "--dbfilename",
            &name,
            "--repl-diskless-sync-delay",
            "0",
        ];
        if p == replica {
            args.extend(["--replicaof", "127.0.0.1", primary]);
        }
        node.launch(&args);
    }
    wait(45, || {
        node.cli(replica, &["info", "replication"])
            .lines()
            .any(|line| line == "master_link_status:up")
    });
    let majority = count / 2 + 1;
    for p in watchers {
        let path = format!("/data/sentinel-{p}.conf");
        let config = format!(
            "port {p}\nprotected-mode no\nsentinel monitor orders 127.0.0.1 {primary} {majority}\nsentinel down-after-milliseconds orders 1000\nsentinel failover-timeout orders 10000\n"
        );
        node.exec(&[
            "sh",
            "-ec",
            r#"printf %s "$1" > "$2""#,
            "sh",
            &config,
            &path,
        ]);
        node.launch(&["redis-server", &path, "--sentinel"]);
    }
    for p in watchers {
        wait(45, || {
            node.cli(p, &["sentinel", "replicas", "orders"])
                .lines()
                .any(|s| s == replica)
        });
        wait(45, || {
            let peers = node.cli(p, &["sentinel", "sentinels", "orders"]);
            watchers
                .iter()
                .all(|peer| peer == p || peers.lines().any(|line| line == peer))
        });
    }
    if count == 3 {
        let info = node.cli(&watchers[0], &["info", "server"]);
        let pid = info
            .lines()
            .find_map(|line| line.strip_prefix("process_id:"))
            .unwrap()
            .parse::<u32>()
            .unwrap();
        assert!(pid > 1);
        node.exec(&["sh", "-ec", r#"kill -STOP "$1""#, "sh", &pid.to_string()]);
    }
    let urls = watchers
        .iter()
        .map(|p| format!("redis://127.0.0.1:{p}"))
        .collect::<Vec<_>>()
        .join(",");
    let mut consumer = Consumer(
        Command::new(binary)
            .args(["--ignored", "--exact", "sentinel_takeover", "--nocapture"])
            .env("TEST_SENTINEL_URL", urls)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let read = |key: &str| node.cli(replica, &["-n", "4", "get", key]);
    wait(45, || read("checkpoint") == "before");
    node.cli(primary, &["shutdown", "nosave"]);
    for p in &watchers[count - majority..] {
        wait(45, || {
            node.cli(p, &["sentinel", "get-master-addr-by-name", "orders"])
                .lines()
                .last()
                == Some(replica.as_str())
        });
    }
    let stdin = consumer.0.stdin.as_mut().unwrap();
    stdin.write_all(b"promoted\n").unwrap();
    stdin.flush().unwrap();
    if count == 3 {
        wait(45, || read("ready-for-minority") == "yes");
        node.cli(&watchers[1], &["shutdown", "nosave"]);
        stdin.write_all(b"minority\n").unwrap();
        stdin.flush().unwrap();
    }
    assert!(child::wait(&mut consumer.0, 25).success());
    assert_eq!(node.cli(replica, &["-n", "4", "exists", "minority"]), "0");
    assert_eq!(read("after"), "new-primary");
    assert_eq!(node.cli(replica, &["get", "after"]), "");
}
