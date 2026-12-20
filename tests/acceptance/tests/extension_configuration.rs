//! 验证扩展发现、显式发布和编译配置的边界。所有写入均在一次性应用目录中完成。
use acceptance::{Scratch, run, source};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};
static BINARY: Mutex<()> = Mutex::new(());
struct App {
    dir: PathBuf,
    binary: PathBuf,
}
impl App {
    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.binary);
        cmd.current_dir(&self.dir)
            .env("APP_BASE_PATH", &self.dir)
            .env("APP_CONFIG_CACHE", self.dir.join("config.json"))
            .env("APP_PACKAGES_CACHE", self.dir.join("packages.json"))
            .envs([
                ("APP_ENV", "testing"),
                ("CACHE_STORE", "file"),
                ("SESSION_DRIVER", "array"),
                ("QUEUE_CONNECTION", "sync"),
                ("REVERB_ENABLED", "false"),
                ("REVERB_SERVER_PORT", "9123"),
                ("PAY_DRIVER", "alipay"),
            ]);
        cmd
    }
    fn execute(&self, cmd: &mut Command, args: &[&str], ok: bool) -> String {
        let out = self.dir.join("stdout");
        let err = self.dir.join("stderr");
        let status = run(
            cmd.arg("artisan")
                .args(args)
                .stdout(fs::File::create(&out).unwrap())
                .stderr(fs::File::create(&err).unwrap()),
            40,
        );
        let output = fs::read_to_string(out).unwrap() + &fs::read_to_string(err).unwrap();
        assert_eq!(status.success(), ok, "{args:?} {output}");
        output
    }
    fn cli(&self, args: &[&str]) {
        self.execute(&mut self.command(), args, true);
    }
    fn config(&self) -> Value {
        serde_json::from_slice(&fs::read(self.dir.join("config.json")).unwrap()).unwrap()
    }
    fn check(&self, enabled: bool) {
        self.cli(&["package:discover", "--no-interaction"]);
        self.cli(&["config:cache", "--no-interaction"]);
        let config = self.config();
        for name in ["oidc", "reverb", "settings", "pay"] {
            assert_eq!(config.get(name).is_some(), enabled, "{name}");
            assert!(!self.dir.join(format!("config/{name}.rs")).exists());
        }
        if !enabled {
            return;
        }
        assert_eq!(config["oidc"]["providers"], json!({}));
        assert_eq!(config["reverb"]["servers"]["reverb"]["port"], 9123);
        assert_eq!(config["pay"]["default"], "alipay");
        let show = |ok: bool| {
            self.execute(
                self.command().env("REVERB_SERVER_PORT", "invalid"),
                &["config:show", "reverb", "--no-interaction"],
                ok,
            )
        };
        assert!(show(true).contains("9123"));
        let install = || {
            self.cli(&[
                "install:resources",
                "--extensions=oidc,reverb",
                "--no-interaction",
            ])
        };
        install();
        let loader = || fs::read_to_string(self.dir.join("config/mod.rs")).unwrap();
        let installed = loader();
        for name in ["oidc", "reverb"] {
            assert!(self.dir.join(format!("config/{name}.rs")).is_file());
            assert!(
                installed.contains(&format!("mod {name};"))
                    && installed.contains(&format!("{name}::load(env)?"))
            );
        }
        let file = self.dir.join("config/oidc.rs");
        let custom = fs::read_to_string(&file).unwrap() + "\n// application customization\n";
        fs::write(&file, &custom).unwrap();
        install();
        assert_eq!(fs::read_to_string(file).unwrap(), custom);
        assert_eq!(loader(), installed);
        for name in ["settings", "pay"] {
            self.cli(&[
                "vendor:publish",
                &format!("--tag={name}-config"),
                "--no-interaction",
            ]);
            assert!(self.dir.join(format!("config/{name}.rs")).is_file());
            assert!(!loader().contains(&format!("mod {name};")));
        }
        assert_eq!(self.config(), config);
        self.cli(&["config:clear", "--no-interaction"]);
        show(false);
    }
}
fn verify(features: &[&str]) {
    let _lock = BINARY.lock().unwrap_or_else(|e| e.into_inner());
    let src = source();
    let temp = Scratch::new("package-config");
    let dir = temp.path().to_owned();
    fs::create_dir(dir.join("config")).unwrap();
    fs::copy(src.join("config/mod.rs"), dir.join("config/mod.rs")).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname='probe'\nversion='0.0.0'\n",
    )
    .unwrap();
    let app = App {
        dir,
        binary: acceptance::build(&src, features),
    };
    app.check(!features.is_empty());
}
#[test]
fn disabled() {
    verify(&[]);
}
#[test]
fn enabled() {
    verify(&["oidc", "reverb", "settings", "pay"]);
}
fn invalid_secret() -> std::ffi::OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        std::ffi::OsString::from_vec(vec![255])
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        std::ffi::OsString::from_wide(&[0xd800])
    }
}
fn cached_authentication(app: &App, cache: &Path) {
    let command = || {
        let mut cmd = app.command();
        cmd.env("APP_CONFIG_CACHE", cache);
        cmd
    };
    app.execute(&mut command(), &["config:cache"], true);
    let snapshot = fs::read(cache).unwrap();
    let config: Value = serde_json::from_slice(&snapshot).unwrap();
    for name in ["fortify", "passkeys", "passport"] {
        assert!(config.get(name).is_some(), "{name}");
        app.execute(
            command()
                .env("PASSKEYS_USER_HANDLE_SECRET", invalid_secret())
                .env("PASSPORT_PRIVATE_KEY", invalid_secret()),
            &["config:show", name],
            true,
        );
    }
    assert_eq!(snapshot, fs::read(cache).unwrap());
}
#[test]
fn authentication() {
    let _lock = BINARY.lock().unwrap_or_else(|e| e.into_inner());
    let src = source();
    let temp = Scratch::new("auth-config");
    let features = ["fortify", "passport"];
    let app = if let Some(dir) = env::var_os("TEST_EXTENSION_AUTHENTICATION_ROOT") {
        let root = PathBuf::from(dir).canonicalize().unwrap();
        assert!(
            root.starts_with(src.parent().unwrap()) && root.join("config/fortify.rs").is_file()
        );
        let dir = temp.application(&root);
        let binary = acceptance::build(&dir, &features);
        App { dir, binary }
    } else {
        let dir = temp.application(&src);
        let mut app = App {
            dir,
            binary: acceptance::build(&src, &features),
        };
        app.cli(&["fortify:install", "--no-interaction"]);
        app.binary = acceptance::build(&app.dir, &features);
        app
    };
    cached_authentication(&app, &app.dir.join("storage/framework/config.json"));
}
