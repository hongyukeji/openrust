use super::{App, Kind};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Write as _,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
use url::Url;

fn replace_once(file: &Path, needle: &str, value: &str) {
    let text = fs::read_to_string(file).unwrap();
    assert_eq!(text.matches(needle).count(), 1, "{file:?}: {needle}");
    fs::write(file, text.replacen(needle, value, 1)).unwrap();
}
fn files(root: &Path, needle: &str, suffix: &str) -> Vec<PathBuf> {
    fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|file| {
            let name = file.file_name().unwrap().to_str().unwrap();
            name.contains(needle) && name.ends_with(suffix)
        })
        .collect()
}
impl App {
    fn read(&self, key: &str) -> String {
        fs::read_to_string(self.root.join(key)).unwrap()
    }
    fn migrations(&self, needle: &str) -> Vec<PathBuf> {
        files(&self.root.join("database/migrations"), needle, ".rs")
    }
    fn migration(&self, needle: &str) -> PathBuf {
        let mut found = self.migrations(needle);
        assert_eq!(found.len(), 1, "{needle}");
        found.pop().unwrap()
    }
    fn identity(&self) -> BTreeMap<PathBuf, String> {
        let mut paths = self.migrations("");
        paths.extend(files(&self.root.join("storage"), "oauth-", ".key"));
        paths.push(self.root.join(".env"));
        paths
            .into_iter()
            .map(|p| {
                let hash = hex::encode(Sha256::digest(fs::read(&p).unwrap()));
                (p, hash)
            })
            .collect()
    }
    pub(super) fn install_init(&self, url: &Url) {
        let mut settings = self.settings.clone();
        settings.retain(|k, _| {
            ["APP_", "DB_", "SESSION_", "CACHE_", "MAIL_", "BCRYPT_"]
                .iter()
                .any(|s| k.starts_with(s))
        });
        settings.extend([
            ("DB_HOST", url.host_str().unwrap().into()),
            ("DB_PORT", url.port().unwrap().to_string()),
            ("DB_DATABASE", url.path().trim_start_matches('/').into()),
            ("DB_USERNAME", url.username().into()),
            ("DB_PASSWORD", url.password().unwrap().into()),
            ("QUEUE_CONNECTION", "sync".into()),
            ("SMS_DRIVER", "log".into()),
            ("REVERB_ENABLED", "false".into()),
        ]);
        let env = self.root.join(".env");
        let text = settings
            .into_iter()
            .map(|(k, v)| format!("{k}={}\n", serde_json::to_string(&v).unwrap()))
            .collect::<String>();
        let mut file = fs::File::create_new(&env).unwrap();
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .unwrap();
        assert_eq!(
            file.metadata().unwrap().permissions().mode() & 0o777,
            0o600,
            "认证验收的临时目录必须保留 Unix 文件权限"
        );
        file.write_all(text.as_bytes()).unwrap();
        drop(file);
        let result = self.cli(&["install:init", "--no-interaction"]);
        for label in [
            "Application initialized",
            "Loading selected package installers",
            "external configuration pending",
        ] {
            assert!(result.contains(label), "{label}");
        }
        for (name, mode) in [("oauth-private.key", 0o600), ("oauth-public.key", 0o660)] {
            let key = self.root.join("storage").join(name);
            assert_eq!(key.metadata().unwrap().permissions().mode() & 0o777, mode);
        }
        self.serve(true);
        let original = self.identity();
        assert_eq!(self.migrations("create_oauth_").len(), 5);
        assert!(self.read("routes/api.rs").contains("auth:sanctum"));
        assert!(
            self.read("config/auth.rs")
                .contains(r#""driver": "passport""#)
        );
        let config = self.read("config/fortify.rs");
        assert!(config.contains(r#""views":false"#) && config.contains(r#""email-verification""#));
        for args in [
            &["install:init", "--no-interaction"][..],
            &[
                "install:init",
                "--force",
                "--without-migration",
                "--no-interaction",
            ],
            &[
                "passport:install",
                "--without-migration-prompt",
                "--no-interaction",
            ],
            &["fortify:install"],
        ] {
            let result = self.cli(args);
            if args.contains(&"--without-migration") {
                assert!(result.contains("Initialization is not yet complete"));
            }
            assert_eq!(self.identity(), original, "{args:?}");
        }
        let auth = self.root.join("config/auth.rs");
        let before = fs::read(&auth).unwrap();
        replace_once(&auth, r#""driver": "passport""#, r#""driver": "session""#);
        self.call(
            &["install:init", "--extensions=passport", "--no-interaction"],
            false,
        );
        assert!(
            self.read("config/auth.rs")
                .contains(r#""api": {"driver": "session""#)
        );
        fs::write(auth, before).unwrap();
        let key = self.root.join("storage/oauth-public.key");
        let pem = fs::read(&key).unwrap();
        let mode = key.metadata().unwrap().permissions();
        fs::remove_file(&key).unwrap();
        self.call(
            &[
                "install:init",
                "--extensions=passport",
                "--force",
                "--no-interaction",
            ],
            false,
        );
        assert!(!key.exists());
        fs::write(&key, pem).unwrap();
        fs::set_permissions(&key, mode).unwrap();
        assert_eq!(self.identity(), original);
    }
    fn custom_passkey(&self, web: &Path) {
        fs::copy(
            self.root
                .join("vendor/openrust-passkeys/tests/fixtures/custom_passkey.rs"),
            self.root.join("app/models/custom_passkey.rs"),
        )
        .unwrap();
        fs::write(
            self.root.join("app/models/mod.rs"),
            self.read("app/models/mod.rs")
                + "\n#[cfg(feature=\"fortify\")]\npub(crate) mod custom_passkey;\n",
        )
        .unwrap();
        let provider = self.root.join("app/providers/fortify_service_provider.rs");
        replace_once(
            &provider,
            ".use_user_model::<User>();",
            r#".use_user_model::<User>();
         app.make::<openrust_fortify::passkeys::Passkeys>().await?.use_passkey_model::<crate::app::models::custom_passkey::CustomPasskey>();
         crate::app::models::custom_passkey::observe::<User>(app).await?;"#,
        );
        let migration = self.migration("create_passkeys_table");
        replace_once(
            &migration,
            r#".create("passkeys","#,
            r#".create("custom_passkeys","#,
        );
        replace_once(&migration, ".id()", r#".id_with("pk")"#);
        replace_once(
            &migration,
            r#"drop_if_exists("passkeys")"#,
            r#"drop_if_exists("custom_passkeys")"#,
        );
        let marker = r#"let mode=request.route("mode").unwrap_or_default();"#;
        replace_once(
            web,
            marker,
            &format!(
                "{marker}\n{}",
                r#"#[cfg(feature="fortify")]
       if mode=="events" { return openrust::http::Response::json(openrust::http::StatusCode::OK,crate::app::models::custom_passkey::report()); }"#
            ),
        );
    }
    pub(super) fn scaffold(&self) {
        assert!(
            self.cli(&["fortify:install", "--help"])
                .contains("Install all of the Fortify resources")
        );
        self.call(&["fortify:install", "--force"], false);
        assert!(
            self.cli(&["fortify:install"])
                .contains("Fortify scaffolding installed successfully.")
        );
        let migration = self.migration("add_two_factor_columns");
        let original = fs::read(&migration).unwrap();
        let action = "app/actions/fortify/create_new_user.rs";
        fs::write(
            self.root.join(action),
            self.read(action) + "\n// application customization preserved\n",
        )
        .unwrap();
        self.cli(&["fortify:install"]);
        assert!(
            self.read(action)
                .contains("application customization preserved")
        );
        assert_eq!(fs::read(migration).unwrap(), original);
        let passkeys = matches!(self.kind, Kind::Passkeys | Kind::Custom);
        if self.kind != Kind::Init {
            let config = self.root.join("config/fortify.rs");
            replace_once(&config, r#""views":true"#, r#""views":false"#);
            replace_once(
                &config,
                r#""two-factor-authentication","passkeys"]"#,
                if passkeys {
                    r#""two-factor-authentication","email-verification","passkeys"]"#
                } else {
                    r#""two-factor-authentication","email-verification"]"#
                },
            );
        }
        let web = self.root.join("routes/web.rs");
        let start = "pub fn routes(route: &mut Router) {";
        let mut routes = format!(
            "{start}\n{}",
            r#"
        route.get("/fortify-acceptance-state",fortify_acceptance_state);
        route.get("/reset-password/{token}",fortify_acceptance_state).name("password.reset");
    "#
        );
        if passkeys {
            routes.push_str(
                r#"
        #[cfg(feature="fortify")]
        {
            route.post("/passkeys-acceptance-cascade",passkeys_acceptance_cascade);
            route.get("/passkeys-acceptance-list",passkeys_acceptance_list);
        }
        route.get("/passkeys-acceptance-policy/{mode}",passkeys_acceptance_policy);
        "#,
            );
        }
        replace_once(&web, start, &routes);
        let mut source = self.read("routes/web.rs") + include_str!("state.stub");
        if passkeys {
            source.push_str(include_str!("passkeys.stub"));
        }
        fs::write(&web, source).unwrap();
        if self.kind == Kind::Custom {
            self.custom_passkey(&web);
        }
        if self.kind == Kind::Init {
            let api = self.root.join("routes/api.rs");
            replace_once(
                &api,
                start,
                &format!(
                    "{start}\n{}",
                    r#"
           #[cfg(all(feature="passport",feature="sanctum"))]
           route.get("/init-auth-tokens",init_auth_tokens);
           #[cfg(feature="passport")]
           route.get("/init-passport-user",init_passport_user).middleware_name("auth:api");
       "#
                ),
            );
            fs::write(
                &api,
                self.read("routes/api.rs") + include_str!("../../../support/init_auth.rs"),
            )
            .unwrap();
            self.cli(&[
                "passport:client",
                "--personal",
                "--name=Init acceptance",
                "--provider=users",
                "--no-interaction",
            ]);
        }
    }
}
