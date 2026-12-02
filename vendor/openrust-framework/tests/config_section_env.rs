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
        "SECTION_ENV_PROBE_TOKEN=ready\nSECTION_ENV_PROBE_ALT_PORT=8123\n",
    )
    .unwrap();
    let mut app = create();
    app.boot().await.unwrap();
    assert_eq!(
        app.config().unwrap().get("section_env_probe"),
        Some(serde_json::json!({"token":"ready","port":8123,"limit":42,"policy":"safe"}))
    );

    std::fs::write(&env_file, "SECTION_ENV_PROBE_TOKEN=ready\nSECTION_ENV_PROBE_PORT=invalid\nSECTION_ENV_PROBE_ALT_PORT=8123\n").unwrap();
    let error = create().boot().await.unwrap_err().to_string();
    assert!(error.contains("SECTION_ENV_PROBE_PORT"), "{error}");
    assert!(!error.contains("=invalid"), "{error}");
    std::fs::write(&env_file, "").unwrap();
    let error = create().boot().await.unwrap_err().to_string();
    assert!(error.contains("SECTION_ENV_PROBE_TOKEN"), "{error}");
}
