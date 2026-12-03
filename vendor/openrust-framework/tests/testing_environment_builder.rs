use std::{path::Path, sync::Arc};

use openrust::{
    Application,
    config::{ConfigError, Env, Environment, Value},
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    http::Json,
    routing::Router,
    support::facades::{Config, Crypt},
    testing::MakesHttpRequests,
};
use serde_json::json;

fn load(
    _: &Path,
    env: &Environment,
) -> Result<std::collections::BTreeMap<String, Value>, ConfigError> {
    Ok([
        (
            "app".into(),
            json!({
                "name": env.get_utf8("PROBE_NAME")?,
                "env": env.get_utf8("APP_ENV")?.unwrap_or("local"),
                "locale": "en",
                "url": "http://localhost",
                "key": env.get_utf8("APP_KEY")?,
                "cipher": env.get_utf8("APP_CIPHER")?.filter(|value| !value.is_empty()).unwrap_or("aes-256-cbc")
            }),
        ),
        (
            "probe".into(),
            json!({
                "layer": env.get_utf8("PROBE_OVERRIDE")?,
                "process": env.get_utf8("PROBE_PROCESS")?,
                "cache": env.get_utf8("CACHE_STORE")?,
                "session": env.get_utf8("SESSION_DRIVER")?,
                "queue": env.get_utf8("QUEUE_CONNECTION")?,
                "base": env.get_utf8("APP_BASE_PATH")?
            }),
        ),
    ]
    .into())
}

fn configure(path: &Path) -> ApplicationBuilder {
    Application::configure(path.to_owned())
        .with_config(load)
        .with_routing(Routing::default().routes(|router: &mut Router| {
            router.get("/configuration", || async {
                Json(json!({
                    "name": Config::get("app.name").unwrap(),
                    "env": Config::get("app.env").unwrap(),
                    "settings": Config::get("probe").unwrap()
                }))
            })?;
            Ok(())
        }))
}

#[tokio::test]
async fn test_environment_obeys_layers_and_uses_an_isolated_key_and_kernel() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(
        root.path().join(".env"),
        "PROBE_NAME=development\nPROBE_OVERRIDE=development\n",
    )
    .unwrap();
    std::fs::write(
        root.path().join(".env.testing"),
        "PROBE_NAME=testing-file\nPROBE_OVERRIDE=testing-file\nPROBE_PROCESS=testing-file\n",
    )
    .unwrap();
    let cache = root.path().join("storage/framework/config.json");
    std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
    std::fs::write(&cache, b"stale cache must be irrelevant").unwrap();

    let create = |name| {
        configure(root.path())
            .with_env("PROBE_OVERRIDE", "first")
            .for_testing(root.path())
            .with_envs([("PROBE_OVERRIDE", name), ("APP_CIPHER", "aes-128-gcm")])
            .create()
            .unwrap()
    };
    let (mut first, mut second) = (create("one"), create("two"));
    let (a, b) = tokio::join!(first.boot(), second.boot());
    a.unwrap();
    b.unwrap();
    assert!(!first.configuration_is_cached());
    assert!(!second.configuration_is_cached());
    let payload = first
        .scope(async { Crypt::encrypt_string("isolated fixture").unwrap() })
        .await;
    let decoded = first
        .scope(async { Crypt::decrypt_string(&payload).unwrap() })
        .await;
    assert_eq!(decoded, b"isolated fixture");
    assert!(
        second
            .scope(async { Crypt::decrypt_string(&payload).is_err() })
            .await
    );

    let second_response = MakesHttpRequests::get(&second, "/configuration").await;
    second_response.assert_json_path("settings.layer", &json!("two"));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let url = format!("http://{}/configuration", listener.local_addr().unwrap());
    async fn transport(
        axum::extract::State(kernel): axum::extract::State<Arc<Kernel>>,
        request: axum::extract::Request,
    ) -> axum::response::Response {
        kernel.handle_transport(request).await
    }
    let mut kernel = Kernel::new(first);
    openrust::contracts::http::Kernel::bootstrap(&mut kernel)
        .await
        .unwrap();
    let server = axum::Router::new()
        .fallback(transport)
        .with_state(Arc::new(kernel));
    let task = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
    let response = reqwest::get(url).await.unwrap();
    assert_eq!(response.status().as_u16(), 200);
    let body: serde_json::Value = serde_json::from_str(&response.text().await.unwrap()).unwrap();
    assert_eq!(body["env"], "testing");
    assert_eq!(body["name"], "testing-file");
    assert_eq!(body["settings"]["layer"], "one");
    assert_eq!(
        body["settings"]["base"],
        json!(root.path().canonicalize().unwrap())
    );
    assert_eq!(
        body["settings"]["process"],
        std::env::var("PROBE_PROCESS").unwrap_or_else(|_| "testing-file".into())
    );
    for (setting, var, default) in [
        ("cache", "CACHE_STORE", "array"),
        ("session", "SESSION_DRIVER", "array"),
        ("queue", "QUEUE_CONNECTION", "sync"),
    ] {
        let current = std::env::var(var)
            .ok()
            .filter(|value| !value.trim().is_empty());
        assert_eq!(
            body["settings"][setting],
            current.as_deref().unwrap_or(default)
        );
    }
    assert_eq!(
        std::fs::read(cache).unwrap(),
        b"stale cache must be irrelevant"
    );
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn explicit_snapshots_bypass_files_and_share_no_process_mutations() {
    let root = tempfile::tempdir().unwrap();
    let original = std::env::var_os("PROBE_OVERRIDE");
    std::fs::write(root.path().join(".env"), "PROBE_NAME=fallback-file\n").unwrap();
    let snapshot = configure(root.path())
        .with_env("PROBE_NAME", "new")
        .replace_env(Env::from_iter([
            ("PROBE_NAME", "replaced"),
            ("APP_ENV", "staging"),
        ]))
        .with_env("PROBE_OVERRIDE", "local")
        .create()
        .unwrap();
    let fallback = configure(root.path())
        .for_testing(root.path())
        .with_env("APP_KEY", "x".repeat(32))
        .create()
        .unwrap();
    let inherited = configure(root.path())
        .with_env("PROBE_OVERRIDE", "inherited-local")
        .create()
        .unwrap();
    MakesHttpRequests::get(&snapshot, "/configuration")
        .await
        .assert_json_path("env", &json!("staging"))
        .assert_json_path("name", &json!("new"))
        .assert_json_path("settings.layer", &json!("local"))
        .assert_json_path("settings.process", &Value::Null);
    MakesHttpRequests::get(&fallback, "/configuration")
        .await
        .assert_json_path("env", &json!("testing"))
        .assert_json_path("name", &json!("fallback-file"));
    MakesHttpRequests::get(&inherited, "/configuration")
        .await
        .assert_json_path("name", &json!("fallback-file"))
        .assert_json_path("settings.layer", &json!("inherited-local"));
    assert_eq!(std::env::var_os("PROBE_OVERRIDE"), original);
    assert_eq!(
        fallback
            .scope(async { Config::string("app.key").unwrap() })
            .await,
        "x".repeat(32)
    );
}
