use super::App;
use acceptance::{Scratch, run};
use rusqlite::types::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub const VITE: &str = r#"{"resources/js/app.tsx":{"file":"assets/app.js","isEntry":true}}"#;
struct Worker(Child);
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl App<'_> {
    pub(super) fn prepare(&self) -> Vec<(PathBuf, Vec<u8>)> {
        self.db()
            .execute_batch(
                "CREATE TABLE acceptance (data TEXT); INSERT INTO acceptance VALUES ('keep');",
            )
            .unwrap();
        let database = self.work.join("application.sqlite");
        let database = database
            .to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('$', "\\$")
            .replace('\n', "\\n");
        let environment = [
            "APP_NAME=ExtensionAcceptance",
            "APP_ENV=local",
            "APP_KEY=base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            "QUEUE_CONNECTION=database",
            "QUEUE_FAILED_DRIVER=database-uuids",
            "CACHE_STORE=array",
            "SESSION_DRIVER=array",
            "DB_CONNECTION=sqlite",
        ];
        self.write(
            ".env",
            &format!("{}\nDB_DATABASE=\"{database}\"\n", environment.join("\n")),
        );
        self.write(
            "routes/web.rs",
            &(self.text("routes/web.rs") + "\n// Existing application customization.\n"),
        );
        let mut names = vec![".env", "routes/web.rs", "Cargo.lock", "config/queue.rs"];
        for name in [
            "config/extension_acceptance.txt",
            "public/extension_acceptance.txt",
        ] {
            self.write(name, "Existing application customization.\n");
            names.push(name);
        }
        if self.feature == "grpc" {
            self.write(
                "routes/grpc.rs",
                &(self.text(
                    "vendor/openrust-framework/src/foundation/console/stubs/grpc-routes.stub",
                ) + "\n// 已有应用的自定义说明。\n"),
            );
            names.push("routes/grpc.rs");
        } else {
            names.push("bootstrap/app.rs");
        }
        if self.feature == "sms" {
            let bootstrap = self.text("bootstrap/app.rs");
            let middleware = "        .with_middleware(";
            let routing = "        .with_routing(|routing, _| { routing.commands(extension_management_commands); })";
            let commands = concat!(
                "\nuse openrust::{console::ConsoleError, support::facades::Artisan};\n",
                "include!(\"../tests/support/extension_management_console.rs\");\n",
            );
            assert_eq!(bootstrap.matches(middleware).count(), 1);
            self.write(
                "bootstrap/app.rs",
                &(bootstrap.replace(middleware, &format!("{routing}\n{middleware}")) + commands),
            );
        }
        let dir = self.work.join("public/build");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("manifest.json"), VITE).unwrap();
        fs::create_dir(self.work.join("cache")).unwrap();
        fs::create_dir(self.work.join("storage")).unwrap();
        let migrations = Path::new("database/migrations");
        let migration_files = fs::read_dir(self.root.join(migrations))
            .unwrap()
            .map(|entry| PathBuf::from(entry.unwrap().file_name()))
            .filter(|file| file.extension().is_some_and(|extension| extension == "rs"))
            .map(|file| migrations.join(file));
        names
            .into_iter()
            .map(PathBuf::from)
            .chain(migration_files)
            .map(|path| {
                let contents = fs::read(self.root.join(&path)).unwrap();
                (path, contents)
            })
            .collect()
    }
    pub(super) fn configure(&self, cmd: &mut Command) {
        const KEEP: &[&str] = &[
            "PATH",
            "HOME",
            "TMPDIR",
            "TEMP",
            "TMP",
            "SYSTEMROOT",
            "SYSTEMDRIVE",
            "WINDIR",
            "USERPROFILE",
            "LOCALAPPDATA",
            "APPDATA",
            "PROGRAMDATA",
            "PROGRAMFILES",
            "PROGRAMFILES(X86)",
            "COMSPEC",
            "PATHEXT",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "NO_PROXY",
            "CC",
            "CXX",
            "SDKROOT",
            "INCLUDE",
            "LIB",
            "LIBPATH",
            "VCINSTALLDIR",
            "VCTOOLSINSTALLDIR",
            "VSINSTALLDIR",
            "WINDOWSSDKDIR",
            "WINDOWSSDKVERSION",
            "CARGO",
            "RUSTFLAGS",
            "RUSTC",
            "RUSTDOC",
        ];
        for (key, _) in env::vars_os() {
            let name = key.to_string_lossy();
            let name = if cfg!(windows) {
                name.to_ascii_uppercase().into()
            } else {
                name
            };
            if !KEEP.contains(&name.as_ref())
                && !name.starts_with("CARGO_")
                && !name.starts_with("RUSTUP_")
            {
                cmd.env_remove(key);
            }
        }
        cmd.current_dir(&self.root)
            .env("APP_BASE_PATH", &self.root)
            .env("APP_STORAGE_PATH", self.work.join("storage"))
            .env("APP_CONFIG_CACHE", self.work.join("cache/config.json"))
            .env("APP_PACKAGES_CACHE", self.work.join("cache/packages.json"))
            .env("APP_ROUTES_CACHE", self.work.join("cache/routes.json"))
            .env("APP_EVENTS_CACHE", self.work.join("cache/events.json"))
            .env("EXTENSION_ACCEPTANCE_MARKERS", self.work);
    }
    fn invoke(&self, cmd: &mut Command, status: i32) -> String {
        self.configure(cmd);
        let scratch = Scratch::new("extension-command");
        let file = scratch.path().join("output");
        let output = fs::File::create_new(&file).unwrap();
        let result = run(cmd.stdout(output.try_clone().unwrap()).stderr(output), 1200);
        let text = fs::read_to_string(file).unwrap();
        assert_eq!(result.code(), Some(status), "{:?} {text}", cmd.get_args());
        text
    }
    pub(super) fn build(&self, phase: &str) {
        println!("{} {phase}", self.feature);
        self.invoke(
            acceptance::cargo().args(["build", "--locked", "--bin", "main"]),
            0,
        );
    }
    pub(super) fn execute(&self, program: &Path, args: &[&str], status: i32) -> String {
        self.invoke(
            Command::new(program)
                .arg("artisan")
                .args(args)
                .arg("--no-interaction"),
            status,
        )
    }
    pub(super) fn cli(&self, args: &[&str]) -> String {
        self.execute(&self.binary, args, 0)
    }
    pub(super) fn jobs(&self, installed: &str) {
        self.cli(&["extension-test:enqueue"]);
        let queued = || self.rows("SELECT id,payload,reserved_at FROM jobs");
        let deny = || {
            let pending = self.execute(&self.binary, &["uninstall:sms", "--offline"], 1);
            assert!(pending.contains("队列连接 database"));
            assert_eq!(self.manifest(), installed);
        };
        let before = queued();
        assert_eq!(before.len(), 1);
        assert_eq!(before[0][2], Value::Null);
        deny();
        assert_eq!(before, queued());
        let mut cmd = Command::new(&self.binary);
        self.configure(&mut cmd);
        let mut worker = Worker(
            cmd.args([
                "artisan",
                "queue:work",
                "database",
                "--queue=extension-acceptance",
                "--once",
            ])
            .stdin(Stdio::null())
            .spawn()
            .unwrap(),
        );
        let end = Instant::now() + Duration::from_secs(15);
        while !self.work.join("ready").exists() {
            assert!(worker.0.try_wait().unwrap().is_none() && Instant::now() < end);
            thread::sleep(Duration::from_millis(50));
        }
        let active = queued();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0][..2], before[0][..2]);
        assert_ne!(active[0][2], Value::Null);
        deny();
        assert_eq!(active, queued());
        fs::File::create_new(self.work.join("release")).unwrap();
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(result) = worker.0.try_wait().unwrap() {
                assert!(result.success());
                break;
            }
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(
            fs::read(self.work.join("finished")).unwrap(),
            b"completed\n"
        );
    }
}
