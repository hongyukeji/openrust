//! 逐一实际构建关闭、单包及双包应用，检查发现、具名配置和显式发布。
use openrust_acceptance as support;

use std::{fs, process::Command};

#[test]
fn discovery_and_explicit_publication_match_each_feature_combination() {
    let source = support::source();
    for features in [
        &[][..],
        &["webhook-client"],
        &["webhook-server"],
        &["webhook-client", "webhook-server"],
    ] {
        let binary = support::build(&source, features);
        let root = std::env::temp_dir().join(format!(
            "webhook-feature-{}-{}",
            std::process::id(),
            features.join("-")
        ));
        fs::create_dir(&root).unwrap();
        let artisan = |args: &[&str]| {
            support::run(
                Command::new(&binary)
                    .arg("artisan")
                    .args(args)
                    .current_dir(&root)
                    .env("APP_BASE_PATH", &root)
                    .env("APP_ENV", "testing")
                    .env("CACHE_STORE", "file")
                    .env("SESSION_DRIVER", "array")
                    .env("APP_DISABLED_RUNNERS", "queue,schedule")
                    .env("APP_CONFIG_CACHE", root.join("configuration.json"))
                    .env("APP_SUPPORTED_LOCALES", ""),
                30,
            )
        };
        let discover = artisan(&["package:discover"]);
        assert!(discover.success(), "{features:?} {discover:?}");
        for kind in ["client", "server"] {
            let name = format!("webhook-{kind}");
            let enabled = features.contains(&name.as_str());
            let config = artisan(&["config:show", &name]);
            assert_eq!(config.success(), enabled, "{features:?} {name}: {config:?}");
            let path = root.join("config").join(format!("webhook_{kind}.rs"));
            assert!(!path.exists(), "{path:?}");
            if enabled {
                let publish = artisan(&["vendor:publish", &format!("--tag={name}-config")]);
                assert!(
                    publish.success() && path.is_file(),
                    "{features:?}: {publish:?}"
                );
            }
        }
        fs::remove_dir_all(root).unwrap();
    }
}
