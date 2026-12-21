//! 仅在断网容器内绑定回环 443，不修改宿主 DNS 或系统证书。
use super::{
    App, child,
    http::Server,
    records::{self, PRIVATE, Record, attrs, body},
};
use rustls::{
    ServerConfig, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream, ToSocketAddrs},
    path::PathBuf,
    process::Command,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
const REGIONS: [(&str, &str); 4] = [
    ("us", "otlp.nr-data.net"),
    ("eu", "otlp.eu01.nr-data.net"),
    ("jp", "otlp.jp.nr-data.net"),
    ("us-gov", "gov-otlp.nr-data.net"),
];
const CUSTOM: &str = "otlp-collector.fixture.test";
const WRONG: &str = "wrong-name.fixture.test";
type Shared = Arc<Mutex<State>>;
#[derive(Default)]
struct State {
    observed: Vec<(String, String)>,
    records: Vec<Record>,
    redirect: bool,
    stop: bool,
}
fn receive(stream: TcpStream, cfg: Arc<ServerConfig>, state: Shared) {
    stream
        .set_read_timeout(Some(Duration::from_secs(6)))
        .unwrap();
    let mut tls = StreamOwned::new(ServerConnection::new(cfg).unwrap(), stream);
    while tls.conn.is_handshaking() {
        if tls.conn.complete_io(&mut tls.sock).is_err() {
            return;
        }
    }
    let mut raw = vec![];
    let mut buf = [0; 8192];
    let (path, headers, start) = loop {
        let n = tls.read(&mut buf).unwrap();
        assert!(n > 0 && raw.len() < 32768);
        raw.extend_from_slice(&buf[..n]);
        let mut fields = [httparse::EMPTY_HEADER; 64];
        let mut req = httparse::Request::new(&mut fields);
        if let httparse::Status::Complete(start) = req.parse(&raw).unwrap() {
            assert_eq!(req.method, Some("POST"));
            let mut headers = BTreeMap::new();
            for h in req.headers {
                let name = h.name.to_lowercase();
                let old = headers.insert(
                    name.clone(),
                    std::str::from_utf8(h.value).unwrap().to_owned(),
                );
                if name == "api-key" || name == "host" {
                    assert!(old.is_none());
                }
            }
            break (req.path.unwrap().to_owned(), headers, start);
        }
    };
    let mut headers = headers;
    let host = headers["host"].clone();
    assert_eq!(tls.conn.server_name(), Some(host.as_str()));
    let key = headers.remove("api-key");
    assert!(if host == CUSTOM {
        key.is_none()
    } else {
        key.as_deref() == Some("private-license")
    });
    let len: usize = headers["content-length"].parse().unwrap();
    assert!(len <= 999_999);
    let mut bytes = raw.split_off(start);
    assert!(bytes.len() <= len);
    let offset = bytes.len();
    bytes.resize(len, 0);
    tls.read_exact(&mut bytes[offset..]).unwrap();
    let redirect = {
        let mut state = state.lock().unwrap();
        state.observed.push((host, path.clone()));
        let redirect = state.redirect && path == "/v1/traces";
        state.records.push(Record {
            path,
            headers,
            bytes,
            status: if redirect { 302 } else { 200 },
        });
        redirect
    };
    if redirect {
        write!(tls,"HTTP/1.0 302 Found\r\nLocation: https://{CUSTOM}/redirected\r\nContent-Length: 0\r\n\r\n").unwrap();
    } else {
        tls.write_all(
            b"HTTP/1.0 200 OK\r\nContent-Type: application/x-protobuf\r\nContent-Length: 0\r\n\r\n",
        )
        .unwrap();
    }
    tls.conn.send_close_notify();
    let _ = tls.flush();
}
fn file(key: &str) -> PathBuf {
    fs::canonicalize(env::var_os(key).expect("须提供独立 TLS 夹具证书")).unwrap()
}
fn launch() -> (Shared, thread::JoinHandle<()>) {
    for host in REGIONS.iter().map(|v| v.1).chain([CUSTOM, WRONG]) {
        let addrs: Vec<_> = (host, 443).to_socket_addrs().unwrap().collect();
        assert!(
            !addrs.is_empty() && addrs.iter().all(|v| v.ip().is_loopback()),
            "域名必须只解析到回环地址"
        );
    }
    let certs = CertificateDer::pem_file_iter(file("TEST_OTLP_CERT"))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let key = PrivateKeyDer::from_pem_file(file("TEST_OTLP_KEY")).unwrap();
    let cfg = Arc::new(
        ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .unwrap(),
    );
    let state = Shared::default();
    let thread_state = state.clone();
    let listener = TcpListener::bind("127.0.0.1:443").unwrap();
    let handle = thread::spawn(move || {
        let mut handlers = vec![];
        for conn in listener.incoming() {
            if thread_state.lock().unwrap().stop {
                break;
            }
            let cfg = cfg.clone();
            let state = thread_state.clone();
            handlers.push(thread::spawn(move || receive(conn.unwrap(), cfg, state)));
        }
        for h in handlers {
            h.join().unwrap();
        }
    });
    (state, handle)
}
fn command(app: &App) -> Command {
    let mut cmd = Command::new(&app.binary);
    let root = app.root.path();
    cmd.env_clear()
        .current_dir(root)
        .env("PATH", env::var_os("PATH").unwrap())
        .env("TMPDIR", root)
        .env("SSL_CERT_FILE", file("TEST_OTLP_CA"))
        .env("APP_BASE_PATH", root)
        .env("APP_CONFIG_CACHE", root.join("config.json"))
        .env("APP_ROUTES_CACHE", root.join("routes.json"))
        .envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "false"),
            ("APP_DISABLED_RUNNERS", "queue,schedule"),
            ("CACHE_STORE", "file"),
            ("SESSION_DRIVER", "array"),
            ("QUEUE_CONNECTION", "database"),
            ("NEW_RELIC_ENABLED", "true"),
            ("NEW_RELIC_LOGS_ENABLED", "true"),
            ("NEW_RELIC_LICENSE_KEY", "private-license"),
            (
                "OTEL_EXPORTER_OTLP_HEADERS",
                "api-key=private-otel-header,x-private=private-otel-header",
            ),
        ]);
    app.db.configure(&mut cmd);
    cmd
}
fn http(app: &App) {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
        .to_string();
    let configured = || {
        let mut cmd = command(app);
        cmd.env("APP_HOST", "127.0.0.1")
            .env("APP_PORT", &port)
            .env("NEW_RELIC_TEST_HTTP", "1");
        cmd
    };
    for action in ["config:cache", "route:cache"] {
        app.invoke(&mut configured(), &[action], 0);
    }
    let mut server = Server::launch(&mut configured());
    for (action, status) in [("log", 201), ("fail", 500)] {
        assert_eq!(
            server
                .send_headers(
                    "GET",
                    &format!("/api/probe/{action}"),
                    "*/*",
                    [
                        (
                            "traceparent",
                            "00-01234567890123456789012345678901-0123456789012345-01"
                        ),
                        ("Cookie", "private-cookie")
                    ]
                )
                .status(),
            status
        );
    }
    #[cfg(unix)]
    rustix::process::kill_process(
        rustix::process::Pid::from_raw(server.child.id() as i32).unwrap(),
        rustix::process::Signal::TERM,
    )
    .unwrap();
    assert!(child::wait(&mut server.child, 15).success());
}
pub(super) fn check(app: &App) {
    assert_eq!(
        env::var("TEST_OTLP_ISOLATED").as_deref(),
        Ok("loopback-only")
    );
    let (shared, thread) = launch();
    let position = || shared.lock().unwrap().observed.len();
    let expect = |start: usize, host: &str| {
        let observed: BTreeSet<_> = shared.lock().unwrap().observed[start..]
            .iter()
            .cloned()
            .collect();
        assert_eq!(
            observed,
            BTreeSet::from([
                (host.into(), "/v1/traces".into()),
                (host.into(), "/v1/metrics".into())
            ])
        );
    };
    let probe = |cmd: &mut Command| {
        app.invoke(cmd, &["telemetry:probe"], 0);
    };
    for (region, host) in REGIONS {
        let regional = || {
            let mut cmd = command(app);
            cmd.env("NEW_RELIC_REGION", region);
            cmd
        };
        app.invoke(&mut regional(), &["config:cache"], 0);
        let cache = fs::read_to_string(app.root.path().join("config.json")).unwrap();
        for pattern in PRIVATE {
            assert!(!cache.contains(*pattern));
        }
        let start = position();
        probe(&mut regional());
        expect(start, host);
        app.invoke(&mut regional(), &["config:clear"], 0);
    }
    app.invoke(&mut command(app), &["migrate", "--force"], 0);
    http(app);
    app.invoke(&mut command(app), &["telemetry:enqueue"], 0);
    app.invoke(
        &mut command(app),
        &["queue:work", "database", "--queue=telemetry", "--once"],
        0,
    );
    let signals = records::decode(&shared.lock().unwrap().records);
    assert!(
        signals
            .spans
            .iter()
            .any(|(_, s)| s.kind == 2 && attrs(&s.attributes)["http.response.status_code"] == 500)
    );
    assert!(
        signals
            .spans
            .iter()
            .any(|(_, s)| s.name == "artisan telemetry:probe")
    );
    assert!(
        signals
            .spans
            .iter()
            .any(|(_, s)| s.kind == 5 && attrs(&s.attributes)["queue.result"] == "success")
    );
    assert!(
        signals
            .metrics
            .iter()
            .any(|(_, m)| m.name == "queue.job.duration")
    );
    assert!(
        signals
            .logs
            .iter()
            .any(|(_, l)| body(l) == "linked fixture record" && !l.trace_id.is_empty())
    );
    app.invoke(&mut command(app), &["config:clear"], 0);
    let start = position();
    probe(command(app).env("NEW_RELIC_COLLECTOR_ENDPOINT", format!("https://{CUSTOM}")));
    expect(start, CUSTOM);
    shared.lock().unwrap().redirect = true;
    let start = position();
    probe(&mut command(app));
    expect(start, REGIONS[0].1);
    shared.lock().unwrap().redirect = false;
    let start = position();
    probe(command(app).env("SSL_CERT_FILE", file("TEST_OTLP_OTHER_CA")));
    probe(command(app).env("NEW_RELIC_COLLECTOR_ENDPOINT", format!("https://{WRONG}")));
    shared.lock().unwrap().stop = true;
    TcpStream::connect("127.0.0.1:443").unwrap();
    thread.join().unwrap();
    assert_eq!(position(), start);
}
