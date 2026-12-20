//! 两次重编真实应用，核对根命令、已发布配置与 OAuth 迁移。
#[path = "../../support/child.rs"]
mod child;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
use acceptance::{Scratch, run, source, target_dir};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    net::TcpStream,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
const KEYS: [&str; 2] = ["oauth-public.key", "oauth-private.key"];
fn pair(dir: &Path) -> [Vec<u8>; 2] {
    KEYS.map(|name| Sha256::digest(fs::read(dir.join(name)).unwrap()).to_vec())
}
struct App {
    dir: PathBuf,
    db: db::Database,
}
impl App {
    fn configure(&self, cmd: &mut Command) {
        self.db.configure(cmd);
        cmd.current_dir(&self.dir)
            .env("APP_BASE_PATH", &self.dir)
            .envs([
                ("APP_ENV", "production"),
                ("APP_DEBUG", "false"),
                ("APP_DISABLED_RUNNERS", "queue,schedule,reverb,grpc"),
                (
                    "APP_KEY",
                    "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
                ),
                ("DB_PREFIX", ""),
                ("PASSPORT_CONNECTION", "mysql"),
                ("SESSION_DRIVER", "array"),
                ("CACHE_STORE", "array"),
            ]);
        for key in [
            "APP_CONFIG_CACHE",
            "APP_PACKAGES_CACHE",
            "APP_ROUTES_CACHE",
            "APP_EVENTS_CACHE",
            "APP_VIEW_CACHE",
            "APP_STORAGE_PATH",
            "PASSPORT_PRIVATE_KEY",
            "PASSPORT_PUBLIC_KEY",
        ] {
            cmd.env_remove(key);
        }
    }
    fn main(&self) -> Command {
        let mut cmd = Command::new(
            target_dir()
                .join("debug")
                .join(format!("main{}", env::consts::EXE_SUFFIX)),
        );
        self.configure(&mut cmd);
        cmd
    }
    fn invoke(&self, cmd: &mut Command, code: i32, timeout: u64) -> String {
        let temp = Scratch::new("passport-out");
        let out = temp.path().join("out");
        let err = temp.path().join("err");
        let status = run(
            cmd.stdout(fs::File::create_new(&out).unwrap())
                .stderr(fs::File::create_new(&err).unwrap()),
            timeout,
        );
        let stdout = fs::read_to_string(out).unwrap();
        let stderr = fs::read_to_string(err).unwrap();
        assert!(
            !stdout.contains("BEGIN PRIVATE KEY") && !stderr.contains("BEGIN PRIVATE KEY"),
            "命令输出泄露了私钥"
        );
        assert_eq!(status.code(), Some(code), "{stdout} {stderr}");
        stdout
    }
    fn cli(&self, args: &[&str], code: i32) -> String {
        self.invoke(self.main().arg("artisan").args(args), code, 60)
    }
    fn compile(&self) {
        let mut cmd = acceptance::cargo();
        self.configure(&mut cmd);
        self.invoke(
            cmd.args([
                "build",
                "--locked",
                "--bin",
                "main",
                "--features",
                "passport",
            ]),
            0,
            900,
        );
    }
    fn tables(&self) -> Vec<String> {
        self.db.column(
            "SELECT table_name FROM information_schema.tables WHERE table_schema=DATABASE()",
        )
    }
    fn keys(&self) {
        let storage = self.dir.join("storage");
        fs::create_dir_all(&storage).unwrap();
        assert!(self.cli(&["passport:keys", "--help"], 0).contains("4096"));
        assert!(
            self.cli(&["passport:keys"], 0)
                .contains("Encryption keys generated successfully.")
        );
        let before = pair(&storage);
        assert!(
            self.cli(&["passport:keys"], 1)
                .contains("Encryption keys already exist")
        );
        assert_eq!(pair(&storage), before);
        assert!(
            self.cli(&["passport:keys", "--force", "--length=2048"], 0)
                .contains("Encryption keys generated successfully.")
        );
        assert_ne!(pair(&storage), before);
        assert!(
            fs::read_to_string(storage.join(KEYS[1]))
                .unwrap()
                .starts_with("-----BEGIN PRIVATE KEY-----")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                KEYS.map(|name| fs::metadata(storage.join(name))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777),
                [0o660, 0o600]
            );
        }
        self.cli(&["passport:keys", "--force", "--length=invalid"], 1);
    }
    fn publish(&self) {
        let migrate = ["migrate", "--force"];
        self.cli(&migrate, 0);
        assert!(!self.tables().contains(&"oauth_clients".into()));
        for _ in 0..2 {
            self.cli(&["vendor:publish", "--tag=passport-migrations"], 0);
            assert_eq!(
                fs::read_dir(self.dir.join("database/migrations"))
                    .unwrap()
                    .filter(|entry| {
                        let name = entry.as_ref().unwrap().file_name().into_string().unwrap();
                        name.contains("_create_oauth_") && name.ends_with(".rs")
                    })
                    .count(),
                5
            );
        }
        let cmd = ["vendor:publish", "--tag=passport-config"];
        self.cli(&cmd, 0);
        let config = self.dir.join("config/passport.rs");
        let text = fs::read_to_string(&config)
            .unwrap()
            .replace(r#""guard": "web""#, r#""guard": "staff""#);
        assert!(text.contains(r#""staff""#));
        fs::write(&config, &text).unwrap();
        self.cli(&cmd, 0);
        assert_eq!(fs::read_to_string(config).unwrap(), text);
        let module = self.dir.join("config/mod.rs");
        let src = fs::read_to_string(&module).unwrap();
        assert!(!src.contains("mod passport;"));
        let auth = r#"("auth".to_owned(), auth::load(env)?),"#;
        assert_eq!(src.matches(auth).count(), 1);
        assert_eq!(src.matches("mod view;").count(), 1);
        fs::write(
            &module,
            src.replace("mod view;", "mod view;\nmod passport;")
                .replace(
                    auth,
                    &format!("{auth}\n        (\"passport\".to_owned(), passport::load(env)?),"),
                ),
        )
        .unwrap();
        self.compile();
        assert!(self.cli(&["config:show", "passport"], 0).contains("staff"));
        self.cli(&migrate, 0);
        let tables = self.tables();
        for name in [
            "auth_codes",
            "access_tokens",
            "refresh_tokens",
            "clients",
            "device_codes",
        ] {
            assert!(tables.contains(&format!("oauth_{name}")));
        }
        assert!(self.cli(&migrate, 0).contains("Nothing to migrate"));
        self.cli(&["migrate:status"], 0);
        self.cli(&["config:cache"], 0);
        self.invoke(
            self.main()
                .env("PASSPORT_CONNECTION", "not-a-connection")
                .args(["artisan", "migrate:status"]),
            0,
            60,
        );
        self.cli(&["config:clear"], 0);
        self.cli(&["migrate:rollback", "--force"], 0);
        assert!(!self.tables().contains(&"oauth_clients".into()));
        self.cli(&migrate, 0);
        self.cli(&["migrate:fresh", "--force"], 0);
        assert!(self.tables().contains(&"oauth_device_codes".into()));
        let storage = self.dir.join("storage");
        let before = pair(&storage);
        let custom = self.dir.join("storage-custom");
        fs::create_dir(&custom).unwrap();
        self.invoke(
            self.main().env("APP_STORAGE_PATH", &custom).args([
                "artisan",
                "passport:keys",
                "--length=2048",
            ]),
            0,
            60,
        );
        assert!(KEYS.iter().all(|name| custom.join(name).is_file()));
        assert_eq!(before, pair(&storage));
    }
    fn http(&self, enabled: bool) {
        let mut command = self.main();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x200);
        }
        let mut server = http::Server::launch(&mut command);
        let get = |path: &str, accept: &str| {
            http::request(
                server.address,
                "GET",
                path,
                accept,
                [],
                "",
                Duration::from_secs(10),
            )
            .unwrap()
        };
        assert_eq!(get("/up", "*/*").status(), 200);
        assert_eq!(get("/", "*/*").status(), 200);
        let token = get("/oauth/token", "application/json");
        if enabled {
            assert_eq!(token.status(), 405);
            assert_eq!(token.header("allow"), Some("POST"));
        } else {
            assert_eq!(token.status(), 404);
        }
        let unknown = get("/oauth/missing", "application/json");
        assert_eq!(unknown.status(), 404);
        assert!(
            unknown
                .header("content-type")
                .unwrap()
                .contains("application/json")
        );
        serde_json::from_str::<serde_json::Value>(&unknown.body).unwrap();
        assert!(
            token
                .header("content-type")
                .unwrap()
                .contains("application/json")
        );
        serde_json::from_str::<serde_json::Value>(&token.body).unwrap();
        let missing = get("/missing", "*/*");
        assert_eq!(missing.status(), 404);
        assert!(
            missing
                .header("content-type")
                .unwrap()
                .contains("text/html")
        );
        let pid = server.child.id();
        assert_ne!(pid, 0);
        #[cfg(unix)]
        assert!(
            Command::new("kill")
                .args(["-INT", &pid.to_string()])
                .status()
                .unwrap()
                .success()
        );
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GenerateConsoleCtrlEvent(event: u32, group: u32) -> i32;
            }
            // Windows 只向本次新建的进程组发送 Ctrl+Break。
            assert_ne!(unsafe { GenerateConsoleCtrlEvent(1, pid) }, 0);
        }
        assert!(child::wait(&mut server.child, 20).success());
        assert!(TcpStream::connect(server.address).is_err());
        let socket =
            socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None).unwrap();
        socket.set_reuse_address(true).unwrap();
        socket.bind(&server.address.into()).unwrap();
    }
    fn optional(&self) {
        let run = |args: &[&str], expected: i32| {
            let mut cmd = Command::new(self.dir.join(if cfg!(windows) {
                "artisan.bat"
            } else {
                "artisan"
            }));
            self.configure(&mut cmd);
            self.invoke(cmd.args(args), expected, 900)
        };
        run(&["inspire"], 0);
        self.cli(&["passport:keys", "--help"], 1);
        self.http(false);
        let manifest = self.dir.join("Cargo.toml");
        let src = fs::read_to_string(&manifest).unwrap();
        assert!(!src.contains("\ndefault = ") && src.matches("[features]\n").count() == 1);
        fs::write(
            manifest,
            src.replacen("[features]\n", "[features]\ndefault = [\"passport\"]\n", 1),
        )
        .unwrap();
        run(&["passport:keys", "--help"], 0);
        self.http(true);
        assert!(run(&["passport:keys"], 1).contains("Encryption keys already exist"));
    }
}
#[test]
fn passport_install() {
    db::isolated("passport_install", "mysql", || {
        let scratch = Scratch::new("passport");
        let db = db::Database::new("mysql", scratch.path());
        let id = env::var("ACCEPTANCE_MYSQL_CONTAINER").unwrap();
        assert!(
            service::inspect(&id, "Name")
                .as_str()
                .unwrap()
                .starts_with("/openrust-acceptance-")
        );
        let app = App {
            dir: scratch.application(&source()),
            db,
        };
        app.compile();
        app.keys();
        app.publish();
        app.http(true);
        app.optional();
    });
}
