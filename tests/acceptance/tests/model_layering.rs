//! 在独立应用中实测默认模型、生成器和三种安装器。每个阶段都检查原有定制。
#[path = "model_layering/contract.rs"]
mod contract;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "../../../vendor/openrust-framework/tests/model_layering_parser/syntax.rs"]
mod syntax;
use acceptance::{Scratch, run, source, target_dir};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const STUB: &str = "vendor/openrust-framework/src/foundation/console/stubs/model.rs.stub";
const USER: &str = "app/models/user.rs";
const CUSTOM: &str = include_str!("model_layering/custom_user.rs.stub");
const FEATURES: &str = "sanctum,passport,fortify";

struct App {
    root: PathBuf,
    database: db::Database,
}

fn expected(output: &str) {
    assert_eq!(
        serde_json::from_str::<Value>(output.trim()).unwrap(),
        json!({"table":"layering_probes","custom":"custom-stub","field":"email","user":"retained","verified":true,"sensitive_hidden":true,"misplaced_hidden_rejected":true})
    );
}

impl App {
    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap()
    }
    fn write(&self, path: &str, data: &str) {
        fs::write(self.root.join(path), data).unwrap()
    }
    fn append(&self, path: &str, data: &str) {
        self.write(path, &(self.read(path) + data))
    }
    fn edit(&self, path: &str, from: &str, to: &str) {
        let before = self.read(path);
        assert!(before.contains(from), "{path} 未找到 {from}");
        self.write(path, &before.replacen(from, to, 1));
    }
    fn sources(&self, dirs: &[&str]) -> BTreeMap<PathBuf, Vec<u8>> {
        fn collect(dir: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
            for item in fs::read_dir(dir).unwrap() {
                let item = item.unwrap();
                let path = item.path();
                if item.file_type().unwrap().is_dir() {
                    collect(&path, files)
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    files.insert(path.clone(), fs::read(path).unwrap());
                }
            }
        }
        let mut files = BTreeMap::new();
        for dir in dirs {
            collect(&self.root.join(dir), &mut files)
        }
        files
    }
    fn configure(&self, c: &mut Command) {
        self.database.configure(c);
        c.current_dir(&self.root)
            .env("APP_BASE_PATH", &self.root)
            .envs([
                ("APP_ENV", "testing"),
                ("APP_DEBUG", "false"),
                ("APP_LOCALE", "en"),
                (
                    "APP_KEY",
                    "base64:YWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWE=",
                ),
                ("APP_URL", "http://127.0.0.1"),
                ("APP_HOST", "127.0.0.1"),
                ("DB_PREFIX", "ml_"),
                ("CACHE_STORE", "array"),
                ("SESSION_DRIVER", "array"),
                ("QUEUE_CONNECTION", "sync"),
                ("MAIL_MAILER", "array"),
                ("BCRYPT_ROUNDS", "4"),
                ("APP_DISABLED_RUNNERS", "queue,schedule,reverb,grpc"),
                ("NO_COLOR", "1"),
                ("CARGO_PROFILE_DEV_DEBUG", "0"),
                ("CARGO_PROFILE_TEST_DEBUG", "0"),
            ]);
        for key in [
            "APP_CONFIG_CACHE",
            "APP_PACKAGES_CACHE",
            "APP_ROUTES_CACHE",
            "APP_EVENTS_CACHE",
            "APP_VIEW_CACHE",
            "APP_STORAGE_PATH",
        ] {
            c.env_remove(key);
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
    fn compile(&self, features: bool) {
        let mut cmd = acceptance::cargo();
        self.configure(&mut cmd);
        cmd.args(["build", "--locked", "--bin", "main"]);
        if features {
            cmd.args(["--features", FEATURES]);
        }
        assert!(run(&mut cmd, 900).success());
    }
    fn cli(&self, args: &[&str]) -> String {
        self.artisan(args, true)
    }
    fn artisan(&self, args: &[&str], success: bool) -> String {
        let dir = Scratch::new("layering-output");
        let path = dir.path().join("command");
        let log = fs::File::create_new(&path).unwrap();
        let status = run(
            self.main()
                .arg("artisan")
                .args(args)
                .stdout(log.try_clone().unwrap())
                .stderr(log),
            900,
        );
        let result = fs::read_to_string(path).unwrap();
        assert_eq!(status.success(), success, "{args:?} {status} {result}");
        result
    }
    fn http(&self, installed: bool) {
        let mut server = http::Server::launch(&mut self.main());
        let get = |path| server.send("GET", path, "*/*", None);
        assert_eq!(get("/up").status(), 200);
        assert_eq!(get("/").status(), 200);
        if installed {
            assert_eq!(get("/api/layering-private").status(), 401);
            let reply = get("/layering-probe");
            assert_eq!(reply.status(), 200, "{}", reply.body);
            expected(&reply.body);
        }
        #[cfg(unix)]
        {
            use rustix::process::{Pid, Signal, kill_process};
            kill_process(
                Pid::from_raw(server.child.id().try_into().unwrap()).unwrap(),
                Signal::INT,
            )
            .unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
            loop {
                if let Some(status) = server.child.try_wait().unwrap() {
                    assert!(status.success());
                    break;
                }
                assert!(std::time::Instant::now() < deadline, "应用未按时关停");
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        #[cfg(not(unix))]
        server.child.kill().unwrap();
    }
    fn install(&self) {
        contract::model(&self.read(USER)).unwrap();
        self.compile(false);
        self.http(false);
        self.cli(&["migrate", "--force"]);
        self.edit(USER,r#"fillable = ["name", "email", "password"]"#,r#"fillable = ["name", "email", "password", "two_factor_secret", "two_factor_recovery_codes"]"#);
        self.append(USER, CUSTOM);
        self.cli(&["make:model", "LayeringProbe"]);
        self.cli(&[
            "make:model",
            "FieldProbe",
            "--fields",
            "--table=users",
            "--database=mysql",
        ]);
        for name in ["layering_probe", "field_probe"] {
            contract::model(&self.read(&format!("app/models/{name}.rs"))).unwrap();
        }
        let stub = "stubs/model.rs.stub";
        fs::create_dir_all(self.root.join("stubs")).unwrap();
        let template = self.read(STUB)
            + "\nimpl {{model}} { pub fn stub_marker() -> &'static str { \"custom-stub\" } }\n";
        self.write(stub, &template);
        let generate = ["make:model", "CustomizedProbe"];
        self.cli(&generate);
        let custom = "app/models/customized_probe.rs";
        contract::model(&self.read(custom)).unwrap();
        self.append(custom, "\n// 保留已有模型定制\n");
        let original = self.read(custom);
        self.artisan(&generate, false);
        assert_eq!(self.read(custom), original);
        let models = || {
            let mut files = self.sources(&["app/models"]);
            files.remove(&self.root.join(USER)).unwrap();
            files
        };
        let retained = models();
        for (phase, args) in [
            (
                "sanctum",
                &["install:api", "--without-migration-prompt"][..],
            ),
            (
                "passport",
                &[
                    "install:api",
                    "--passport",
                    "--without-migration-prompt",
                    "--no-interaction",
                ],
            ),
            ("fortify", &["fortify:install"]),
        ] {
            if phase == "fortify" {
                self.compile(true)
            }
            let before = self.read(USER);
            self.cli(args);
            let after = self.read(USER);
            let baseline = if phase == "fortify" {
                contract::fortify_input(&before)
            } else {
                before
            };
            contract::delta(&baseline, &after, phase).unwrap();
            contract::installed(&after, phase).unwrap();
            contract::model(&after).unwrap();
            self.cli(args);
            assert_eq!(self.read(USER), after);
            contract::delta(&after, &self.read(USER), phase).unwrap();
            assert_eq!(self.read(stub), template);
            assert!(models() == retained, "{phase} 改变了其他模型");
            assert!(after.contains(CUSTOM));
            eprintln!("{phase} 首装和重跑通过");
        }
        let user = self.read(USER);
        let unsupported = user.replacen("hidden = [", "hidden = [CUSTOM_HIDDEN, ", 1);
        assert_ne!(unsupported, user);
        for (invalid, reason) in [
            (unsupported, "无法安全识别 User"),
            (format!("{user}\nfn broken( {{"), "User 源码"),
        ] {
            self.write(USER, &invalid);
            let snapshot = || self.sources(&["app", "config", "bootstrap", "database/migrations"]);
            let before = snapshot();
            let failure = self.artisan(&["fortify:install"], false);
            assert!(failure.contains(reason), "{failure}");
            assert!(snapshot() == before, "Fortify 拒绝定制源码前已改写文件");
        }
        self.write(USER, &user);
        self.cli(&["fortify:install"]);
        assert_eq!(self.read(USER), user);
    }

    fn exercise(&self) {
        contract::actions(&self.root);
        let config = "config/fortify.rs";
        self.edit(config, r#""views":true"#, r#""views":false"#);
        self.edit(
            config,
            r#""two-factor-authentication","passkeys"]"#,
            r#""two-factor-authentication","email-verification"]"#,
        );
        let action = "app/actions/fortify/create_new_user.rs";
        self.append(action, "\n// 保留已有 Action 定制\n");
        let original = self.read(action);
        let misplaced=self.read(STUB).replace("{{model}}","MisplacedHiddenProbe").replace("{{table_reference}}","\"users\"").replace("{{connection}}","")
 .replace(r#"ModelMetadata::new("users")"#,r#"ModelMetadata::new("users").fillable(&["two_factor_secret","two_factor_recovery_codes"]).hidden(&["password","remember_token"])"#);
        self.write("app/models/misplaced_hidden_probe.rs", &misplaced);
        self.append("app/models/mod.rs","\npub(crate) mod layering_probe;\npub(crate) mod field_probe;\npub(crate) mod customized_probe;\npub(crate) mod misplaced_hidden_probe;\n");
        self.append("app/services/mod.rs", "\npub(crate) mod layering_probe;\n");
        self.write(
            "app/services/layering_probe.rs",
            include_str!("model_layering/service.rs.stub"),
        );
        self.append(
            "app/console/commands/mod.rs",
            &format!("\n{}", include_str!("model_layering/command.rs.stub")),
        );
        self.edit("routes/api.rs","    route.get(\"/\",","    route.get(\"/layering-private\", ApiController::index).middleware_name(\"auth:sanctum\");\n    route.get(\"/\",");
        self.edit(
            "routes/web.rs",
            "    route.get(\"/\",",
            "    route.get(\"/layering-probe\", layering_probe);\n    route.get(\"/\",",
        );
        self.append("routes/web.rs",r#"
fn layering_probe(_: &mut openrust::http::Request) -> openrust::http::HttpFuture<'_, Result<openrust::http::Response, openrust::http::HttpError>> {
 Box::pin(async { Ok(openrust::http::Response::from(crate::app::services::layering_probe::run().await?)) })
}
"#);
        self.compile(true);
        self.cli(&["fortify:install"]);
        assert_eq!(self.read(action), original);
        self.cli(&["migrate", "--force"]);
        assert!(self.cli(&["migrate:status"]).contains("Ran"));
        let routes = self.cli(&["route:list"]);
        assert!(routes.contains("layering-probe") && routes.contains("api/layering-private"));
        expected(&self.cli(&["layering:probe"]));
        self.http(true);
        for args in [
            &["fmt", "-p", "openrust"][..],
            &[
                "clippy",
                "--locked",
                "--features",
                FEATURES,
                "--bin",
                "main",
                "--",
                "-D",
                "warnings",
            ],
        ] {
            let mut cmd = Command::new("rustup");
            self.configure(&mut cmd);
            assert!(run(cmd.args(["run", "stable", "cargo"]).args(args), 900).success());
        }
        self.cli(&["migrate:rollback", "--force"]);
    }
}
#[test]
fn generated_application() {
    db::isolated("generated_application", "mysql", || {
        let scratch = Scratch::new("model-layering");
        let root = source();
        let db = db::Database::new("mysql", scratch.path());
        let installed = env::var_os("MODEL_LAYERING_INSTALLED").map(|p| {
            let path = PathBuf::from(p).canonicalize().unwrap();
            assert!(path.starts_with(root.parent().unwrap()) && path.ends_with("generated"));
            assert!(
                fs::read_to_string(path.join(USER))
                    .unwrap()
                    .contains(CUSTOM)
            );
            path
        });
        let app = App {
            root: scratch.application(installed.as_deref().unwrap_or(&root)),
            database: db,
        };
        if installed.is_none() {
            app.install()
        } else {
            eprintln!("复验已安装应用，不计入首装验收");
        }
        app.exercise();
    });
}
