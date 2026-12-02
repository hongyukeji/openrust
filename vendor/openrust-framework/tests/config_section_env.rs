use openrust::{config::Section, contracts::foundation::Application as _, foundation::Application};

#[derive(serde::Deserialize, serde::Serialize, Section)]
#[section(key = "section_env_probe")]
struct EnvironmentSettings {
    #[env("SECTION_ENV_PROBE_TOKEN", required)]
    token: String,
    #[env("SECTION_ENV_PROBE_PORT", "SECTION_ENV_PROBE_ALT_PORT", default = 8000)]
    port: u16,
    #[env("SECTION_ENV_PROBE_LIMIT", default = 42)]
    limit: Option<u32>,
    #[section(default = "safe")]
    policy: String,
    #[env("SECTION_ENV_PROBE_HOSTS", separator = "|")]
    hosts: Vec<String>,
    #[env("SECTION_ENV_PROBE_TIMEOUT", seconds, default = 12)]
    timeout: std::time::Duration,
    #[env("SECTION_ENV_PROBE_DELAY", minutes)]
    delay: Option<std::time::Duration>,
    #[env(with = region, default = "local")]
    region: String,
}

fn region(environment: &openrust::config::Environment) -> Option<String> {
    environment
        .get("SECTION_ENV_PROBE_REGION")
        .map(str::to_lowercase)
}

#[tokio::test]
async fn derived_sections_load_environment_defaults_and_reject_invalid_startup() {
    let root = tempfile::tempdir().unwrap();
    let env_file = root.path().join(".env");
    let create = || {
        Application::configure(root.path().to_path_buf())
            .discover_services(env!("CARGO_CRATE_NAME"))
            .create()
            .unwrap()
    };
    std::fs::write(
        &env_file,
        "SECTION_ENV_PROBE_TOKEN=ready\nSECTION_ENV_PROBE_ALT_PORT=8123\nSECTION_ENV_PROBE_HOSTS=' one | | two '\nSECTION_ENV_PROBE_DELAY=2\nSECTION_ENV_PROBE_REGION=EU\n",
    )
    .unwrap();
    let mut app = create();
    app.boot().await.unwrap();
    assert_eq!(
        app.config().unwrap().get("section_env_probe"),
        Some(serde_json::json!({
            "token":"ready","port":8123,"limit":42,"policy":"safe",
            "hosts":["one","two"],"timeout":{"secs":12,"nanos":0},
            "delay":{"secs":120,"nanos":0},"region":"eu"
        }))
    );

    std::fs::write(&env_file, "SECTION_ENV_PROBE_TOKEN=ready\nSECTION_ENV_PROBE_PORT=invalid\nSECTION_ENV_PROBE_ALT_PORT=8123\n").unwrap();
    let error = create().boot().await.unwrap_err().to_string();
    assert!(error.contains("SECTION_ENV_PROBE_PORT"), "{error}");
    assert!(!error.contains("=invalid"), "{error}");
    std::fs::write(
        &env_file,
        "SECTION_ENV_PROBE_TOKEN=ready\nSECTION_ENV_PROBE_DELAY=18446744073709551615\n",
    )
    .unwrap();
    let error = create().boot().await.unwrap_err().to_string();
    assert!(error.contains("SECTION_ENV_PROBE_DELAY"), "{error}");
    std::fs::write(&env_file, "").unwrap();
    let error = create().boot().await.unwrap_err().to_string();
    assert!(error.contains("SECTION_ENV_PROBE_TOKEN"), "{error}");
}
