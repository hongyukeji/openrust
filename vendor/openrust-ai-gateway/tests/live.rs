use std::{error::Error, fs, time::Duration};

use openrust::{database::DatabaseManager, http::Body, testing::TestApp};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};

#[tokio::test]
async fn live_credit_rejections_settle_without_pending_calls()
-> Result<(), Box<dyn Error + Send + Sync>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let upstream = tokio::spawn(async move {
        for status in [402, 429] {
            let (socket, _) = timeout(Duration::from_secs(10), listener.accept()).await??;
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await?;
            assert_eq!(line.trim_end(), "POST /v1/live/sessions HTTP/1.1");
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await?, 0);
                if line == "\r\n" {
                    break;
                }
            }
            let body =
                r#"{"error":{"code":"insufficient_quota","message":"private upstream details"}}"#;
            socket
                .get_mut()
                .write_all(
                    format!(
                        "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await?;
        }
        Ok::<_, Box<dyn Error + Send + Sync>>(())
    });

    let mut app = TestApp::create(|builder| {
        let mut providers = openrust_ai::package_providers();
        providers.extend(openrust_ai_gateway::package_providers());
        builder.with_providers(providers).with_config(|base, env| {
            let mut ai = openrust_ai::default_config(env)?;
            ai["providers"]["openai"]["live"] = "openai".into();
            let mut gateway = openrust_ai_gateway::default_config(env)?;
            gateway["models"] = json!({"public":{"provider":"openai","model":"private","endpoints":["live"]}});
            gateway["keys"] = json!({"caller":{"key_env":"CALLER_KEY","models":["public"]}});
            gateway["usage"] = json!({"enabled":true,"connection":"fixture"});
            Ok([
                ("app".into(), json!({"locale":"en","fallback_locale":"en"})),
                ("ai".into(), ai),
                ("ai_gateway".into(), gateway),
                ("database".into(), json!({
                    "default":"fixture",
                    "connections":{"fixture":{"driver":"sqlite","database":base.join("live.sqlite")}}
                })),
            ].into())
        })
    })?;
    fs::write(
        app.root().join(".env.testing"),
        format!(
            "AI_GATEWAY_ENABLED=true\nOPENAI_URL=http://{address}/v1\nOPENAI_API_KEY=fixture-upstream\nCALLER_KEY=fixture-caller\n"
        ),
    )?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await?
        .connection(Some("fixture"))?;
    for (upstream_status, public_status) in [(402, 502), (429, 429)] {
        let response = app.call(
            http::Request::post("/v1/live")
                .header("authorization", "Bearer fixture-caller")
                .header("content-type", "application/json")
                .body(Body::from(json!({"sdp":"v=0\r\ns=offer\r\n","session":{"model":"public","type":"realtime"}}).to_string()))?,
        ).await?;
        assert_eq!(response.status().as_u16(), public_status);
        let body = response.json::<Value>()?;
        assert_eq!(body["error"]["code"], "upstream_error");
        assert!(!body.to_string().contains("private upstream details"));
        assert_eq!(db.table("ai_gateway_live_calls").count("*").await?, 0);
        assert_eq!(
            db.table("ai_gateway_usage")
                .r#where("status", "=", i64::from(upstream_status))
                .r#where("outcome", "=", "upstream_error")
                .where_not_null("finished_at")
                .count("*")
                .await?,
            1
        );
    }
    upstream.await??;
    Ok(())
}
