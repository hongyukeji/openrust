//! 逐个安装、停用并重装官方扩展。每项使用独立数据库和运行目录，应用源码在组间还原。
#[path = "extension_management/host.rs"]
mod host;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "extension_management/verify.rs"]
mod verify;
use acceptance::{Scratch, source};
use rusqlite::{Connection, types::Value};
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
};
use toml_edit::DocumentMut;

const MODULES: [(&str, &str); 3] = [
    ("blog", "blog-articles"),
    ("cms", "cms-sections"),
    ("forum", "forum-topics"),
];
// 两个特性供构建或应用预设使用，没有独立安装命令。
const BUILD_ONLY_FEATURES: [&str; 2] = ["standalone", "admin-excel"];
struct App<'a> {
    feature: &'a str,
    root: PathBuf,
    work: &'a Path,
    binary: PathBuf,
}
type Rows = Vec<Vec<Value>>;
impl App<'_> {
    fn db(&self) -> Connection {
        Connection::open(self.work.join("application.sqlite")).unwrap()
    }
    fn rows(&self, sql: &str) -> Rows {
        let db = self.db();
        let mut statement = db.prepare(sql).unwrap();
        let n = statement.column_count();
        statement
            .query_map([], |row| {
                (0..n)
                    .map(|i| row.get(i))
                    .collect::<rusqlite::Result<Vec<Value>>>()
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }
    fn ledger(&self) -> Rows {
        self.rows("SELECT * FROM migrations ORDER BY id")
    }
    fn roles(&self) -> Rows {
        self.rows("SELECT * FROM admin_role_users ORDER BY role_id")
    }
    fn manifest(&self) -> String {
        self.text("Cargo.toml")
    }
    fn text(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap()
    }
    fn write(&self, path: &str, body: &str) {
        fs::write(self.root.join(path), body).unwrap()
    }
    fn module(&self) -> bool {
        MODULES.iter().any(|(m, _)| *m == self.feature)
    }
    fn admin(&self) -> bool {
        self.module() || matches!(self.feature, "admin" | "admin-api")
    }
    fn assigned_roles(&self) -> Rows {
        let tables: Vec<_> = self
            .rows("SELECT name FROM sqlite_master WHERE type='table'")
            .into_iter()
            .flatten()
            .collect();
        assert!(tables.contains(&Value::Text("admin_roles".into())));
        for (module, resource) in MODULES {
            assert_eq!(
                tables.contains(&Value::Text(resource.replace('-', "_"))),
                self.feature == module
            );
        }
        self.db().execute("INSERT INTO users(name,email,password) VALUES ('Fixture','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')",[]).unwrap();
        self.cli(&["admin:user", "1"]);
        let assigned = self.roles();
        assert!(!assigned.is_empty());
        if self.feature == "cms" {
            self.db()
                .execute(
                    "INSERT INTO cms_sections(owner_id,title) VALUES (1,'retained-section')",
                    [],
                )
                .unwrap();
        }
        assigned
    }
    fn check_data(&self, ledger: &Rows, assigned: &Rows) {
        if self.feature == "cms" {
            assert_eq!(
                self.rows("SELECT title FROM cms_sections"),
                vec![vec![Value::Text("retained-section".into())]]
            );
        }
        if self.admin() {
            assert_eq!(&self.roles(), assigned);
        }
        assert_eq!(&self.ledger(), ledger);
        assert_eq!(
            self.rows("SELECT data FROM acceptance"),
            vec![vec![Value::Text("keep".into())]]
        );
    }
    fn packages(&self, doc: &DocumentMut) -> Vec<String> {
        let mut names = vec![];
        for item in doc["features"][self.feature].as_array().unwrap() {
            let Some(name) = item.as_str().unwrap().strip_prefix("dep:") else {
                continue;
            };
            if !name.starts_with("openrust-") {
                continue;
            }
            let package = self
                .root
                .join(doc["dependencies"][name]["path"].as_str().unwrap())
                .join("Cargo.toml");
            let declarations = fs::read_to_string(package)
                .unwrap()
                .parse::<DocumentMut>()
                .unwrap();
            let table = &declarations["package"];
            if table
                .get("metadata")
                .and_then(|m| m.get("openrust"))
                .and_then(|m| m.get("discovery"))
                .is_some()
            {
                names.push(table["name"].as_str().unwrap().to_owned());
            }
        }
        names
    }
    fn check_packages(&self, names: &[String], available: bool) {
        for name in names {
            let output = self.cli(&["package:discover"]);
            assert_eq!(
                output.split_whitespace().any(|s| s == name),
                available,
                "{name}"
            );
        }
    }
    fn verify(&self, supported: &BTreeSet<&str>) {
        let feature = self.feature;
        let baseline = self.manifest();
        let doc = baseline.parse::<DocumentMut>().unwrap();
        let protected = self.prepare();
        let original = self.text("bootstrap/app.rs");
        let list = |status: &str| {
            assert!(
                self.cli(&["install:list"])
                    .contains(&format!("{feature}: {status}"))
            )
        };
        let install = format!("install:{feature}");
        let uninstall = format!("uninstall:{feature}");
        let add = if feature == "admin-api" {
            vec!["install:admin", "--api-only"]
        } else {
            vec![install.as_str()]
        };
        let remove = if feature == "admin-api" {
            vec!["uninstall:admin", "--api-only"]
        } else {
            vec![uninstall.as_str()]
        };
        self.build("构建未启用扩展的宿主");
        let old = self.work.join(self.binary.file_name().unwrap());
        fs::copy(&self.binary, &old).unwrap();
        let before = |args: &[&str], status| self.execute(&old, args, status);
        before(&["migrate", "--force"], 0);
        let mut ledger = self.ledger();
        assert!(!ledger.is_empty());
        let catalog = before(&["install:list"], 0);
        let disabled = catalog
            .lines()
            .filter_map(|line| {
                line.trim()
                    .strip_suffix(": 未启用")?
                    .split_whitespace()
                    .last()
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(
            &disabled, supported,
            "默认宿主的 Artisan 清单应与可独立安装的特性一致\n{catalog}"
        );
        before(&[add.as_slice(), &["--dry-run"]].concat(), 0);
        assert_eq!(self.manifest(), baseline);
        before(&add, 0);
        let mut installed = self.manifest();
        assert_ne!(installed, baseline);
        if self.module() {
            before(&["module:install", feature], 0);
            assert_eq!(self.manifest(), installed);
        }
        before(&[&install], 0);
        assert_eq!(self.manifest(), installed);
        if feature == "admin" {
            assert!(before(&["install:admin", "--api-only"], 1).contains("完整后台已启用"));
            assert_eq!(self.manifest(), installed);
        }
        if feature == "admin" || self.module() {
            for args in [
                &["uninstall:admin", "--api-only", "--dry-run"][..],
                &["uninstall:admin-api", "--offline"],
            ] {
                let denial = before(args, 1);
                assert!(
                    denial.contains(&format!("default → {feature} → admin-api")),
                    "{denial}"
                );
                assert_eq!(self.manifest(), installed);
            }
        }
        assert!(before(&["install:list"], 0).contains(&format!("{feature}: 已启用，待重编译")));
        self.build("构建追加安装后的宿主");
        assert_eq!(self.ledger(), ledger);
        let assigned = if self.admin() {
            self.cli(&["migrate", "--force"]);
            let migrated = self.ledger();
            assert!(migrated.starts_with(&ledger) && migrated.len() > ledger.len());
            ledger = migrated;
            self.assigned_roles()
        } else {
            vec![]
        };
        self.http(true);
        list("已启用，当前二进制已编译");
        let packages = self.packages(&doc);
        self.check_packages(&packages, true);
        if feature == "ai-gateway" {
            assert!(
                self.execute(&self.binary, &["uninstall:ai", "--dry-run"], 1)
                    .contains("default → ai-gateway → ai")
            );
            assert_eq!(self.manifest(), installed);
            self.cli(&["install:ai"]);
            installed = self.manifest();
            assert!(
                installed.parse::<DocumentMut>().unwrap()["features"]["default"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|f| f.as_str() == Some("ai"))
            );
        }
        for package in &packages {
            if matches!(package.as_str(), "openrust-sms" | "openrust-ai-gateway") {
                let original = self.text("lib.rs");
                let name = package.replace('-', "_");
                self.write("lib.rs", &format!("{original}\nuse {name} as _;\n"));
                let conflict = self.execute(&self.binary, &[&uninstall, "--offline"], 1);
                assert!(conflict.contains("隔离编译失败") && conflict.contains(&name));
                assert_eq!(self.manifest(), installed);
                self.write("lib.rs", &original);
            }
        }
        if feature == "sms" {
            self.jobs(&installed);
        }
        if self.admin() {
            self.cli(&[remove.as_slice(), &["--dry-run"]].concat());
            assert_eq!(self.manifest(), installed);
        }
        self.cli(&[remove.as_slice(), &["--offline"]].concat());
        let disabled = self.manifest();
        if self.module() {
            self.cli(&["module:disable", feature, "--offline"]);
            assert_eq!(self.manifest(), disabled);
        }
        list("未在默认特性启用，当前二进制仍包含");
        self.cli(&[&uninstall, "--offline"]);
        assert_eq!(self.manifest(), disabled);
        self.build("构建停用扩展后的宿主");
        self.http(false);
        self.check_data(&ledger, &assigned);
        list("未启用");
        self.check_packages(&packages, false);
        if feature == "ai-gateway" {
            assert!(
                self.cli(&["install:list"])
                    .contains("ai: 已启用，当前二进制已编译")
            );
            assert!(
                self.cli(&["package:discover"])
                    .split_whitespace()
                    .any(|s| s == "openrust-ai")
            );
        }
        if self.module() {
            self.cli(&["module:enable", feature]);
        } else {
            self.cli(&[&install]);
        }
        self.build("构建重新安装后的宿主");
        if self.admin() {
            self.cli(&["migrate", "--force"]);
        }
        self.http(true);
        list("已启用，当前二进制已编译");
        self.check_packages(&packages, true);
        if feature == "sms" {
            self.cli(&[
                "queue:work",
                "database",
                "--queue=extension-acceptance",
                "--once",
            ]);
            assert_eq!(
                fs::read(self.work.join("finished")).unwrap(),
                b"completed\n"
            );
            assert!(self.rows("SELECT * FROM jobs").is_empty());
        }
        for (name, content) in protected {
            assert_eq!(
                fs::read(self.root.join(&name)).unwrap(),
                content,
                "{name:?}"
            );
        }
        if feature == "grpc" {
            let remaining = self.text("bootstrap/app.rs");
            let mut lines = remaining.lines();
            assert!(
                original
                    .lines()
                    .all(|line| lines.any(|value| value == line))
            );
        }
        self.check_data(&ledger, &assigned);
    }
}
#[test]
fn lifecycle() {
    // 安装器会在宿主下创建 Cargo 预检缓存，宿主使用固定的独占快照。
    let root = source();
    let temporary = env::temp_dir().canonicalize().unwrap();
    let test_output = temporary
        .ancestors()
        .find(|directory| directory.ends_with("test-output"))
        .unwrap_or(&temporary);
    assert!(
        !root.starts_with(test_output),
        "请将隔离源码放在验收临时目录之外"
    );
    let doc = fs::read_to_string(root.join("Cargo.toml"))
        .unwrap()
        .parse::<DocumentMut>()
        .unwrap();
    let supported = doc["features"]
        .as_table()
        .unwrap()
        .iter()
        .map(|(k, _)| k)
        .filter(|k| *k != "default" && !BUILD_ONLY_FEATURES.contains(k))
        .collect::<BTreeSet<_>>();
    let selection = env::var("TEST_EXTENSIONS").unwrap_or_else(|_| "all".into());
    let names = if selection == "all" {
        supported.iter().copied().collect()
    } else {
        selection.split(',').collect::<Vec<_>>()
    };
    assert!(!names.is_empty() && names.iter().all(|name| supported.contains(name)));
    let migrations = root.join("database/migrations");
    let migration_files = || {
        fs::read_dir(&migrations)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
            .collect::<BTreeSet<_>>()
    };
    let initial_migrations = migration_files();
    let originals = [
        ".env",
        "Cargo.toml",
        "Cargo.lock",
        "bootstrap/app.rs",
        "lib.rs",
        "routes/mod.rs",
        "routes/grpc.rs",
        "routes/web.rs",
        "config/extension_acceptance.txt",
        "public/extension_acceptance.txt",
    ]
    .into_iter()
    .map(|relative| root.join(relative))
    .chain(initial_migrations.iter().cloned())
    .map(|path| {
        let original = path.is_file().then(|| fs::read(&path).unwrap());
        (path, original)
    })
    .collect::<Vec<_>>();
    let mut failed = vec![];
    for feature in names {
        println!("验证 {feature}");
        if std::panic::catch_unwind(|| {
            let tmp = Scratch::new("extension");
            let app = App {
                root: root.clone(),
                feature,
                work: tmp.path(),
                binary: acceptance::target_dir()
                    .join("debug")
                    .join(format!("main{}", env::consts::EXE_SUFFIX)),
            };
            app.verify(&supported);
        })
        .is_err()
        {
            failed.push(feature);
        } else {
            println!("{feature} 安装、停用和重装通过");
        }
        for path in migration_files().difference(&initial_migrations) {
            fs::remove_file(path).unwrap();
        }
        for (path, original) in &originals {
            match original {
                Some(bytes) if fs::read(path).as_ref().ok() != Some(bytes) => {
                    fs::write(path, bytes).unwrap();
                }
                None if path.try_exists().unwrap() => fs::remove_file(path).unwrap(),
                _ => {}
            }
        }
    }
    assert!(failed.is_empty(), "未通过 {failed:?}");
}
