use super::{
    App, Collector, child,
    http::Server,
    records::{self, Span, attrs, body, code, metric},
};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    time::Duration,
};
const TRACE: &str = "01234567890123456789012345678901";
const CASES: [(&str, u8); 3] = [("complete", 3), ("fail", 4), ("cancel", 5)];
fn probe(server: &Server, path: &str, id: &str, status: u16) {
    let parent = format!("00-{id}-0123456789012345-01");
    let response = server.send_headers(
        "GET",
        path,
        "*/*",
        [
            ("traceparent", parent.as_str()),
            ("Cookie", "private-cookie"),
        ],
    );
    assert_eq!(response.status(), status, "{path}");
}
fn stream(app: &App, server: &Server, outbound: bool, mode: &str, trace: &str) {
    let base = if outbound {
        "outbound-stream"
    } else {
        "stream"
    };
    let mut s = TcpStream::connect_timeout(&server.address, Duration::from_secs(5)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(s,"GET /api/{base}/{mode} HTTP/1.1\r\nHost: {}\r\ntraceparent: 00-{trace}-0123456789012345-01\r\nConnection: close\r\n\r\n",server.address).unwrap();
    let mut s = BufReader::new(s);
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        assert!(s.read_line(&mut head).unwrap() > 0 && head.len() < 16384);
    }
    assert!(
        head.starts_with("HTTP/1.1 200 ")
            && head.to_lowercase().contains("transfer-encoding: chunked")
    );
    let mut ready = [0; 10];
    s.read_exact(&mut ready).unwrap();
    assert_eq!(&ready, b"5\r\nready\r\n");
    probe(server, "/api/probe/flush", TRACE, 204);
    assert!(
        app.collector
            .signals(0)
            .spans
            .iter()
            .all(|(_, v)| hex::encode(&v.trace_id) != trace)
    );
    if mode == "cancel" {
        return;
    }
    if outbound {
        app.other.release(mode);
    } else {
        fs::File::create_new(app.root.path().join(format!("release-{mode}"))).unwrap();
    }
    let mut tail = Vec::new();
    s.read_to_end(&mut tail).unwrap();
    if mode == "complete" {
        assert_eq!(tail, b"4\r\ndone\r\n0\r\n\r\n");
    } else {
        assert!(tail.is_empty(), "意外完整结束了失败响应");
    }
}
fn trace(n: u8, outbound: bool) -> String {
    (n + if outbound { 3 } else { 0 }).to_string().repeat(32)
}
fn lifecycle(outbound: bool, mode: &str, matching: &[&Span]) {
    let one = |kind| {
        let selected: Vec<_> = matching
            .iter()
            .copied()
            .filter(|v| v.kind == kind)
            .collect();
        assert_eq!(selected.len(), 1);
        selected[0]
    };
    let parent = one(2);
    let span = if outbound {
        let child = one(3);
        assert_eq!(parent.span_id, child.parent_span_id);
        assert_eq!(child.name, "GET");
        child
    } else {
        assert_eq!(parent.name, "GET /api/stream/{id}");
        assert_eq!(attrs(&parent.attributes)["custom.stream.polled"], "yes");
        parent
    };
    let fields = attrs(&span.attributes);
    assert_eq!(fields["http.response.status_code"], 200);
    assert_eq!(code(span), if mode == "fail" { 2 } else { 0 });
    assert_eq!(
        fields.get("error.type").map(|v| v.as_str().unwrap()),
        (mode == "fail").then_some("response_body")
    );
    assert_eq!(
        span.events
            .iter()
            .any(|e| e.name == "openrust.operation.cancelled"),
        mode == "cancel"
    );
}
pub(super) fn web(app: &App) {
    let c = &app.collector;
    c.respond("/v1/traces", &[503, 299]);
    c.respond("/v1/metrics", &[299]);
    c.respond("/v1/logs", &[299]);
    let mut cmd = app.command(true);
    cmd.env("NEW_RELIC_TEST_HTTP", "1");
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(
        &mut cmd,
        windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP,
    );
    let log = fs::File::create_new(app.root.path().join("http.log")).unwrap();
    cmd.stderr(log.try_clone().unwrap());
    let mut server = Server::launch_with_output(&mut cmd, log.into());
    for (suffix, status) in [
        ("private-url-id?value=private-query", 204),
        ("dependency", 202),
        ("fail", 500),
        ("report", 205),
        ("log", 201),
    ] {
        probe(&server, &format!("/api/probe/{suffix}"), TRACE, status);
    }
    probe(&server, "/api/probe/buffer-retain", &"1".repeat(32), 200);
    probe(&server, "/api/probe/buffer-flush", &"2".repeat(32), 206);
    probe(&server, "/api/probe/flush", TRACE, 204);
    probe(&server, "/private-url-id", TRACE, 404);
    for outbound in [false, true] {
        for (mode, n) in CASES {
            stream(app, &server, outbound, mode, &trace(n, outbound));
        }
    }
    probe(&server, "/api/probe/flush", TRACE, 204);
    for (mode, _) in CASES {
        app.other.release(mode);
    }
    let pid = server.child.id();
    assert_ne!(pid, 0);
    #[cfg(unix)]
    rustix::process::kill_process(
        rustix::process::Pid::from_raw(pid as i32).unwrap(),
        rustix::process::Signal::TERM,
    )
    .unwrap();
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
        // 只发送给上面专门启动的子进程组。
        assert_ne!(
            unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid) },
            0
        );
    }
    assert!(child::wait(&mut server.child, 15).success());
    for status in [503, 200] {
        assert!(
            c.state()
                .records
                .iter()
                .any(|r| r.path == "/v1/traces" && r.status == status)
        );
    }
    let signals = c.signals(0);
    let mut hosts = BTreeMap::new();
    let mut ids = vec![];
    for outbound in [false, true] {
        for (mode, n) in CASES {
            let id = trace(n, outbound);
            let selected: Vec<_> = signals
                .spans
                .iter()
                .filter(|(_, v)| hex::encode(&v.trace_id) == id)
                .map(|(_, v)| v)
                .collect();
            lifecycle(outbound, mode, &selected);
            ids.push(id);
        }
    }
    for (name, v) in &signals.spans {
        if name == "acceptance-app" && v.kind == 2 && !ids.contains(&hex::encode(&v.trace_id)) {
            hosts.insert(
                attrs(&v.attributes)["http.response.status_code"]
                    .as_u64()
                    .unwrap(),
                v,
            );
        }
    }
    let ok = hosts[&204];
    assert_eq!(ok.name, "GET /api/probe/{id}");
    assert_eq!(hex::encode(&ok.trace_id), TRACE);
    assert_eq!(hex::encode(&ok.parent_span_id), "0123456789012345");
    assert_eq!(code(hosts[&404]), 0);
    assert_eq!(hosts[&404].name, "GET");
    assert_eq!(code(hosts[&500]), 2);
    for (status, count) in [(500, 1), (205, 3)] {
        let events: Vec<_> = hosts[&status]
            .events
            .iter()
            .filter(|e| e.name == "exception")
            .collect();
        assert_eq!(events.len(), count);
        for event in events {
            let f = attrs(&event.attributes);
            let kind = f["exception.type"].as_str().unwrap();
            assert!(!kind.is_empty());
            if status == 500 {
                assert!(f.get("exception.stacktrace").is_none());
            } else {
                assert!(kind.contains("ReportProbe"));
                assert!(!f["exception.stacktrace"].as_str().unwrap().is_empty());
                assert!(matches!(
                    f["exception.cause_types"].as_str(),
                    Some("std::io::error::Error" | "core::io::error::Error")
                ));
            }
        }
    }
    let logged = hosts[&201];
    assert_eq!(logged.name, "logged transaction");
    assert_eq!(hosts[&206].name, "GET /api/probe/{id}");
    assert_eq!(attrs(&logged.attributes)["custom.operation"], "fixture");
    assert!(
        signals
            .spans
            .iter()
            .any(|(_, v)| v.name == "log error" && v.parent_span_id == logged.span_id)
    );
    let native = fs::read_to_string(app.root.path().join("parallel-logs.log")).unwrap();
    for key in ["sentry.name", "sentry.op"] {
        assert!(!native.contains(key));
    }
    for (message, status) in [
        ("linked fixture record", 201),
        ("buffered fixture record", 200),
        ("flush fixture record", 206),
    ] {
        let (_, log) = signals
            .logs
            .iter()
            .find(|(name, v)| body(v) == message && (status != 201 || name == "acceptance-app"))
            .unwrap();
        assert_eq!(log.trace_id, hosts[&status].trace_id);
        assert_eq!(log.span_id, hosts[&status].span_id);
        if status == 201 {
            let fields = attrs(&log.attributes);
            assert_eq!(fields["context.operation"], "sample");
            assert!(fields.get("context.secret").is_none());
        } else {
            assert!(native.contains(message));
        }
    }
    dependencies(c, &app.other, &signals, hosts[&202]);
}
fn dependencies(c: &Collector, other: &Collector, signals: &records::Signals, parent: &Span) {
    let children: Vec<_> = signals
        .spans
        .iter()
        .filter(|(n, v)| {
            n == "acceptance-app"
                && v.parent_span_id == parent.span_id
                && v.trace_id == parent.trace_id
        })
        .map(|(_, v)| v)
        .collect();
    let clients: Vec<_> = children
        .iter()
        .copied()
        .filter(|v| attrs(&v.attributes)["http.request.method"] == "GET")
        .collect();
    let queries: Vec<_> = children
        .iter()
        .copied()
        .filter(|v| attrs(&v.attributes).get("db.system.name").is_some())
        .collect();
    assert_eq!(clients.len(), 10);
    assert!(queries.len() >= 4 && queries.iter().any(|v| code(v) == 2));
    assert!(clients.iter().any(
        |v| v.end_time_unix_nano - v.start_time_unix_nano >= 220_000_000
            && attrs(&v.attributes)["http.response.status_code"] == 200
    ));
    for err in ["timeout", "response_body", "503"] {
        assert!(
            clients
                .iter()
                .any(|v| code(v) == 2 && attrs(&v.attributes)["error.type"] == err)
        );
    }
    assert_eq!(
        clients
            .iter()
            .flat_map(|v| &v.events)
            .filter(|e| e.name == "openrust.operation.cancelled")
            .count(),
        1
    );
    let parents = c.state().parents.clone();
    assert_eq!(parents.len(), 2);
    for h in parents {
        assert_eq!(
            h.unwrap().split('-').nth(1).unwrap(),
            hex::encode(&parent.trace_id)
        );
    }
    assert_eq!(other.state().parents, vec![None; 8]);
    for name in [
        "http.client.request.duration",
        "db.client.operation.duration",
    ] {
        assert!(signals.metrics.iter().any(|(_, m)| m.name == name));
    }
    let (_, server) = signals
        .metrics
        .iter()
        .find(|(_, m)| m.name == "http.server.request.duration")
        .unwrap();
    assert_eq!(server.unit, "s");
    let Some(metric::Data::Histogram(h)) = &server.data else {
        panic!()
    };
    assert_eq!(h.aggregation_temporality, 1);
    assert!(
        records::histogram(server)
            .iter()
            .any(|f| f["http.route"] == "/api/probe/{id}" && f["error.type"] == "500")
    );
}
