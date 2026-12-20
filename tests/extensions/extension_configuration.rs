use openrust::{
    contracts::{foundation::Application as _, http::Kernel as _},
    foundation::{Application, console::installation::SourceInstallation, http::Kernel},
    support::{ProviderResult, ServiceProvider},
};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

#[path = "../support/config_app.rs"]
mod app;

#[path = "../../config/mod.rs"]
mod config;

struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "openrust-extension-config-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(path.join("storage/framework")).unwrap();
        Self(path)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
struct Merge;
impl ServiceProvider for Merge {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        _environment: &openrust::config::Environment,
    ) -> ProviderResult {
        self.merge_startup_config(config, json!({"from_package":true}), "probe")?;
        self.replace_startup_config_recursively(config, json!({"nested":{"new":true}}), "probe")
    }
}

#[tokio::test]
async fn cached_configuration_is_authoritative_for_both_merge_methods() {
    let root = Directory::new();
    fs::write(
        root.0.join("storage/framework/config.json"),
        r#"{"app":{"name":"cached"},"probe":{"nested":{"saved":true}}}"#,
    )
    .unwrap();
    let app = Application::configure_at(root.0.clone())
        .with_providers(vec![Box::new(Merge)])
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let app = kernel.get_application();
    assert!(app.configuration_is_cached());
    assert_eq!(
        app.config().unwrap().get("probe"),
        Some(json!({"nested":{"saved":true}}))
    );
}

#[test]
fn artisan_generates_configuration_and_rolls_back_ambiguous_registration() {
    let root = Directory::new();
    fs::write(
        root.0.join("Cargo.toml"),
        "[package]\nname='fixture'\nversion='0.0.0'\n",
    )
    .unwrap();
    let directory = root.0.join("config");
    fs::create_dir(&directory).unwrap();
    let loader = directory.join("mod.rs");
    fs::write(&loader, include_str!("../../config/mod.rs")).unwrap();
    let run = |command: &str, name: &str| {
        std::process::Command::new(env!("CARGO_BIN_EXE_main"))
            .current_dir(&root.0)
            .env("APP_BASE_PATH", &root.0)
            .env("APP_ENV", "testing")
            .args(["artisan", command, name])
            .output()
            .unwrap()
    };
    let result = run("config:make", "billing_rules");
    assert!(result.status.success(), "{result:?}");
    let configured = fs::read_to_string(&loader).unwrap();
    assert!(configured.contains("mod billing_rules;"));
    assert!(configured.contains("billing_rules::load(env)?"));
    let module = directory.join("billing_rules.rs");
    assert!(
        fs::read_to_string(&module)
            .unwrap()
            .contains("pub(super) fn load")
    );
    fs::write(&module, "// custom").unwrap();
    for name in ["billing_rules", "../outside", "type", "gen", "_", "123"] {
        assert!(!run("make:config", name).status.success(), "{name}");
    }
    assert_eq!(fs::read_to_string(&module).unwrap(), "// custom");
    assert_eq!(fs::read_to_string(&loader).unwrap(), configured);
    fs::write(
        &loader,
        configured.replace(
            "Ok(values)",
            "values.insert(\"inventory\".to_owned(), Value::Null);\n    Ok(values)",
        ),
    )
    .unwrap();
    assert!(!run("make:config", "inventory").status.success());
    assert!(!directory.join("inventory.rs").exists());
    fs::write(&loader, "// custom loader").unwrap();
    assert!(!run("make:config", "inventory").status.success());
    assert!(!directory.join("inventory.rs").exists());
    assert_eq!(fs::read_to_string(loader).unwrap(), "// custom loader");
}

#[test]
fn explicit_configuration_registration_preserves_customizations_and_rejects_ambiguous_loaders() {
    let root = Directory::new();
    fs::write(
        root.0.join("Cargo.toml"),
        "[package]\nname='fixture'\nversion='0.0.0'\n",
    )
    .unwrap();
    fs::create_dir(root.0.join("config")).unwrap();
    fs::write(root.0.join("config/oidc.rs"), "// published configuration").unwrap();
    let original =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("config/mod.rs")).unwrap();
    let path = root.0.join("config/mod.rs");
    fs::write(&path, &original).unwrap();
    let app = Application::configure_at(root.0.clone()).create();
    let installation = SourceInstallation::new(&app).unwrap();
    assert!(installation.register_configuration("../escape").is_err());
    assert!(installation.register_configuration("missing").is_err());
    installation.register_configuration("oidc").unwrap();
    let configured = fs::read_to_string(&path).unwrap();
    assert!(configured.contains("mod oidc;"));
    assert!(configured.contains("oidc::load(env)?"));
    installation.register_configuration("oidc").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), configured);
    fs::write(&path, &original).unwrap();
    installation
        .register_optional_configuration("oidc", "oidc")
        .unwrap();
    let optional = fs::read_to_string(&path).unwrap();
    assert!(optional.contains(r#"register_extension! { "oidc", pub(crate) mod oidc; }"#));
    assert!(optional.contains(
        r#"register_extension!("oidc", { values.insert("oidc".to_owned(), oidc::load(env)?); });"#
    ));
    installation
        .register_optional_configuration("oidc", "oidc")
        .unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), optional);
    let custom = configured.replace("oidc::load(env)?", "oidc::custom(env)?");
    fs::write(&path, &custom).unwrap();
    installation.register_configuration("oidc").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), custom);
    fs::write(
        root.0.join("config/reverb.rs"),
        "// published configuration",
    )
    .unwrap();
    fs::write(&path, "// custom loader without standard anchors\n").unwrap();
    assert!(installation.register_configuration("reverb").is_err());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "// custom loader without standard anchors\n"
    );
    assert!(installation.register_configuration("../outside").is_err());
}

fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![
        #[cfg(feature = "settings")]
        Box::new(openrust_settings::SettingsServiceProvider),
        #[cfg(feature = "oidc")]
        Box::new(openrust_oidc::OidcServiceProvider),
        #[cfg(feature = "reverb")]
        Box::new(openrust_reverb::ReverbServiceProvider),
        #[cfg(feature = "pay")]
        Box::new(openrust_pay::PayServiceProvider),
    ]
}

#[tokio::test]
async fn enabled_packages_supply_defaults_without_publishing_application_files() {
    let root = Directory::new();
    fs::write(root.0.join(".env"), "REVERB_ENABLED=false\nREVERB_SERVER_PORT=9123\nOIDC_ISSUER=https://example.test\nPAY_DRIVER=alipay\n").unwrap();
    let providers = package_providers();
    let app = Application::configure_at(root.0.clone())
        .with_config(config::load)
        .with_providers(providers)
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let app = kernel.get_application();
    assert!(!app.configuration_is_cached());
    let config = app.config().unwrap();
    for (name, enabled) in [
        ("settings", cfg!(feature = "settings")),
        ("oidc", cfg!(feature = "oidc")),
        ("reverb", cfg!(feature = "reverb")),
        ("pay", cfg!(feature = "pay")),
    ] {
        assert_eq!(config.get(name).is_some(), enabled, "{name}");
        assert!(!root.0.join(format!("config/{name}.rs")).exists());
    }
    #[cfg(feature = "settings")]
    assert_eq!(
        config.get("settings.repositories.database.table"),
        Some(json!("settings"))
    );
    #[cfg(feature = "oidc")]
    assert_eq!(
        config.get("oidc.providers"),
        Some(json!({})),
        "enabling OIDC must not create a business provider"
    );
    #[cfg(feature = "reverb")]
    assert_eq!(config.get("reverb.servers.reverb.port"), Some(json!(9123)));
    #[cfg(feature = "pay")]
    assert_eq!(config.get("pay.default"), Some(json!("alipay")));
}

#[tokio::test]
async fn package_defaults_preserve_application_overrides_and_do_not_fill_cached_groups() {
    fn overrides(
        base: &Path,
        env: &openrust::config::Environment,
    ) -> Result<
        std::collections::BTreeMap<String, openrust::config::Value>,
        openrust::config::ConfigError,
    > {
        let mut values = config::load(base, env)?;
        values.insert("pay".into(), json!({"default":"custom","drivers":{}}));
        values.insert(
            "settings".into(),
            json!({"repositories":{"database":{"table":"custom_settings","connection":null}}}),
        );
        values.insert(
            "oidc".into(),
            json!({"providers":{"custom":{"issuer":"https://custom.test"}}}),
        );
        values.insert("reverb".into(), json!({"enabled":false,"mode":"custom"}));
        Ok(values)
    }
    let root = Directory::new();
    let app = Application::configure_at(root.0.clone())
        .with_config(overrides)
        .with_providers(package_providers())
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let config = kernel.get_application().config().unwrap();
    assert_eq!(
        config.get("settings.repositories.database.table"),
        Some(json!("custom_settings"))
    );
    assert_eq!(
        config.get("oidc.providers"),
        Some(json!({"custom":{"issuer":"https://custom.test"}}))
    );
    assert_eq!(config.get("reverb.mode"), Some(json!("custom")));
    fs::write(
        root.0.join("storage/framework/config.json"),
        r#"{"app":{"name":"cache"},"reverb":{"enabled":false}}"#,
    )
    .unwrap();
    let app = Application::configure_at(root.0.clone())
        .with_config(overrides)
        .with_providers(package_providers())
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let app = kernel.get_application();
    assert!(app.configuration_is_cached());
    let config = app.config().unwrap();
    assert_eq!(config.get("pay"), None);
    assert_eq!(config.get("settings"), None);
    assert_eq!(config.get("oidc"), None);
    assert_eq!(config.get("reverb"), Some(json!({"enabled":false})));
}
