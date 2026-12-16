use std::{fs, path::Path};

use openrust::contracts::config::Repository as _;
use openrust::{
    config::{ConfigError, Environment, Value},
    foundation::bootstrap::{LoadConfiguration, LoadEnvironmentVariables},
};
use serde_json::json;

#[path = "support/config_app.rs"]
mod app;

#[path = "../config/mod.rs"]
mod config;

#[tokio::test]
async fn application_database_defaults_use_native_mysql_connections() {
    use openrust::{config::Repository, database::DatabaseManager};

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for driver in ["mysql", "mariadb"] {
        let env = [
            ("DB_CONNECTION", driver),
            ("DB_MYSQL_NATIVE_DRIVER", "false"),
        ]
        .into_iter()
        .collect();
        let values = config::load(root, &env).unwrap();
        assert!(
            values["database"]["connections"][driver]
                .get("native_driver")
                .is_none()
        );
        let manager = DatabaseManager::new(std::sync::Arc::new(Repository::new(values)), root);
        assert!(manager.connection(None).unwrap().uses_native_driver());
    }
}

#[test]
fn application_database_environment_configures_only_the_default_connection() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let env = [
        ("DB_CONNECTION", "sqlite"),
        ("DB_URL", "sqlite:legacy.sqlite"),
        ("DATABASE_URL", "sqlite:primary.sqlite"),
        ("DB_MAX_CONNECTIONS", "3"),
        ("DB_TIME_PRECISION", "2"),
        ("DB_STICKY", "false"),
        ("DB_READ_HOSTS", "sqlite://reader.sqlite"),
        ("DB_WRITE_URL", "sqlite:writer.sqlite"),
        ("DB_PREFIX", "test_"),
    ]
    .into_iter()
    .collect();
    let values = config::load(root, &env).unwrap();
    let database = &values["database"];
    assert_eq!(database["default"], "sqlite");
    let primary = &database["connections"]["sqlite"];
    assert_eq!(primary["url"], "sqlite:primary.sqlite");
    assert_eq!(primary["max_connections"], 3);
    assert_eq!(primary["time_precision"], 2);
    assert_eq!(primary["sticky"], false);
    assert_eq!(primary["prefix"], "test_");
    assert!(primary.get("read").is_some() && primary.get("write").is_some());
    assert_eq!(
        database["connections"]["mysql"]["url"],
        "sqlite:legacy.sqlite"
    );
    assert!(database["connections"]["mysql"].get("read").is_none());
    assert_eq!(database["migrations"]["table"], "migrations");

    let env: Environment = [("DATABASE_URL", "postgres://postgres@localhost/app")]
        .into_iter()
        .collect();
    let values = config::load(root, &env).unwrap();
    assert_eq!(values["database"]["default"], "postgres");
    assert_eq!(
        values["database"]["connections"]["postgres"]["driver"],
        "pgsql"
    );
    assert_eq!(
        values["database"]["connections"]["postgres"]["url"],
        "postgres://postgres@localhost/app"
    );

    let env = [("DB_TIME_PRECISION", "7")].into_iter().collect();
    assert!(matches!(
        config::load(root, &env),
        Err(ConfigError::InvalidType { key, .. }) if key == "DB_TIME_PRECISION"
    ));
}

#[test]
fn application_configuration_loads_all_sections_and_typed_overrides() {
    let root = std::env::temp_dir().join(format!("openrust-config-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    struct Cleanup<'a>(&'a Path);
    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0);
        }
    }
    let _cleanup = Cleanup(&root);

    let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
    let defaults = config::load(&root, &environment).unwrap();
    use openrust::foundation::starter;
    assert_eq!(defaults["app"]["name"], env!("CARGO_PKG_NAME"));
    assert_eq!(defaults["app"]["locale_query_parameter"], "locale");
    assert_eq!(defaults["app"]["locale_cookie"], "locale");
    assert_eq!(defaults["app"]["locale_form_field"], "locale");
    assert_eq!(defaults["app"]["locale_header"], "Accept-Language");
    assert_eq!(defaults["app"]["version"], env!("CARGO_PKG_VERSION"));
    if starter::SEARCH_ENABLED {
        assert_eq!(
            defaults["search"],
            json!({"engine": "database", "prefix": "", "queue": false})
        );
    }
    assert_eq!(
        defaults["logging"]["channels"]["slack"]["username"],
        format!("{} Log", env!("CARGO_PKG_NAME"))
    );
    let mut keys = vec![
        "api",
        "app",
        "auth",
        "broadcasting",
        "cache",
        "concurrency",
        "cors",
        "database",
        "filesystems",
        "hashing",
        "logging",
        "mail",
        "queue",
        "server",
        "services",
        "session",
        "view",
    ];
    for (enabled, key) in [
        (starter::SMS_ENABLED, "sms"),
        (starter::SEARCH_ENABLED, "search"),
        (starter::IMAGE_ENABLED, "images"),
        (starter::GRPC_ENABLED, "grpc"),
        (starter::INERTIA_ENABLED, "inertia"),
    ] {
        if enabled {
            keys.push(key);
        }
    }
    for (enabled, parent, key) in [
        (starter::SES_ENABLED, &defaults["mail"]["mailers"], "ses"),
        (
            starter::SES_ENABLED,
            &defaults["mail"]["mailers"],
            "roundrobin",
        ),
        (
            starter::SESV2_ENABLED,
            &defaults["mail"]["mailers"],
            "ses-v2",
        ),
        (starter::S3_ENABLED, &defaults["filesystems"]["disks"], "s3"),
        (
            starter::SQS_ENABLED,
            &defaults["queue"]["connections"],
            "sqs",
        ),
        (
            starter::DYNAMODB_ENABLED,
            &defaults["cache"]["stores"],
            "dynamodb",
        ),
    ] {
        assert_eq!(parent.get(key).is_some(), enabled, "{key}");
    }
    keys.sort_unstable();
    assert_eq!(
        defaults.keys().map(String::as_str).collect::<Vec<_>>(),
        keys
    );
    if starter::SMS_ENABLED {
        assert_eq!(defaults["sms"]["default"], "log");
        assert_eq!(defaults["sms"]["drivers"]["log"]["driver"], "log");
        assert_eq!(defaults["sms"]["drivers"]["aliyun"]["market"], "auto");
        assert!(defaults["sms"]["drivers"]["aliyun"]["access_key_id"].is_null());
    }
    assert_eq!(defaults["auth"]["defaults"]["guard"], "web");
    assert_eq!(
        defaults["cache"]["stores"]["file"]["path"],
        json!(root.join("storage/framework/cache/data"))
    );
    assert_eq!(
        defaults["database"]["connections"]["sqlite"]["database"],
        json!(root.join("database/database.sqlite"))
    );
    assert_eq!(
        defaults["queue"]["batching"]["database"],
        defaults["database"]["default"]
    );
    assert_eq!(defaults["filesystems"]["default"], "local");
    assert_eq!(
        defaults["filesystems"]["disks"]["local"]["root"],
        json!(root.join("storage/app/private"))
    );
    assert_eq!(
        defaults["view"]["paths"],
        json!([root.join("resources/views")])
    );
    assert_eq!(defaults["app"]["disabled_runners"], json!([]));
    if starter::GRPC_ENABLED {
        assert_eq!(defaults["grpc"]["clients"], json!({}));
    }
    for extension in ["settings", "pay", "cashier", "oidc", "reverb"] {
        assert!(
            !defaults.contains_key(extension),
            "default application preloads {extension}"
        );
    }

    fs::write(root.join(".env"),"APP_LOCALE_FORM_FIELD=preferred_locale\nAPP_LOCALE_COOKIE=lang\nAPP_LOCALE_QUERY_PARAMETER=lang\nAPP_LOCALE_HEADER=X-Language\nGOOGLE_CLIENT_ID=google-client\nGOOGLE_CLIENT_SECRET=google-secret\nGOOGLE_REDIRECT_URI=/google/callback\nSEARCH_PREFIX=staging_\nSEARCH_QUEUE=true\n").unwrap();
    let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
    let configured = config::load(&root, &environment).unwrap();
    assert_eq!(configured["app"]["locale_cookie"], "lang");
    assert_eq!(configured["app"]["locale_form_field"], "preferred_locale");
    assert_eq!(configured["app"]["locale_query_parameter"], "lang");
    assert_eq!(configured["app"]["locale_header"], "X-Language");
    if starter::SEARCH_ENABLED {
        assert_eq!(configured["search"]["prefix"], "staging_");
        assert_eq!(configured["search"]["queue"], true);
    }
    assert_eq!(
        configured["services"]["google"],
        json!({"client_id":"google-client","client_secret":"google-secret","redirect":"/google/callback"})
    );
    if starter::SEARCH_ENABLED {
        for (settings, expected) in [
            (
                "",
                json!({"host":"http://localhost:7700","key":null,"embedder":null,"embedding_source":null,"embedding_model":null,"embedding_api_key":null}),
            ),
            (
                "MEILISEARCH_HOST=http://127.0.0.1:7701\nMEILISEARCH_KEY=test-key\nMEILISEARCH_EMBEDDER=custom\n",
                json!({"host":"http://127.0.0.1:7701","key":"test-key","embedder":"custom","embedding_source":null,"embedding_model":null,"embedding_api_key":null}),
            ),
            (
                "MEILISEARCH_EMBEDDING_SOURCE=openAi\nMEILISEARCH_EMBEDDING_MODEL=text-embedding-3-small\nMEILISEARCH_EMBEDDING_API_KEY=fixture-provider-key\n",
                json!({"host":"http://localhost:7700","key":null,"embedder":null,"embedding_source":"openAi","embedding_model":"text-embedding-3-small","embedding_api_key":"fixture-provider-key"}),
            ),
        ] {
            fs::write(
                root.join(".env"),
                format!("SEARCH_ENGINE=Meilisearch\n{settings}"),
            )
            .unwrap();
            let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
            let configured = config::load(&root, &environment).unwrap();
            assert_eq!(configured["search"]["engines"]["meilisearch"], expected);
        }
        for (settings, expected) in [
            (
                "",
                json!({"host":"localhost","port":8108,"protocol":"http","api_key":null,"embedding_model":null}),
            ),
            (
                "TYPESENSE_HOST=search.example\nTYPESENSE_PORT=443\nTYPESENSE_PROTOCOL=https\nTYPESENSE_API_KEY=test-key\nTYPESENSE_EMBEDDING_MODEL=ts/all-MiniLM-L12-v2\n",
                json!({"host":"search.example","port":443,"protocol":"https","api_key":"test-key","embedding_model":"ts/all-MiniLM-L12-v2"}),
            ),
        ] {
            fs::write(
                root.join(".env"),
                format!("SEARCH_ENGINE=Typesense\n{settings}"),
            )
            .unwrap();
            let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
            let configured = config::load(&root, &environment).unwrap();
            assert_eq!(configured["search"]["engines"]["typesense"], expected);
        }
        for (settings, expected) in [
            (
                "",
                json!({"region":"gcp-us-central1","base_url":null,"api_key":null,"embedding_model":null}),
            ),
            (
                "TURBOPUFFER_REGION=aws-us-east-1\nTURBOPUFFER_BASE_URL=http://127.0.0.1:8108\nTURBOPUFFER_API_KEY=test-key\nTURBOPUFFER_EMBEDDING_MODEL=test-model\n",
                json!({"region":"aws-us-east-1","base_url":"http://127.0.0.1:8108","api_key":"test-key","embedding_model":"test-model"}),
            ),
        ] {
            fs::write(
                root.join(".env"),
                format!("SEARCH_ENGINE=Turbopuffer\n{settings}"),
            )
            .unwrap();
            let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
            let configured = config::load(&root, &environment).unwrap();
            assert_eq!(configured["search"]["engines"]["turbopuffer"], expected);
        }
    }
    fs::write(root.join(".env"),"FACEBOOK_CLIENT_ID=facebook-client\nFACEBOOK_CLIENT_SECRET=facebook-secret\nFACEBOOK_REDIRECT_URI=/facebook/callback\n").unwrap();
    let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
    let configured = config::load(&root, &environment).unwrap();
    assert_eq!(
        configured["services"]["facebook"],
        json!({"client_id":"facebook-client","client_secret":"facebook-secret","redirect":"/facebook/callback"})
    );
    for oauth in [1, 2] {
        fs::write(
            root.join(".env"),
            format!(
                "TWITTER_OAUTH={oauth}\nTWITTER_SCOPE=write\nTWITTER_CLIENT_ID=twitter-client\nX_CLIENT_ID=x-client\n"
            ),
        )
        .unwrap();
        let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
        let configured = config::load(&root, &environment).unwrap();
        assert_eq!(configured["services"]["twitter"]["oauth"], oauth);
        assert_eq!(configured["services"]["twitter"]["scope"], "write");
        assert_eq!(
            configured["services"]["twitter"]["client_id"],
            "twitter-client"
        );
        assert_eq!(configured["services"]["x"]["client_id"], "x-client");
    }
    for value in [
        &defaults["database"],
        &defaults["cache"]["stores"],
        &defaults["queue"]["connections"],
    ] {
        assert_eq!(
            value.get("redis").is_some(),
            openrust::foundation::starter::REDIS_ENABLED
        );
    }
    if openrust::foundation::starter::REDIS_ENABLED {
        for (contents, default_db, cache_db) in [
            ("", 0, 0),
            ("REDIS_DB=3\n", 3, 3),
            ("REDIS_CACHE_DB=1\n", 0, 1),
            ("REDIS_DB=3\nREDIS_CACHE_DB=0\n", 3, 0),
        ] {
            fs::write(root.join(".env"), contents).unwrap();
            let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
            let configured = config::load(&root, &environment).unwrap();
            assert_eq!(
                configured["database"]["redis"]["default"]["database"],
                default_db
            );
            assert_eq!(
                configured["database"]["redis"]["cache"]["database"],
                cache_db
            );
        }
    }
    let absolute_web_root = root.join("absolute-web");
    for (web_root, expected_root) in [
        (None, root.join("public")),
        (Some("website".to_owned()), root.join("website")),
        (
            Some(absolute_web_root.display().to_string()),
            absolute_web_root,
        ),
    ] {
        let mut contents = String::new();
        if let Some(value) = web_root {
            contents.push_str(&format!("APP_PUBLIC_PATH='{value}'\n"));
        }
        fs::write(root.join(".env"), contents).unwrap();
        let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
        let configured = config::load(&root, &environment).unwrap();
        assert_eq!(
            root.join(configured["app"]["public_path"].as_str().unwrap()),
            expected_root
        );
        assert_eq!(
            configured["filesystems"]["links"][expected_root.join("storage").to_str().unwrap()],
            json!(root.join("storage/app/public"))
        )
    }
    for invalid_root in ["", "   "] {
        fs::write(
            root.join(".env"),
            format!("APP_PUBLIC_PATH='{invalid_root}'\n"),
        )
        .unwrap();
        let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
        assert!(
            matches!(config::load(&root, &environment), Err(ConfigError::InvalidType { key, .. }) if key == "APP_PUBLIC_PATH")
        );
    }

    let storage_root = root.join("custom-storage");
    let private_root = root.join("absolute-private");
    for (override_root, expected_root) in [
        (None, storage_root.join("app/private")),
        (Some("private-files".to_owned()), root.join("private-files")),
        (Some(private_root.display().to_string()), private_root),
    ] {
        let mut contents = format!("APP_STORAGE_PATH='{}'\n", storage_root.display());
        if let Some(value) = override_root {
            contents.push_str(&format!("FILESYSTEM_LOCAL_ROOT='{value}'\n"));
        }
        fs::write(root.join(".env"), contents).unwrap();
        let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
        let configured = config::load(&root, &environment).unwrap();
        assert_eq!(
            configured["filesystems"]["disks"]["local"]["root"],
            json!(expected_root)
        );
    }

    fs::write(
        root.join(".env"),
        "APP_NAME=ExampleStore\nAPP_PORT=9081\nAPP_DEBUG=true\nDB_CONNECTION=pgsql\nDB_PREFIX=app_\nSESSION_LIFETIME=90\nSESSION_SECURE_COOKIE=false\nSESSION_SAME_SITE=null\nLOG_STACK=single,stderr\nREVERB_SCHEME=http\nREDIS_PASSWORD=null\nAPP_PUBLIC_PATH=site\nFILESYSTEM_PUBLIC_ROOT=uploads\nAWS_TEMPORARY_URL=https://downloads.example.test\nAPP_DISABLED_RUNNERS=\"queue, schedul?, ,app:*\"\nSANCTUM_STATEFUL_DOMAINS=localhost:3000,spa.example:8443\nSMS_DRIVER=tencent\nSMS_TENCENT_MARKET=international\nSMS_TENCENT_REGION=ap-hongkong\nSMS_ALIYUN_MARKET=international\nSMS_ALIYUN_ACCESS_KEY_ID=global-id\n",
    )
    .unwrap();
    let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
    let configured = config::load(&root, &environment).unwrap();
    for connection in ["sqlite", "mysql", "mariadb", "pgsql", "sqlsrv"] {
        assert_eq!(
            defaults["database"]["connections"][connection]["prefix"],
            ""
        );
        assert_eq!(
            configured["database"]["connections"][connection]["prefix"],
            "app_"
        );
    }
    for connection in ["mysql", "mariadb", "pgsql", "sqlsrv"] {
        assert_eq!(
            defaults["database"]["connections"][connection]["database"],
            env!("CARGO_PKG_NAME").to_ascii_lowercase()
        );
        assert_eq!(
            configured["database"]["connections"][connection]["database"],
            "examplestore"
        );
    }
    assert!(defaults["filesystems"]["disks"].get("web").is_none());
    assert!(configured["filesystems"]["disks"].get("web").is_none());
    assert_eq!(defaults["app"]["public_path"], "public");
    assert_eq!(configured["app"]["public_path"], "site");
    assert!(configured["app"].get("public_url_prefix").is_none());
    assert_eq!(configured["app"]["name"], "ExampleStore");
    assert_eq!(
        configured["logging"]["channels"]["slack"]["username"],
        "ExampleStore Log"
    );
    assert_eq!(configured["app"]["debug"], true);
    let package_defaults =
        LoadConfiguration::bootstrap(&root, &environment, |_, _| Ok(Default::default())).unwrap();
    #[cfg(feature = "sanctum")]
    {
        assert_eq!(
            package_defaults.get("sanctum.stateful"),
            Some(json!("localhost:3000,spa.example:8443"))
        );
        let package_override = LoadConfiguration::bootstrap(&root, &environment, |_, _| {
            Ok([("sanctum".into(), json!({"token_prefix": "app_"}))].into())
        })
        .unwrap();
        assert_eq!(
            package_override.get("sanctum.token_prefix"),
            Some(json!("app_"))
        );
        assert_eq!(
            package_override.get("sanctum.stateful"),
            package_defaults.get("sanctum.stateful")
        );
    }
    #[cfg(not(feature = "sanctum"))]
    assert_eq!(package_defaults.get("sanctum"), None);
    assert_eq!(
        configured["app"]["disabled_runners"],
        json!(["queue", "schedul?", "app:*"])
    );
    assert_eq!(configured["app"]["url"], "http://localhost:9081");
    #[cfg(feature = "s3")]
    assert_eq!(
        configured["filesystems"]["disks"]["s3"]["temporary_url"],
        "https://downloads.example.test"
    );
    assert_eq!(configured["cache"]["prefix"], "examplestore-cache-");
    assert_eq!(
        configured["filesystems"]["disks"]["public"]["url"],
        "http://localhost:9081/storage"
    );
    assert_eq!(
        configured["filesystems"]["links"][root.join("site").join("storage").to_str().unwrap()],
        json!(root.join("uploads"))
    );
    assert_eq!(
        configured["mail"]["mailers"]["smtp"]["local_domain"],
        "localhost"
    );
    if starter::SMS_ENABLED {
        assert_eq!(configured["sms"]["default"], "tencent");
        assert_eq!(
            configured["sms"]["drivers"]["aliyun"]["access_key_id"],
            "global-id"
        );
        assert_eq!(
            configured["sms"]["drivers"]["aliyun"]["market"],
            "international"
        );
        assert_eq!(
            configured["sms"]["drivers"]["tencent"]["market"],
            "international"
        );
        assert_eq!(
            configured["sms"]["drivers"]["tencent"]["region"],
            "ap-hongkong"
        );
    }
    assert_eq!(configured["session"]["lifetime"], 90);
    assert_eq!(configured["session"]["secure"], false);
    assert_eq!(configured["session"]["same_site"], Value::Null);
    assert_eq!(configured["session"]["cookie"], "examplestore-session");
    assert_eq!(
        configured["logging"]["channels"]["stack"]["channels"],
        json!(["single", "stderr"])
    );
    assert_eq!(
        configured["database"]["redis"]["default"]["password"],
        Value::Null
    );
    assert_eq!(configured["queue"]["failed"]["database"], "pgsql");
    assert_eq!(
        configured["broadcasting"]["connections"]["reverb"]["options"]["useTLS"],
        false
    );

    fs::write(root.join(".env"),
        "APP_URL=https://example.test\nFILESYSTEM_LOCAL_ROOT=private-files\nFILESYSTEM_PUBLIC_ROOT=uploads\nFILESYSTEM_PUBLIC_URL=https://example.test/media\n"
    ).unwrap();
    let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
    let overridden = config::load(&root, &environment).unwrap();
    assert_eq!(
        overridden["filesystems"]["disks"]["public"]["mount"],
        "/media"
    );
    assert_eq!(
        overridden["filesystems"]["disks"]["public"]["url"],
        "https://example.test/media"
    );
    assert_eq!(
        overridden["filesystems"]["disks"]["public"]["root"],
        json!(root.join("uploads"))
    );

    assert_eq!(
        overridden["filesystems"]["disks"]["local"]["root"],
        json!(root.join("private-files"))
    );

    fs::write(
        root.join(".env"),
        "APP_NAME=ExampleStore\nLOG_SLACK_USERNAME=Operations\n",
    )
    .unwrap();
    let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
    let logging_override = config::load(&root, &environment).unwrap();
    assert_eq!(
        logging_override["logging"]["channels"]["slack"]["username"],
        "Operations"
    );

    let long_name = format!("{}tail", "LongApp".repeat(12));
    for (app_name, expected) in [
        ("  My Shop--V2!  ", "my_shop_v2".to_owned()),
        ("123 Store", "store".to_owned()),
        ("123abc", "abc".to_owned()),
        ("_12_34_Store", "store".to_owned()),
        ("_My___App_", "my_app".to_owned()),
        ("Café Store", "cafe_store".to_owned()),
        (long_name.as_str(), long_name[..63].to_ascii_lowercase()),
        (
            format!("{} -- tail", "A".repeat(62)).as_str(),
            "a".repeat(62),
        ),
    ] {
        fs::write(root.join(".env"), format!("APP_NAME=\"{app_name}\"\n")).unwrap();
        let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
        let values = config::load(&root, &environment).unwrap();
        for connection in ["mysql", "mariadb", "pgsql", "sqlsrv"] {
            let actual = values["database"]["connections"][connection]["database"]
                .as_str()
                .unwrap();
            assert_eq!(actual, expected, "{app_name:?} / {connection}");
            assert!(
                actual.len() <= 63
                    && actual.bytes().all(|byte| byte.is_ascii_lowercase()
                        || byte.is_ascii_digit()
                        || byte == b'_')
            );
        }
        assert_eq!(
            values["database"]["connections"]["sqlite"]["database"],
            json!(root.join("database/database.sqlite"))
        );
    }
    fs::write(
        root.join(".env"),
        "APP_NAME=ExampleStore\nDB_DATABASE=Existing-App.DB\n",
    )
    .unwrap();
    let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
    let values = config::load(&root, &environment).unwrap();
    for connection in ["sqlite", "mysql", "mariadb", "pgsql", "sqlsrv"] {
        assert_eq!(
            values["database"]["connections"][connection]["database"],
            "Existing-App.DB"
        );
    }

    for app_name in ["1234", "中文", "", "!!!", "_12_34_"] {
        fs::write(
            root.join(".env"),
            format!("APP_NAME=\"{app_name}\"\nDB_CONNECTION=mysql\n"),
        )
        .unwrap();
        let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
        let error = config::load(&root, &environment).unwrap_err();
        assert!(matches!(&error, ConfigError::InvalidType { key, .. } if key == "DB_DATABASE"));
        assert!(
            error.to_string().contains("APP_NAME") && error.to_string().contains("set explicitly")
        );

        fs::write(
            root.join(".env"),
            format!("APP_NAME=\"{app_name}\"\nDB_DATABASE=Existing-App.DB\n"),
        )
        .unwrap();
        let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
        let values = config::load(&root, &environment).unwrap();
        for connection in ["sqlite", "mysql", "mariadb", "pgsql", "sqlsrv"] {
            assert_eq!(
                values["database"]["connections"][connection]["database"],
                "Existing-App.DB"
            );
        }
    }
    fs::write(
        root.join(".env"),
        "APP_NAME=!!!\nDB_URL=mysql://localhost/existing_app\n",
    )
    .unwrap();
    let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
    let values = config::load(&root, &environment).unwrap();
    assert_eq!(
        values["database"]["connections"]["mysql"]["url"],
        "mysql://localhost/existing_app"
    );
    assert!(values["database"]["connections"]["mysql"]["database"].is_null());

    for value in ["", "   "] {
        fs::write(root.join(".env"), format!("APP_PUBLIC_PATH=\"{value}\"\n")).unwrap();
        let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
        assert!(matches!(
            config::load(&root, &environment),
            Err(ConfigError::InvalidType { key, .. }) if key == "APP_PUBLIC_PATH"
        ));
    }

    fs::write(root.join(".env"), "SESSION_LIFETIME=invalid\n").unwrap();
    let environment = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
    assert!(matches!(
        config::load(&root, &environment),
        Err(ConfigError::InvalidType { key, .. }) if key == "SESSION_LIFETIME"
    ));
}

#[test]
fn reference_slug_defaults_keep_explicit_session_cache_and_redis_names() {
    let root = std::env::temp_dir().join(format!("alignment-slug-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    for (name, slug) in [
        ("My App", "my-app"),
        ("ExampleStore", "examplestore"),
        ("Café @ Home", "cafe-at-home"),
        ("foo__bar", "foo-bar"),
    ] {
        fs::write(
            root.join(".env"),
            format!("APP_NAME=\"{name}\"\nDB_DATABASE=explicit\n"),
        )
        .unwrap();
        let env = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
        let values = config::load(&root, &env).unwrap();
        assert_eq!(values["session"]["cookie"], format!("{slug}-session"));
        assert_eq!(values["cache"]["prefix"], format!("{slug}-cache-"));
        if openrust::foundation::starter::REDIS_ENABLED {
            assert_eq!(
                values["database"]["redis"]["options"]["prefix"],
                format!("{slug}-database-")
            );
        }
    }
    fs::write(root.join(".env"),"APP_NAME=\"My App\"\nDB_DATABASE=explicit\nSESSION_COOKIE=chosen\nCACHE_PREFIX=cache-chosen\nREDIS_PREFIX=redis-chosen\n").unwrap();
    let env = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
    let values = config::load(&root, &env).unwrap();
    assert_eq!(values["session"]["cookie"], "chosen");
    assert_eq!(values["cache"]["prefix"], "cache-chosen");
    if openrust::foundation::starter::REDIS_ENABLED {
        assert_eq!(
            values["database"]["redis"]["options"]["prefix"],
            "redis-chosen"
        );
    }
}

#[test]
fn supported_locale_environment_preserves_automatic_disabled_and_explicit_states() {
    let root = std::env::temp_dir().join(format!(
        "locale-config-{}",
        openrust::support::Str::random(12)
    ));
    fs::create_dir_all(&root).unwrap();
    for (text, expected) in [
        ("", json!("*")),
        ("APP_SUPPORTED_LOCALES=*\n", json!("*")),
        ("APP_SUPPORTED_LOCALES=\n", json!([])),
        (
            "APP_SUPPORTED_LOCALES=JA,en,zh-Hans\n",
            json!(["ja", "en", "zh-Hans"]),
        ),
    ] {
        fs::write(root.join(".env"), text).unwrap();
        let env = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
        assert_eq!(
            config::load(&root, &env).unwrap()["app"]["supported_locales"],
            expected,
            "{text}"
        );
    }
    for text in [
        "null", "NULL", "(null)", "(NULL)", "zh_CN", "en,,ja", "en,", "[]",
    ] {
        fs::write(root.join(".env"), format!("APP_SUPPORTED_LOCALES={text}\n")).unwrap();
        let env = LoadEnvironmentVariables::bootstrap(&root, None).unwrap();
        assert!(
            config::load(&root, &env)
                .unwrap_err()
                .to_string()
                .contains("APP_SUPPORTED_LOCALES")
        );
    }
    fs::remove_dir_all(root).unwrap();
}
