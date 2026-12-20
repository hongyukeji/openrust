//! 用生成模型进行真实查询，核对 Artisan 更新、检查和失败时的文件保护。
#[path = "../../support/cargo_artifacts.rs"]
pub mod artifacts;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "model_fields/structure.rs"]
mod structure;
#[path = "model_fields/sync.rs"]
mod sync;
#[path = "model_fields/templates.rs"]
mod templates;
use acceptance::{Scratch, source, target_dir};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::Mutex,
    time::SystemTime,
};
const SETUP: &str = include_str!("model_fields/connection.stub");
const TABLE: &str = "field_reference_probes";
const MODEL: &str = "FieldReferenceProbe";
const REF: &str = "\npub fn reference() -> &'static str { FieldReferenceProbe::NAME }\n";
const MAC: &str = "openrust::model_fields!";
const TY: &str = "pub struct FieldReferenceProbe";
const ATTR: &str = r#"#[generated(command = "artisan model:fields FieldReferenceProbe")]"#;
const META: &str = "ModelMetadata::new(FieldReferenceProbe::TABLE)";
const STRICT: &[&str] = &["--crate-type=lib", "--emit=metadata", "-Dwarnings"];
const LIB: &[&str] = &["--crate-type=lib", "--emit=metadata"];
const BIN: &[&str] = &[];
fn read(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p).unwrap()
}
fn snapshot(p: &Path) -> (Vec<u8>, SystemTime) {
    (
        fs::read(p).unwrap(),
        p.metadata().unwrap().modified().unwrap(),
    )
}
fn declarations(s: &str) -> Vec<(&str, String)> {
    s.lines()
        .filter_map(|l| {
            let (k, v) = l
                .strip_prefix("        ")?
                .strip_suffix(';')?
                .split_once(" = ")?;
            (k.bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
                && v.starts_with('"'))
            .then(|| (k, serde_json::from_str(v).unwrap()))
        })
        .collect()
}
fn order(text: &str, expected: &[&str]) {
    let mut rest = text;
    for key in expected {
        rest = rest
            .split_once(key)
            .unwrap_or_else(|| panic!("未找到 {key}"))
            .1;
    }
}
/// 只取本次 Cargo 构建上报的运行时依赖，避免混入其他 feature 或编译器留下的同名 rlib。
fn libraries(root: &Path) -> BTreeMap<String, PathBuf> {
    let mut libs = BTreeMap::new();
    // 和后续 ./artisan 共用当前副本的构建，不在两套源码之间反复切换。
    let manifest = root.join("Cargo.toml");
    for item in artifacts::build(&[
        "build",
        "--bin",
        "main",
        "--no-default-features",
        "--manifest-path",
        manifest.to_str().unwrap(),
    ]) {
        let Some(name @ ("tokio" | "openrust")) = item["target"]["name"].as_str() else {
            continue;
        };
        if name == "tokio"
            && !item["features"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "macros")
        {
            continue;
        }
        for file in item["filenames"].as_array().unwrap() {
            let path = PathBuf::from(file.as_str().unwrap());
            if path.extension().is_some_and(|e| e == "rlib") {
                assert!(libs.insert(name.to_owned(), path).is_none())
            }
        }
    }
    assert_eq!(libs.len(), 2);
    libs
}
struct Case {
    root: PathBuf,
    work: PathBuf,
    db: db::Database,
    libs: BTreeMap<String, PathBuf>,
    model: PathBuf,
    quote: char,
    prefix: &'static str,
    locale: &'static str,
}
impl Case {
    fn cmd(&self, p: &Path) -> Command {
        let mut c = Command::new(p);
        self.db.configure(&mut c);
        if self.db.driver == "sqlite" {
            c.env("DB_URL", "");
        }
        c.current_dir(&self.root)
            .env("APP_BASE_PATH", &self.root)
            .env("APP_ENV", "testing")
            .env("APP_LOCALE", self.locale)
            .env("APP_FALLBACK_LOCALE", "en")
            .env("DB_PREFIX", self.prefix)
            .env("FIELD_DRIVER", self.db.driver)
            .env("FIELD_SQLITE", self.work.join("db.sqlite"));
        c
    }
    fn exec(&self, name: &str, cmd: &mut Command, pass: bool) -> Output {
        let out = cmd.output().unwrap();
        fs::write(
            self.work.join(format!("{name}.log")),
            [out.stdout.as_slice(), out.stderr.as_slice()].concat(),
        )
        .unwrap();
        assert_eq!(
            pass,
            out.status.success(),
            "{name}: {} {} {}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        out
    }
    fn exe(&self, name: &str) -> PathBuf {
        self.work.join(format!("{name}{}", env::consts::EXE_SUFFIX))
    }
    fn compiler(&self, tool: &str) -> Command {
        let mut c = self.cmd(Path::new("rustup"));
        c.args(["run", "1.99.0", tool, "--edition=2024", "-L"])
            .arg(format!(
                "dependency={}",
                target_dir().join("debug/deps").display()
            ));
        for (k, p) in &self.libs {
            c.arg("--extern").arg(format!("{k}={}", p.display()));
        }
        c
    }
    fn compile(&self, name: &str, text: &str, flags: &[&str], pass: bool) -> PathBuf {
        let code = self.work.join(format!("{name}.rs"));
        fs::write(&code, text).unwrap();
        let result = self.exec(
            name,
            self.compiler("rustc")
                .args(flags)
                .arg(&code)
                .arg("--out-dir")
                .arg(&self.work),
            pass,
        );
        if !pass {
            assert!(
                String::from_utf8_lossy(&result.stderr).contains("E0599"),
                "{name}"
            )
        }
        self.exe(name)
    }
    fn sql(&self, text: &str) {
        self.exec(
            "schema-statement",
            self.cmd(&self.exe("schema")).arg(text),
            true,
        );
    }
    fn artisan(&self, args: &[&str], pass: bool) -> Output {
        let bin = target_dir()
            .join("debug")
            .join(format!("main{}", env::consts::EXE_SUFFIX));
        self.exec(args[0], self.cmd(&bin).arg("artisan").args(args), pass)
    }
    fn refresh(&self) {
        self.artisan(&["model:fields", MODEL], true);
    }
    fn check(&self, pass: bool) {
        let before = snapshot(&self.model);
        let out = self.artisan(&["model:fields", MODEL, "--check"], pass);
        if !pass {
            assert_eq!(out.status.code(), Some(1))
        }
        assert_eq!(snapshot(&self.model), before);
    }
    fn make(&self, name: &str, table: &str) -> String {
        self.artisan(
            &[
                "make:model",
                name,
                "--force",
                "--fields",
                &format!("--table={table}"),
            ],
            true,
        );
        let snake = regex::Regex::new("[A-Z]")
            .unwrap()
            .replace_all(name, "_$0")
            .to_lowercase();
        read(
            self.root
                .join(format!("app/models/{}.rs", snake.trim_start_matches('_'))),
        )
    }
    fn text(&self) -> String {
        read(&self.model)
    }
    fn write(&self, s: &str) {
        fs::write(&self.model, s).unwrap();
    }
    fn run(&mut self) {
        let bad = self.work.join("where_keyword.rs");
        fs::write(&bad,r#"struct Query; impl Query { fn r#where(&self, _: &str) {} } fn main() { Query.where("name"); }"#).unwrap();
        let err = self.exec(
            "where-keyword",
            self.compiler("rustc")
                .arg(bad)
                .arg("--out-dir")
                .arg(&self.work),
            false,
        );
        let msg = String::from_utf8(err.stderr).unwrap();
        assert!(msg.contains("keyword `where`") && msg.contains("r#where"));
        self.compile(
            "schema",
            &(SETUP.to_owned() + include_str!("model_fields/schema.stub")),
            BIN,
            true,
        );
        let q = self.quote;
        self.sql(&format!("create table {TABLE} (name varchar(80), id integer primary key, {q}order{q} integer, parent_id integer, {q}display-name{q} varchar(80), {q}1st{q} integer)"));
        self.structure();
        self.sql(&format!(
            "insert into {TABLE} (id, name, {q}order{q}) values (1, '张三', 2)"
        ));
        let consumer = self.compile(
            "consumer",
            &(self.text() + SETUP + include_str!("model_fields/query.stub")),
            BIN,
            true,
        );
        self.exec("consumer-run", &mut self.cmd(&consumer), true);
        for change in [
            "rename column name to full_name",
            "add extra integer",
            "drop column parent_id",
        ] {
            self.sql(&format!("alter table {TABLE} {change}"));
        }
        self.refresh();
        let refreshed = self.text();
        assert!(refreshed.contains("EXTRA") && !refreshed.contains("PARENT_ID"));
        self.compile("renamed", &(refreshed.clone() + REF), LIB, false);
        self.compile(
            "new-name",
            &(refreshed.clone() + &REF.replace("::NAME", "::FULL_NAME")),
            LIB,
            true,
        );
        self.registered(&refreshed);
        self.templates(&refreshed);
        self.sql(&format!("drop table {TABLE}"));
    }
}
static LOCK: Mutex<()> = Mutex::new(());
fn run(driver: &'static str) {
    let source = source();
    let tmp = Scratch::new("model-fields");
    let work = tmp.path().to_owned();
    let db = db::Database::new(driver, &work);
    let root = tmp.application(&source);
    let libs = libraries(&root);
    let model = root.join("app/models/field_reference_probe.rs");
    Case {
        db,
        libs,
        root,
        work,
        model,
        quote: if driver == "mysql" { '\x60' } else { '"' },
        prefix: "",
        locale: "zh-Hans",
    }
    .run();
}
#[test]
fn sqlite() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    run("sqlite");
}
#[test]
fn mysql() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    db::isolated("mysql", "mysql", || run("mysql"));
}
#[test]
fn postgres() {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    db::isolated("postgres", "postgres", || run("pgsql"));
}
