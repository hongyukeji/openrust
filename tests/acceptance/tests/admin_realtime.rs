//! 实际 Reverb 与 WebSocket 订阅。管理入口仅读取连接数量，撤销权限后拒绝查询。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;

use acceptance::{HostFile, Scratch, build, run, source};
use serde_json::{Value, Value::Null, json};
use session::Session;
use std::{
    net::{TcpListener, TcpStream},
    time::Duration,
};

const PAGE: &str = "schemas/realtime-status";

#[test]
fn reports_reverb_connections_and_opens_chat() {
    let src = source();
    let _web = HostFile::edit(
        src.join("routes/web.rs"),
        &[(
            "pub fn routes(route: &mut Router) {",
            r#"openrust_admin::register_page!(openrust_admin::RealtimeStatus);
        pub fn routes(route: &mut Router) {"#,
        )],
    );
    let bin = build(&src, &["admin"]);
    let scratch = Scratch::new("admin-realtime");
    let root = scratch.path();
    let driver = match (
        std::env::var_os("REQUIRE_POSTGRES"),
        std::env::var_os("REQUIRE_MYSQL"),
    ) {
        (Some(_), None) => "pgsql",
        (None, Some(_)) => "mysql",
        (None, None) => "sqlite",
        _ => panic!("一次只使用一个隔离数据库"),
    };
    let db = db::Database::new(driver, root);
    let available = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = available.local_addr().unwrap();
    drop(available);
    let command = || {
        let mut cmd = site::command(&bin, root);
        db.configure(&mut cmd);
        cmd.envs([
            ("BROADCAST_CONNECTION", "reverb"),
            ("REVERB_ENABLED", "false"),
            ("REVERB_APP_ID", "678"),
            ("REVERB_APP_KEY", "local-realtime-probe"),
            ("REVERB_APP_SECRET", "local-realtime-secret"),
            ("REVERB_HOST", "127.0.0.1"),
            ("REVERB_SERVER_HOST", "127.0.0.1"),
            ("REVERB_SCHEME", "http"),
            ("REVERB_SCALING_ENABLED", "false"),
            ("NO_PROXY", "127.0.0.1,localhost"),
            ("no_proxy", "127.0.0.1,localhost"),
        ])
        .env("REVERB_SERVER_PORT", address.port().to_string())
        .env("REVERB_PORT", address.port().to_string());
        cmd
    };
    assert!(run(command().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    for (name, email) in [
        ("Writer", "writer@example.test"),
        ("Observer", "observer@example.test"),
    ] {
        db.fixture_write(&format!(
            "INSERT INTO users(name,email,password) SELECT '{name}','{email}',password FROM users WHERE id=1"
        ));
    }
    for user in ["1", "2", "3"] {
        assert!(run(command().args(["artisan", "admin:user", user]), 30).success());
    }

    let app = http::Server::launch(&mut command());
    let mut admin = Session::login(&app, "admin");
    let offline = admin.call("GET", PAGE, Null, 200);
    assert!(offline.to_string().contains("Reverb 连接失败"));
    let read = |session: &mut Session<'_>, value: &str| {
        let response = session.call("GET", PAGE, Null, 200);
        assert_eq!(response["blocks"][1]["value"], value);
        assert!(!response.to_string().contains("local-realtime-secret"));
        assert!(!response.to_string().contains("local-realtime-probe"));
    };
    let reverb = http::Server::launch(command().env("REVERB_ENABLED", "true"));
    let mut peer = Session::login(&reverb, "admin");
    read(&mut peer, "0");
    let connect = || {
        let tcp = TcpStream::connect(address).unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
        tcp.set_write_timeout(Some(Duration::from_secs(4))).unwrap();
        let (mut socket, _) =
            tungstenite::client(format!("ws://{address}/app/local-realtime-probe"), tcp).unwrap();
        let connected: Value =
            serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(connected["event"], "pusher:connection_established");
        socket
            .send(tungstenite::Message::Text(
                json!({"event":"pusher:subscribe","data":{"channel":"release-fixture"}})
                    .to_string()
                    .into(),
            ))
            .unwrap();
        let subscribed: Value =
            serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(
            subscribed["event"],
            "pusher_internal:subscription_succeeded"
        );
        socket
    };
    let first = connect();
    read(&mut admin, "1");
    let second = connect();
    read(&mut peer, "2");
    drop(first);
    let start = std::time::Instant::now();
    loop {
        let result = admin.call("GET", PAGE, Null, 200);
        if result["blocks"][1]["value"] == "1" {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(30));
    }
    drop(second);
    let role = db.column("SELECT id FROM admin_roles WHERE name='administrator'");
    db.fixture_write(&format!(
        "DELETE FROM admin_role_permissions WHERE role_id={} AND ability='admin.pages.realtime-status.view'",role[0]
    ));
    admin.call("GET", PAGE, Null, 403);
    peer.call("GET", PAGE, Null, 403);
    chat(&src, &app, &reverb, &admin, address);
    drop(reverb);
    let stored = chat_request(&admin, "GET", "/chat/messages/direct/2", Null, 200);
    assert_eq!(stored["messages"][0]["body"], "Private fixture text");
    let offline = chat_request(
        &admin,
        "POST",
        "/chat/messages/direct/2",
        json!({"body":"While offline"}),
        201,
    );
    assert_eq!(offline["realtime"], false);
    let restored = http::Server::launch(command().env("REVERB_ENABLED", "true"));
    let reader = Session::login(&restored, "writer");
    let history = chat_request(&reader, "GET", "/chat/messages/direct/1", Null, 200);
    assert_eq!(history["messages"][0]["body"], "Private fixture text");
    assert_eq!(history["messages"][1]["body"], "While offline");
}

fn chat_request(
    session: &Session<'_>,
    method: &str,
    path: &str,
    input: Value,
    expected: u16,
) -> Value {
    let cookie = session
        .cookies
        .values()
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    let data = input.to_string();
    let reply = session.server.send_body(
        method,
        path,
        "application/json",
        [
            ("Cookie", cookie.as_str()),
            ("X-CSRF-TOKEN", session.token.as_str()),
            ("Content-Type", "application/json"),
        ],
        if method == "GET" { "" } else { &data },
    );
    assert_eq!(reply.status(), expected, "{}", reply.body);
    serde_json::from_str(&reply.body).unwrap()
}

fn chat(
    src: &std::path::Path,
    app: &http::Server,
    reverb: &http::Server,
    actor: &Session<'_>,
    address: std::net::SocketAddr,
) {
    let writer = Session::login(reverb, "writer");
    let observer = Session::login(app, "observer");
    let unauthenticated = app.send("GET", "/chat/messages/direct/1", "application/json", None);
    assert_eq!(unauthenticated.status(), 401);
    let tcp = TcpStream::connect(address).unwrap();
    tcp.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let (mut socket, _) =
        tungstenite::client(format!("ws://{address}/app/local-realtime-probe"), tcp).unwrap();
    let read = |socket: &mut tungstenite::WebSocket<TcpStream>| -> Value {
        serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap()
    };
    let data: Value = serde_json::from_str(read(&mut socket)["data"].as_str().unwrap()).unwrap();
    let channel = "private-chat.users.2";
    let input = json!({"channel_name":channel,"socket_id":data["socket_id"]});
    chat_request(
        &observer,
        "POST",
        "/chat/broadcasting/auth",
        input.clone(),
        403,
    );
    let authorized = chat_request(&writer, "POST", "/chat/broadcasting/auth", input, 200);
    socket
        .send(tungstenite::Message::Text(
            json!({
                "event":"pusher:subscribe","data":{"channel":channel,"auth":authorized["auth"]}
            })
            .to_string()
            .into(),
        ))
        .unwrap();
    assert_eq!(
        read(&mut socket)["event"],
        "pusher_internal:subscription_succeeded"
    );
    let sent = chat_request(
        actor,
        "POST",
        "/chat/messages/direct/2",
        json!({"body":"Private fixture text"}),
        201,
    );
    assert_eq!(sent["realtime"], true);
    let signal = read(&mut socket);
    assert_eq!(signal["event"], "chat.message.created");
    assert!(!signal.to_string().contains("Private fixture text"));
    let own = chat_request(&writer, "GET", "/chat/messages/direct/1", Null, 200);
    assert_eq!(own["messages"][0]["body"], "Private fixture text");
    let other = chat_request(&observer, "GET", "/chat/messages/direct/1", Null, 200);
    assert_eq!(other["messages"], json!([]));
    let mut browser = std::process::Command::new("node");
    browser
        .current_dir(src)
        .arg("tests/admin/realtime.mjs")
        .arg(format!("http://{}", reverb.address));
    assert!(run(&mut browser, 60).success());
}
