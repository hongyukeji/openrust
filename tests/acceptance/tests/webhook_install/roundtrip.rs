//! 基于已发布的应用配置注册处理器，验证凭据仅在需要它的进程中可见。
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
const SPATIE: &str = "FIXTURE_INSTALLED_SPATIE_SECRET";
const STANDARD_KEY: &str = "FIXTURE_INSTALLED_STANDARD_SECRET";
const PRODUCER: &str = "producer-only-not-the-signing-secret";
fn patch(app: &App) {
    let provider = "app/providers/installed_webhooks.rs";
    fs::copy(
        source().join("tests/support/webhooks/installed_roundtrip.rs"),
        app.dir.join(provider),
    )
    .unwrap();
    app.append(
        "app/providers/mod.rs",
        "\npub(crate) mod installed_webhooks;\n",
    );
    let edit = |file: &str, from: &str, to: &str| replace(&app.dir.join(file), from, to);
    edit(
        "bootstrap/providers.rs",
        "vec![Box::new(AppServiceProvider)]",
        "vec![Box::new(AppServiceProvider), Box::new(crate::app::providers::installed_webhooks::InstalledWebhookProvider)]",
    );
    edit(
        "bootstrap/app.rs",
        ".with_middleware(|middleware, _| {\n",
        ".with_middleware(|middleware, _| {\n            middleware.append(std::sync::Arc::new(crate::app::providers::installed_webhooks::AwaitShutdownRelease));\n",
    );
    edit(
        "bootstrap/app.rs",
        "    Application::configure()",
        "    Application::configure()\n        .with_artisan_commands(crate::app::providers::installed_webhooks::commands)",
    );
    edit(
        "routes/api.rs",
        "pub fn routes(route: &mut Router) {",
        "pub fn routes(route: &mut Router) -> Result<(), openrust::routing::RoutingError> {",
    );
    edit(
        "routes/api.rs",
        r#"    route.get("/", ApiController::index);"#,
        r#"    route.get("/", ApiController::index);
    crate::app::providers::installed_webhooks::routes(route)"#,
    );
    app.append("config/webhook_client.rs", include_str!("client.rs.stub"));
    edit(
        "config/mod.rs",
        "mod view;",
        "mod view;\nmod webhook_client;\nmod webhook_server;",
    );
    edit(
        "config/mod.rs",
        r#"        ("app".to_owned(), app.config),"#,
        r#"        ("app".to_owned(), app.config),
        ("webhook-client".to_owned(), webhook_client::installed_fixture(env)?),
        ("webhook-server".to_owned(), webhook_server::load(env)?),"#,
    );
    output(
        Command::new(env::var_os("RUSTFMT").unwrap_or_else(|| "rustfmt".into()))
            .current_dir(&app.dir)
            .args([
                "--edition",
                "2024",
                "--config",
                "skip_children=true",
                provider,
                "bootstrap/app.rs",
                "bootstrap/providers.rs",
                "routes/api.rs",
                "config/mod.rs",
                "config/webhook_client.rs",
            ]),
        true,
        30,
    );
}
fn random() -> [u8; 24] {
    let mut bytes = [0; 24];
    getrandom::fill(&mut bytes).unwrap();
    bytes
}
fn parse(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}
pub(super) fn verify(app: &App) {
    app.cli(&["config:clear"]);
    app.cli(&["route:clear"]);
    patch(app);
    app.build();
    let file = app.dir.join("installed-worker-receipts.jsonl");
    let spatie = hex::encode(random());
    let standard = format!("whsec_{}", STANDARD.encode(random()));
    let check = |s: &str| {
        for key in [spatie.as_str(), standard.as_str(), PRODUCER] {
            assert!(!s.contains(key), "发现明文凭据");
        }
    };
    let unsigned = || {
        let mut cmd = app.cmd();
        cmd.env("FIXTURE_INSTALLED_PORT", app.port.to_string())
            .env("FIXTURE_INSTALLED_RECEIPTS", &file)
            .env_remove(SPATIE)
            .env_remove(STANDARD_KEY);
        cmd
    };
    let signed = || {
        let mut cmd = unsigned();
        cmd.env(SPATIE, &spatie).env(STANDARD_KEY, &standard);
        cmd
    };
    let producer = |args: &[&str]| {
        output(
            unsigned().env(SPATIE, PRODUCER).arg("artisan").args(args),
            true,
            240,
        )
    };
    let worker = |queue: &str, mut cmd: Command| {
        output(
            cmd.args([
                "artisan",
                "queue:work",
                "database",
                &format!("--queue={queue}"),
                "--once",
            ]),
            true,
            240,
        );
    };
    let scalar = |query: &str| {
        let [value]: [String; 1] = app.db.column(query).try_into().unwrap();
        value
    };
    let calls = || {
        scalar("SELECT COUNT(*) FROM webhook_calls")
            .parse::<usize>()
            .unwrap()
    };
    let empty = || {
        for table in ["jobs", "failed_jobs"] {
            assert_eq!(scalar(&format!("SELECT COUNT(*) FROM {table}")), "0");
        }
    };
    let receive = |protocol: &str, key: &str, observed: &mut Vec<Value>| {
        let incoming = scalar("SELECT payload FROM jobs WHERE queue='installed-receive'");
        check(&incoming);
        let data = &parse(&incoming)["data"];
        let receipt = data["id"].as_str().unwrap();
        assert!(
            regex::Regex::new("^[0-9a-f-]{36}$")
                .unwrap()
                .is_match(receipt)
        );
        assert_eq!(data["profile"], protocol);
        assert_eq!(data["scope"], "installed-webhooks");
        let processed = |op: &str| {
            scalar(&format!(
                "SELECT COUNT(*) FROM webhook_calls WHERE id='{receipt}' AND processed_at IS {op}NULL"
            ))
        };
        assert_eq!(processed(""), "1");
        worker("installed-receive", unsigned());
        observed.push(
            json!({"id":receipt,"name":protocol,"body":json!({"key":key}).to_string().as_bytes()}),
        );
        assert_eq!(
            fs::read_to_string(&file)
                .unwrap()
                .lines()
                .map(parse)
                .collect::<Vec<_>>(),
            *observed
        );
        assert_eq!(processed("NOT "), "1");
    };
    let pattern = regex::Regex::new("^[0-9a-f]{64}$").unwrap();
    let mut observed = Vec::new();
    for phase in ["uncached", "cached"] {
        if phase == "cached" {
            producer(&["config:cache"]);
            producer(&["route:cache"]);
            let data = fs::read_to_string(&app.config).unwrap();
            assert!(data.contains(SPATIE) && data.contains(STANDARD_KEY));
            check(&data);
        }
        let server = Live::start(app, &mut signed());
        let bad = http::request(
            ([127, 0, 0, 1], app.port).into(),
            "POST",
            "/api/installed-webhooks/spatie",
            "*/*",
            [("Content-Type", "application/json"), ("Signature", "bad")],
            "{}",
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(bad.status(), 500);
        assert_eq!(calls(), observed.len());
        for protocol in ["spatie", "standard"] {
            let key = format!("{phase}-{protocol}");
            let delivery = producer(&["webhooks:installed-send", protocol, &key]);
            let id = delivery.trim();
            assert!(pattern.is_match(id));
            let outgoing = scalar("SELECT payload FROM jobs WHERE queue='installed-send'");
            assert_eq!(parse(&outgoing)["data"], id);
            check(&outgoing);
            let snapshot = scalar(&format!(
                "SELECT snapshot FROM webhook_deliveries WHERE id='{id}'"
            ));
            assert_eq!(parse(&snapshot)["credential"], protocol);
            check(&snapshot);
            assert_eq!(calls(), observed.len());
            worker("installed-send", signed());
            assert_eq!(
                scalar(&format!(
                    "SELECT state FROM webhook_deliveries WHERE id='{id}'"
                )),
                "succeeded"
            );
            receive(protocol, &key, &mut observed);
        }
        server.stop();
        empty();
    }
    live::drain(app, &mut signed(), &spatie);
    receive("spatie", "shutdown", &mut observed);
    empty();
}
