//! 复用 OpenRust 自己的 AI 和网关 HTTP 入口，第三方由本机协议夹具替代。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/http_fixture.rs"]
pub mod fixture;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
mod site;

use acceptance::{HostFile, Scratch, build, run, source};
use serde_json::{Value, json};
use std::process::Command;

#[test]
fn admin_ai_reports_routes_usage_and_failures_from_existing_gateway() {
    let src = source();
    let _config = HostFile::edit(
        src.join("config/mod.rs"),
        &[(
            r#"    Ok(values)"#,
            r#"
    use serde_json::json;
    let upstream = env.get_utf8("AI_OPS_FIXTURE_URL")?.unwrap();
    values.insert("ai".to_owned(), json!({
        "default":"primary",
        "providers":{
            "primary":{"driver":"openai","url":format!("{upstream}/v1"),"key_env":"AI_OPS_PROVIDER_KEY","models":{"text":{"default":"fixture-openai"}}},
            "cloud":{"driver":"bedrock","region":"us-east-1","url":upstream,"key_env":"AI_OPS_BEDROCK_KEY","use_default_credential_provider":false,"models":{"text":{"default":"fixture-anthropic"}}}
        }
    }));
    let enabled = env.get_utf8("AI_OPS_GATEWAY")? != Some("false");
    let usage = enabled && env.get_utf8("AI_OPS_USAGE")? != Some("false");
    let billing = usage && env.get_utf8("AI_OPS_BILLING")? == Some("true");
    values.insert("ai_gateway".to_owned(), json!({
        "enabled":enabled,
        "models":{
            "general":{"provider":"primary","model":"fixture-openai"},
            "aws":{"provider":"cloud","model":"fixture-anthropic"}
        },
        "groups":{"fixtures":{"models":["general","aws"],
            "quota":usage.then(|| json!({"output_tokens_per_day":100,"max_output_tokens":32})),
            "budget":billing.then(|| json!({"currency":"USD","daily_limit":"10","max_output_tokens":32}))}},
        "keys":{"operator":{"key_env":"AI_OPS_GATEWAY_KEY","group":"fixtures"}},
        "usage":{"enabled":usage},
        "billing":{
            "enabled":billing,"version":"operations-fixture",
            "upstream":{
                "primary":{"fixture-openai":{"currency":"USD","input":"1","output":"2","input_token_limit":4096}},
                "cloud":{"fixture-anthropic":{"currency":"USD","input":"1","output":"2","input_token_limit":4096}}
            },
            "downstream":{
                "general":{"currency":"USD","input":"2","output":"4"},
                "aws":{"currency":"USD","input":"2","output":"4"}
            }
        }
    }));
    Ok(values)"#,
        )],
    );
    let _pages = HostFile::edit(
        src.join("routes/web.rs"),
        &[(
            "pub fn routes(route: &mut Router) {",
            r#"
openrust_admin::register_page!(openrust_admin::AiProviders);
openrust_admin::register_page!(openrust_admin::AiGatewayStatus);
pub fn routes(route: &mut Router) {"#,
        )],
    );
    let exe = build(&src, &["admin"]);
    let scratch = Scratch::new("admin-ai");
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
    let remote = fixture::Fixture::new();
    let app = || {
        let mut command = site::command(&exe, root);
        db.configure(&mut command);
        command.env("AI_OPS_FIXTURE_URL", remote.url()).envs([
            ("AI_OPS_PROVIDER_KEY", "provider-fixture-secret"),
            ("AI_OPS_BEDROCK_KEY", "bedrock-fixture-secret"),
            ("AI_OPS_GATEWAY_KEY", "gateway-fixture-secret"),
            ("AI_OPS_GATEWAY", "true"),
            ("AI_OPS_BILLING", "false"),
            ("AI_OPS_USAGE", "true"),
            ("AWS_EC2_METADATA_DISABLED", "true"),
            ("APP_DISABLED_RUNNERS", "queue,schedule"),
            ("TELESCOPE_ENABLED", "false"),
        ]);
        command
    };
    assert!(run(app().args(["artisan", "migrate", "--force"]), 60).success());
    db.fixture_write(site::ACCOUNT);
    assert!(run(app().args(["artisan", "admin:user", "1"]), 30).success());
    let a = http::Server::launch(&mut app());
    let b = http::Server::launch(&mut app());
    let mut operator = session::Session::login(&a, "admin");
    let providers = "schemas/ai-providers";
    let gateway = "schemas/ai-gateway";
    let service = operator
        .call("GET", providers, Value::Null, 200)
        .to_string();
    assert!(service.contains("primary") && service.contains("fixture-openai"));
    assert!(service.contains("cloud") && service.contains("fixture-anthropic"));
    for value in [
        remote.url().as_str(),
        "provider-fixture-secret",
        "bedrock-fixture-secret",
    ] {
        assert!(!service.contains(value));
    }
    let gateway_page = operator.call("GET", gateway, Value::Null, 200).to_string();
    assert!(gateway_page.contains("每日 100 输出 Token · 单次 32 输出 Token"));
    assert!(gateway_page.contains("primary / fixture-openai"));
    assert!(gateway_page.contains("cloud / fixture-anthropic"));

    let openai = fixture::Reply::json(
        json!({"id":"chat-fake","model":"fixture-openai","created":123,
        "object":"chat.completion","choices":[{"index":0,"message":{"content":"First","role":"assistant"},"finish_reason":"stop"}],
        "usage":{"prompt_tokens":3,"completion_tokens":4,"total_tokens":7}}),
    );
    let bedrock = fixture::Reply::json(
        json!({"output":{"message":{"role":"assistant","content":[{"text":"Second"}]}},
        "stopReason":"end_turn","usage":{"inputTokens":5,"outputTokens":6,"totalTokens":11},"metrics":{"latencyMs":1}}),
    );
    let rejected = fixture::Reply {
        code: 400,
        ..fixture::Reply::json(
            json!({"error":{"message":"Never expose upstream-fixture-secret","type":"invalid_request_error"}}),
        )
    };
    let (_, seen) = remote.exchange(&[openai.clone(), bedrock, rejected], || {
        assert_eq!(call(&a, "general", 200).status(), 200);
        assert_eq!(call(&b, "aws", 16).status(), 200);
        assert_eq!(call(&a, "general", 16).status(), 400);
    });
    assert_eq!(seen.len(), 3);
    assert_eq!(seen[0].uri, "/v1/chat/completions");
    let sent: Value = serde_json::from_slice(&seen[0].body).unwrap();
    assert_eq!(sent["max_tokens"], 32);
    assert!(seen[1].uri.starts_with("/model/") && seen[1].uri.ends_with("/converse"));
    assert_eq!(seen[2].uri, "/v1/chat/completions");

    let mut reader = session::Session::login(&b, "admin");
    let observed = reader.call("GET", gateway, Value::Null, 200).to_string();
    for text in ["HTTP 400", "输入 5", "输出 6", "输入 3", "输出 4"] {
        assert!(observed.contains(text), "{text}: {observed}");
    }
    for secret in [
        "provider-fixture-secret",
        "gateway-fixture-secret",
        "upstream-fixture-secret",
        "bedrock-fixture-secret",
        "operator fixture prompt",
    ] {
        assert!(!observed.contains(secret));
    }
    let mut migrate = app();
    assert!(
        run(
            migrate
                .env("AI_OPS_BILLING", "true")
                .args(["artisan", "migrate", "--force"]),
            60
        )
        .success()
    );
    let billed = http::Server::launch(app().env("AI_OPS_BILLING", "true"));
    let (_, billed_calls) = remote.exchange(&[openai], || {
        let reply = call(&billed, "general", 16);
        assert_eq!(reply.status(), 200, "{}", reply.body);
    });
    assert_eq!(billed_calls.len(), 1);
    let billed_page =
        session::Session::login(&billed, "admin").call("GET", gateway, Value::Null, 200);
    assert!(billed_page.to_string().contains("每日预算 10 USD"));
    let booked = app()
        .env("AI_OPS_BILLING", "true")
        .args(["artisan", "ai:gateway:usage:list", "--billing", "--limit=1"])
        .output()
        .unwrap();
    assert!(
        booked.status.success(),
        "{}",
        String::from_utf8_lossy(&booked.stderr)
    );
    let booked: Value = serde_json::from_slice(&booked.stdout).unwrap();
    assert!(!booked["charges"].as_array().unwrap().is_empty());
    let disabled = http::Server::launch(app().env("AI_OPS_GATEWAY", "false"));
    let disabled_page =
        session::Session::login(&disabled, "admin").call("GET", gateway, Value::Null, 200);
    assert!(disabled_page.to_string().contains("AI 网关未启用"));
    assert_eq!(call(&disabled, "general", 16).status(), 404);

    let no_usage = http::Server::launch(app().env("AI_OPS_USAGE", "false"));
    let page = session::Session::login(&no_usage, "admin").call("GET", gateway, Value::Null, 200);
    let items = page["blocks"][0]["items"].as_array().unwrap();
    assert!(items.contains(&json!(["用量记录", "未启用"])));
    assert!(!page.to_string().contains("最近请求"));

    let mut chrome = Command::new("node");
    chrome
        .current_dir(&src)
        .arg("tests/admin/ai_operations.mjs")
        .arg(format!("http://{}", a.address));
    assert!(run(&mut chrome, 30).success());

    let [role]: [String; 1] = db
        .column("SELECT id FROM admin_roles WHERE name='administrator'")
        .try_into()
        .unwrap();
    for name in ["ai-gateway", "ai-providers"] {
        db.fixture_write(&format!("DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='admin.pages.{name}.view'"));
        reader.call("GET", &format!("schemas/{name}"), Value::Null, 403);
        operator.call("GET", &format!("schemas/{name}"), Value::Null, 403);
    }
}

fn call(server: &http::Server, model: &str, limit: usize) -> http::Reply {
    server.send_body("POST", "/v1/chat/completions", "application/json",
        [("Content-Type","application/json"),("Authorization","Bearer gateway-fixture-secret")],
        &json!({"model":model,"max_tokens":limit,"messages":[{"role":"user","content":"operator fixture prompt"}]}).to_string())
}
