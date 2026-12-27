//! 实跑内嵌、独立和集群广播，含 Redis 分区、重启与进程强杀。
#![cfg(unix)]
#[path = "../../support/backend_gate.rs"]
mod backend;
#[path = "../../support/redis_service.rs"]
pub mod cache;
#[path = "../../support/child.rs"]
mod child;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "reverb_runtime/nodes.rs"]
mod nodes;
#[path = "reverb_runtime/peers.rs"]
mod peers;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "reverb_runtime/topology.rs"]
mod topology;
use acceptance::{Scratch, source};
use nodes::{Node, capture};
use peers::{Peer, ok, publish, request};
use serde_json::{Value, json};
use std::{
    fs,
    net::{SocketAddr, TcpListener},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
const SECRET: &str = "probe-secret";
fn addr(p: u16) -> SocketAddr {
    ([127, 0, 0, 1], p).into()
}
fn port() -> u16 {
    TcpListener::bind(addr(0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn reverb_binary() -> PathBuf {
    let source = source();
    match std::env::var_os("REVERB_TEST_BINARY") {
        Some(binary) => {
            let binary = fs::canonicalize(binary).expect("无法定位待验收的 Reverb 制品");
            assert!(binary.is_file(), "Reverb 制品应为可执行文件");
            binary
        }
        None => acceptance::build(&source, &["reverb", "redis"]),
    }
}

fn local(binary: &Path) {
    let mut node = Node::new(binary);
    for (vars, expected) in [
        (vec![], "false"),
        (vec![("REDIS_URL", ""), ("REDIS_HOST", "(null)")], "false"),
        (vec![("REDIS_URL", "redis://127.0.0.1:6379/0")], "true"),
        (vec![("REDIS_HOST", "127.0.0.1")], "true"),
        (
            vec![
                ("REDIS_HOST", "127.0.0.1"),
                ("REVERB_SCALING_ENABLED", "false"),
            ],
            "false",
        ),
        (vec![("REVERB_SCALING_ENABLED", "true")], "true"),
    ] {
        let (out, err, pass) = capture(
            node.cmd().envs(vars).args([
                "artisan",
                "config:show",
                "reverb.servers.reverb.scaling.enabled",
            ]),
            10,
        );
        assert!(pass, "{err}");
        assert_eq!(out.split_whitespace().last(), Some(expected), "{out}");
    }
    let mut server = node.embedded();
    let mut peer = Peer::open(node.port, "probe");
    node.command(&["inspire"]);
    for (args, wait) in [(&["artisan", "reverb:start"][..], 10), (&[][..], 5)] {
        let (_, err, pass) = capture(
            node.cmd().env("APP_PORT", port().to_string()).args(args),
            wait,
        );
        assert!(
            !pass && err.contains("Cannot bind Reverb listener"),
            "{err}"
        );
    }
    server.terminate();
    peer.closed(5);
    let (out, err) = server.finish(5);
    assert!(out.contains("(configured-reverb.example.test)"), "{out}");
    assert!(!err.contains("[reverb]"));
    node.env.insert("REVERB_MODE", "standalone".into());
    node.port = port();
    let help = node.command(&["help", "reverb:start"]);
    assert!(help.contains("--hostname") && help.contains("--debug"));
    let mut server = node.start(&[
        "artisan",
        "reverb:start",
        &format!("--port={}", node.port),
        "--path=/socket",
        "--hostname=edge-reverb.example.test",
        "--debug",
    ]);
    assert_eq!(
        ok(http::request(
            addr(node.port),
            "GET",
            "/socket/up",
            "application/json",
            [],
            "",
            Duration::from_secs(3)
        )
        .unwrap()),
        json!({"health":"OK"})
    );
    let mut peer = Peer::connect(node.port, "probe", "/socket");
    peer.send(json!({"event":"pusher:ping"}));
    peer.event("pusher:pong");
    peer.send(json!({"event":"pusher:subscribe","data":{"channel":"probe-debug"}}));
    peer.event("pusher_internal:subscription_succeeded");
    let send = |channel: &str, name: &str, value: &str| {
        assert_eq!(
            ok(request(
                node.port,
                "/socket",
                "/apps/42/events",
                Some(json!({"channel":channel,"name":name,"data":json!(value).to_string()})),
                None
            )),
            json!({})
        );
    };
    send("probe-debug", "debug-event", "probe-opaque-value");
    assert_eq!(peer.event("debug-event"), "probe-opaque-value");
    let channel = peer.login("probe-user-id-canary");
    send(&channel, "debug-user-event", "probe-user-data");
    assert_eq!(peer.event("debug-user-event"), "probe-user-data");
    assert!(
        !node
            .command(&["reload", "--except=queue,schedule,reverb:restart"])
            .contains("reverb ... ")
    );
    server.live();
    assert!(
        node.command(&["reload", "--except=queue,schedule"])
            .contains("reverb ... DONE")
    );
    peer.closed(5);
    let (out, err) = server.finish(5);
    assert!(
        out.contains(&format!(
            "ws://127.0.0.1:{}/socket (edge-reverb.example.test)",
            node.port
        )) && !out.contains("configured-reverb.example.test")
    );
    for key in [
        "[reverb] connected",
        "event=\"pusher:ping\"",
        "event=\"pusher:pong\"",
        "[reverb] publishing",
        "event=\"debug-event\"",
        "#server-to-user-[redacted]",
    ] {
        assert!(err.contains(key), "{key}")
    }
    for value in [
        SECRET,
        "probe-opaque-value",
        "probe-user-id-canary",
        "probe-user-data",
    ] {
        assert!(!err.contains(value), "广播日志泄露敏感字段");
    }
}
fn pair(binary: &Path, redis: &service::Service) {
    let channel = uuid::Uuid::new_v4().to_string();
    let address = redis.address(6379);
    let nodes = [
        Node::scaled(binary, &channel, address),
        Node::scaled(binary, &channel, address),
    ];
    let servers = nodes.each_ref().map(Node::standalone);
    let [a, b] = nodes.each_ref().map(|n| n.port);
    let mut first = Peer::open(a, "probe");
    let mut second = Peer::open(b, "probe");
    let cache = "cache-probe";
    for peer in [&mut first, &mut second] {
        peer.subscribe(cache, None);
        assert_eq!(
            peer.raw(),
            json!({"event":"pusher:cache_miss","channel":cache})
        );
        peer.subscribe("presence-probe", Some("007"));
    }
    for port in [a, b] {
        let get = |path: &str, info| ok(request(port, "", path, None, info));
        assert_eq!(get("/apps/42/connections", None), json!({"connections":2}));
        assert_eq!(
            get("/apps/42/channels/presence-probe", Some("user_count")),
            json!({"occupied":true,"user_count":1})
        );
        assert_eq!(
            get("/apps/42/channels/presence-probe/users", None),
            json!({"users":[{"id":"007"}]})
        );
    }
    assert_eq!(
        publish(
            a,
            json!({"name":"distributed","data":"{}","channels":[cache],"socket_id":first.id,"info":"subscription_count"})
        ),
        json!({"channels":{(cache):{"subscription_count":2}}})
    );
    second.event("distributed");
    first.quiet();
    second.quiet();
    let batch = json!({"batch":[{"name":"first","data":"{}","channel":cache,"socket_id":second.id},{"name":"last","data":"{\"version\":2}","channel":cache,"info":"subscription_count"}]});
    assert_eq!(
        ok(request(b, "", "/apps/42/batch_events", Some(batch), None)),
        json!({"batch":[{},{"subscription_count":2}]})
    );
    first.event("first");
    let mut third = Peer::open(a, "probe");
    third.subscribe(cache, None);
    for peer in [&mut first, &mut second, &mut third] {
        assert_eq!(peer.event("last"), json!({"version":2}));
    }
    third.close();
    let ch = second.login("007");
    first.send(json!({"event":"pusher:subscribe","data":{"channel":ch}}));
    assert_eq!(first.event("pusher:error")["code"], 4009);
    let send = |port, i| {
        assert_eq!(
            publish(
                port,
                json!({"channel":ch,"name":"user-probe","data":json!({"sequence":i}).to_string()})
            ),
            json!({})
        )
    };
    send(a, 1);
    assert_eq!(second.event("user-probe"), json!({"sequence":1}));
    first.quiet();
    second.quiet();
    let old = second.id.clone();
    second.close();
    let mut new = Peer::open(a, "probe");
    assert_ne!(new.id, old);
    new.login("007");
    send(b, 2);
    assert_eq!(new.event("user-probe"), json!({"sequence":2}));
    first.quiet();
    new.quiet();
    new.close();
    first.close();
    topology::presence_redis_timeout(a, b, redis);
    for server in servers {
        server.stop(5);
    }
}
#[test]
fn lifecycle() {
    let binary = reverb_binary();
    local(&binary);
    let redis = cache::redis8(30);
    let address = redis.address(6379);
    pair(&binary, &redis);
    topology::partition(&binary, address);
}
#[test]
fn cluster() {
    db::isolated("cluster", "mysql", || {
        let root = Scratch::new("reverb-mysql");
        let db = db::Database::new("mysql", root.path());
        let binary = reverb_binary();
        for restart in [false, true] {
            topology::cluster(&binary, &db, restart)
        }
    });
}
