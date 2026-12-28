//! 原生配置缓存及客户端提前断开时的 HTTP 请求生命周期。
use acceptance::{
    Scratch,
    example::{Server, artisan},
    run,
};
use rusqlite::Connection;
use serde_json::Value;
use std::{
    fs,
    io::{Read, Write},
    net::{Shutdown, TcpStream},
    thread,
    time::{Duration, Instant},
};

#[test]
fn server_name_in_configuration_cache() {
    let scratch = Scratch::new("pulse-config");
    let root = scratch.path();
    let cache = root.join("config.json");
    let output = root.join("config-output");
    let host = hostname::get().unwrap().into_string().unwrap();
    for mode in ["provider", "published"] {
        let call = |args: &[&str], value: Option<&str>| {
            let mut cmd = artisan("pulse-acceptance", root, args);
            cmd.env("APP_CONFIG_CACHE", &cache)
                .env_remove("PULSE_SERVER_NAME")
                .env("PULSE_PROBE_CONFIG", mode)
                .stdout(fs::File::create(&output).unwrap());
            if let Some(value) = value {
                cmd.env("PULSE_SERVER_NAME", value);
            }
            assert!(run(&mut cmd, 30).success());
            fs::read_to_string(&output).unwrap()
        };
        for name in [None, Some("release-server")] {
            call(&["config:cache"], name);
            let expected = name.unwrap_or(&host);
            let config: Value = serde_json::from_slice(&fs::read(&cache).unwrap()).unwrap();
            assert_eq!(
                config["pulse"]["recorders"]["Servers"]["server_name"],
                expected
            );
            let shown = call(
                &["config:show", "pulse.recorders.Servers.server_name"],
                Some("changed-after-cache"),
            );
            assert!(
                shown.contains(expected) && !shown.contains("changed-after-cache"),
                "{shown}"
            );
        }
        call(&["config:clear"], None);
        assert!(!cache.try_exists().unwrap());
    }
}

#[test]
fn example_hosts_bind_distinct_ports_while_serving_concurrently() {
    let left = Scratch::new("pulse-port-left");
    let right = Scratch::new("pulse-port-right");
    let serve = |scratch: &Scratch| {
        let root = scratch.path();
        fs::File::create_new(root.join("database.sqlite")).unwrap();
        assert!(
            run(
                &mut artisan("pulse-acceptance", root, &["migrate", "--force"]),
                15
            )
            .success()
        );
        let mut command = artisan("pulse-acceptance", root, &[]);
        command.env("SERVER_PORT", "8000");
        Server::launch(
            &mut command,
            &root.join("server.log"),
            Duration::from_secs(15),
        )
    };
    let first = serve(&left);
    let second = serve(&right);
    assert_ne!(first.address, second.address);
    for server in [&first, &second] {
        let mut stream =
            TcpStream::connect_timeout(&server.address, Duration::from_secs(2)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream.write_all(b"GET /operations/pulse HTTP/1.1\r\nHost: 127.0.0.1\r\nx-test-operator: operator\r\nConnection: close\r\n\r\n").unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 200 "), "{response}");
        assert!(response.contains("Application performance"));
    }
}

#[test]
fn disconnect_ends_request_once() {
    let scratch = Scratch::new("pulse-transport");
    let root = scratch.path();
    let db = root.join("database.sqlite");
    fs::File::create_new(&db).unwrap();
    let cmd = |args: &[&str]| {
        let mut cmd = artisan("pulse-acceptance", root, args);
        cmd.env("PULSE_PROBE_TRANSPORT", "1");
        cmd
    };
    assert!(run(&mut cmd(&["migrate", "--force"]), 15).success());
    let records = || {
        let db =
            Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let mut query=db.prepare("SELECT type, key, value FROM pulse_entries WHERE type IN ('slow_request', 'slow_user_request', 'user_request') ORDER BY id").unwrap();
        query
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    let server = Server::launch(
        &mut cmd(&[]),
        &root.join("server.log"),
        Duration::from_secs(10),
    );
    let address = server.address;
    let timeout = Duration::from_secs(5);
    let mut stream = TcpStream::connect_timeout(&address, timeout).unwrap();
    stream.set_read_timeout(Some(timeout)).unwrap();
    stream.set_write_timeout(Some(timeout)).unwrap();
    stream.write_all(b"GET /api/stream HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Test-Operator: operator\r\nConnection: close\r\n\r\n").unwrap();
    let mut data = Vec::new();
    let mut buf = [0; 4096];
    while !String::from_utf8_lossy(&data).contains("pulse-stream-started") {
        let n = stream.read(&mut buf).unwrap();
        assert!(n > 0, "流提前结束");
        data.extend_from_slice(&buf[..n]);
    }
    assert!(data.starts_with(b"HTTP/1.1 200 "));
    assert!(
        String::from_utf8_lossy(&data)
            .to_ascii_lowercase()
            .contains("transfer-encoding: chunked")
    );
    thread::sleep(Duration::from_millis(150));
    assert!(records().is_empty());
    stream.shutdown(Shutdown::Both).unwrap();
    drop(stream);
    let start = Instant::now();
    let rows = loop {
        let rows = records();
        if rows.len() >= 3 {
            break rows;
        }
        assert!(start.elapsed() < timeout, "{rows:?}");
        thread::sleep(Duration::from_millis(25));
    };
    let mut slow = rows.iter().filter(|r| r.0 == "slow_request");
    let (_, key, duration) = slow.next().unwrap();
    assert!(slow.next().is_none());
    let key: Value = serde_json::from_str(key).unwrap();
    assert_eq!(key[0], "GET");
    assert_eq!(key[1], "/api/stream");
    assert!(duration.expect("慢请求持续时间") >= 150);
    let mut counters = rows
        .iter()
        .filter(|r| r.0 != "slow_request")
        .map(|r| (r.0.as_str(), r.1.as_str()))
        .collect::<Vec<_>>();
    counters.sort_unstable();
    assert_eq!(
        counters,
        [("slow_user_request", "42"), ("user_request", "42")]
    );
}
