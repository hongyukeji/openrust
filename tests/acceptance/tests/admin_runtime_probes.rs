//! 在实际应用的两个 HTTP 进程中验证只读网络诊断和固定扩展命令。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "admin/grpc_fixture.rs"]
mod grpc_fixture;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
mod site;

use acceptance::{HostFile, Scratch, build, run, source};
use serde_json::{Value::Null, json};
use std::{
    net::{TcpListener, TcpStream},
    process::Command,
    thread,
    time::{Duration, Instant},
};

#[test]
fn named_runtime_probes_use_real_services_and_recheck_access() {
    let src = source();
    let _config = HostFile::edit(
        src.join("config/mod.rs"),
        &[(
            "    Ok(values)",
            r#"
    let local = env.get_utf8("ADMIN_WEB3_FIXTURE_RPC")?.unwrap();
    let offline = env.get_utf8("ADMIN_WEB3_FIXTURE_OFFLINE")?.unwrap();
    values.insert("web3".into(), serde_json::json!({"default":"local","connections":{
        "local":{"url":local,"chain_id":31337},
        "wrong-chain":{"url":local,"chain_id":31338},
        "offline":{"url":offline,"chain_id":31337},
        "internal":{"url":local,"chain_id":31337}
    }}));
    let grpc = env.get_utf8("ADMIN_GRPC_FIXTURE_RPC")?.unwrap();
    values.insert("grpc".into(), serde_json::json!({"clients":{
        "secure":{"endpoint":grpc,"interceptors":["admin-fixture-auth"]},
        "anonymous":{"endpoint":grpc}
    }}));
    Ok(values)"#,
        )],
    );
    let _pages = HostFile::edit(
        src.join("routes/web.rs"),
        &[(
            "pub fn routes(route: &mut Router) {",
            r#"
struct Networks;
impl openrust_admin::Web3Scope for Networks {
    const CONNECTIONS: &'static [&'static str] = &["local", "wrong-chain", "offline"];
}
openrust_admin::register_page!(openrust_admin::Web3Status<Networks>);
openrust_admin::register_page!(openrust_admin::VanityStatus);
openrust_admin::register_page!(openrust_admin::TinkerStatus);
struct RpcHealth;
impl openrust_admin::GrpcScope for RpcHealth {
    const CHECKS: &'static [openrust_admin::GrpcCheck] = &[
        openrust_admin::GrpcCheck { name:"ready", client:"secure", service:"ready" },
        openrust_admin::GrpcCheck { name:"stopped", client:"secure", service:"stopped" },
        openrust_admin::GrpcCheck { name:"missing", client:"secure", service:"missing" },
        openrust_admin::GrpcCheck { name:"no-auth", client:"anonymous", service:"ready" },
    ];
}
openrust_admin::register_page!(openrust_admin::GrpcStatus<RpcHealth>);
pub fn routes(route: &mut Router) {"#,
        )],
    );
    let _provider = HostFile::edit(
        src.join("app/providers/app_service_provider.rs"),
        &[(
            "fn boot(&mut self, _app: &Application) -> HttpFuture<'_, ProviderResult> {\n        Box::pin(async {\n            //",
            r#"fn boot(&mut self, _app: &Application) -> HttpFuture<'_, ProviderResult> {
        Box::pin(async {
            openrust::grpc::Grpc::clients()?.register_interceptor("admin-fixture-auth", |mut request| {
                request.metadata_mut().insert("authorization", "Bearer admin-grpc-fixture-token".parse().unwrap());
                Ok(request)
            });"#,
        )],
    );
    let exe = build(&src, &["admin"]);
    let scratch = Scratch::new("admin-runtime-probes");
    let root = scratch.path();
    let driver = match (
        std::env::var_os("REQUIRE_MYSQL"),
        std::env::var_os("REQUIRE_POSTGRES"),
    ) {
        (None, None) => "sqlite",
        (Some(_), None) => "mysql",
        (None, Some(_)) => "pgsql",
        _ => panic!("一次只用一个隔离数据库"),
    };
    let db = db::Database::new(driver, root);
    let anvil = service::Service::start(
        "ghcr.io/foundry-rs/foundry:v1.5.1",
        &[8545],
        &["anvil --host 0.0.0.0 --port 8545 --chain-id 31337 --accounts 0 --silent"],
    );
    let actual = anvil.address(8545);
    let deadline = Instant::now() + Duration::from_secs(10);
    while TcpStream::connect_timeout(&actual, Duration::from_millis(100)).is_err() {
        assert!(Instant::now() < deadline, "Anvil 没有监听夹具端口");
        thread::sleep(Duration::from_millis(50));
    }
    let pending = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let unused = pending.local_addr().unwrap();
    let grpc = grpc_fixture::HealthFixture::start();
    let cmd = || {
        let mut command = site::command(&exe, root);
        db.configure(&mut command);
        command
            .env("ADMIN_WEB3_FIXTURE_RPC", format!("http://{actual}"))
            .env(
                "ADMIN_WEB3_FIXTURE_OFFLINE",
                format!("http://{unused}/fixture-private-endpoint"),
            )
            .env("ADMIN_GRPC_FIXTURE_RPC", format!("http://{}", grpc.address))
            .env("APP_DISABLED_RUNNERS", "queue,schedule");
        command
    };
    assert!(run(cmd().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    assert!(run(cmd().args(["artisan", "admin:user", "1"]), 30).success());
    for name in ["evm:wallet:vanity", "tinker"] {
        let description = cmd()
            .args(["artisan", "help", name, "--format=json"])
            .output()
            .unwrap();
        assert!(description.status.success());
        let parsed: serde_json::Value = serde_json::from_slice(&description.stdout).unwrap();
        assert_eq!(parsed["name"], name);
        assert_eq!(parsed["implemented"], true);
    }

    let a = http::Server::launch(&mut cmd());
    let b = http::Server::launch(&mut cmd());
    let mut admin = session::Session::login(&a, "admin");
    let mut peer = session::Session::login(&b, "admin");
    let web3 = "pages/web3-status/submit";
    let available = admin
        .call("GET", "schemas/web3-status", Null, 200)
        .to_string();
    assert!(available.contains("31337") && available.contains("31338"));
    assert!(!available.contains(&actual.to_string()) && !available.contains("internal"));
    for (connection, expected) in [
        ("local", "网络 ID 匹配"),
        ("wrong-chain", "网络未通过核验"),
        ("offline", "RPC 响应超时"),
    ] {
        let confirmed = peer
            .call("POST", web3, json!({"connection":connection}), 200)
            .to_string();
        assert!(confirmed.contains(expected), "{confirmed}");
        assert!(!confirmed.contains("fixture-private-endpoint"));
    }
    admin.call("POST", web3, json!({"connection":"internal"}), 404);
    let vanity = admin.call("GET", "schemas/evm-wallet-vanity", Null, 200);
    assert!(vanity.to_string().contains("evm:wallet:vanity"));
    assert!(vanity.to_string().contains("已登记"));
    assert!(vanity.get("tool").is_none());
    admin.call("POST", "pages/evm-wallet-vanity/submit", json!({}), 404);
    let tinker = "pages/tinker-status/submit";
    assert!(
        peer.call("GET", "schemas/tinker-status", Null, 200)
            .to_string()
            .contains("已登记")
    );
    assert!(
        peer.call("POST", tinker, json!({"operation":"inspire"}), 200)
            .to_string()
            .contains("执行成功")
    );
    peer.call("POST", tinker, json!({"operation":"unsupported"}), 422);

    let rpc = "pages/grpc-status/submit";
    for (name, expected) in [
        ("ready", "可服务"),
        ("stopped", "不可服务"),
        ("missing", "服务未登记健康检查"),
        ("no-auth", "服务拒绝授权"),
    ] {
        let reply = peer.call("POST", rpc, json!({"target":name}), 200);
        assert!(
            reply[0]["items"]
                .as_array()
                .unwrap()
                .contains(&json!(["结果", expected])),
            "{reply}"
        );
        assert!(!reply.to_string().contains("grpc-fixture"));
    }
    admin.call("POST", rpc, json!({"target":"injected"}), 404);

    let mut browser = Command::new("node");
    browser
        .current_dir(&src)
        .arg("tests/admin/runtime_probes.mjs")
        .arg(format!("http://{}", a.address));
    assert!(run(&mut browser, 45).success());
    let [role]: [String; 1] = db
        .column("SELECT id FROM admin_roles WHERE name='administrator'")
        .try_into()
        .unwrap();
    db.fixture_write(&format!("DELETE FROM admin_role_permissions WHERE role_id={role} AND ability IN ('admin.pages.web3-status.submit','admin.pages.grpc-status.submit','admin.pages.tinker-status.submit','admin.pages.evm-wallet-vanity.view')"));
    for actor in [&mut admin, &mut peer] {
        actor.call("POST", web3, json!({"connection":"local"}), 403);
        actor.call("POST", tinker, json!({"operation":"inspire"}), 403);
        actor.call("POST", rpc, json!({"target":"ready"}), 403);
        actor.call("GET", "schemas/evm-wallet-vanity", Null, 403);
    }
}
