//! 同一宿主支持空站组合、模块停用和重新启用。实际查看命令、路由、页面及业务表。
use super::{db::Database, http::Server, session::Session, site};
use acceptance::{Scratch, run};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
pub(super) const RESOURCES: [(&str, &str); 3] = [
    ("blog", "blog-articles"),
    ("cms", "cms-sections"),
    ("forum", "forum-topics"),
];

pub struct Host {
    pub root: PathBuf,
    pub db: Database,
    pub database_queue: bool,
    retained: BTreeMap<String, i64>,
}
impl Host {
    pub fn new(root: PathBuf, driver: &'static str) -> Self {
        fs::create_dir(&root).unwrap();
        let host = Self {
            db: Database::new(driver, &root),
            root,
            database_queue: false,
            retained: BTreeMap::new(),
        };
        assert!(host.tables().is_empty(), "请使用空白隔离库");
        host
    }
    pub(super) fn tables(&self) -> Vec<String> {
        self.db.column(match self.db.driver{
 "sqlite"=>"SELECT name FROM sqlite_master WHERE type='table'",
 "mysql"=>"SELECT table_name FROM information_schema.tables WHERE table_schema=DATABASE()",
 "pgsql"=>"SELECT table_name FROM information_schema.tables WHERE table_schema=current_schema()",
 _=>unreachable!()
 })
    }
    pub fn command(&self, binary: &Path) -> Command {
        let mut cmd = site::command(binary, &self.root);
        self.db.configure(&mut cmd);
        cmd.env(
            "QUEUE_CONNECTION",
            if self.database_queue {
                "database"
            } else {
                "sync"
            },
        )
        .env("APP_HOST", "127.0.0.1")
        .env("APP_URL", "http://localhost");
        cmd
    }
    pub fn artisan(&self, binary: &Path, args: &[&str]) -> String {
        let tmp = Scratch::new("admin-command");
        let file = tmp.path().join("stdout");
        let result = run(
            self.command(binary)
                .arg("artisan")
                .args(args)
                .stdout(fs::File::create_new(&file).unwrap()),
            60,
        );
        let output = fs::read_to_string(file).unwrap();
        assert!(result.success(), "{args:?} {result} {output}");
        output
    }
    pub fn launch(&self, binary: &Path) -> Server {
        Server::launch(&mut self.command(binary))
    }
    pub fn check(&mut self, binary: &Path, features: &[&str], extra: &Value) {
        self.artisan(binary, &["package:discover"]);
        self.artisan(binary, &["migrate", "--force"]);
        let sql = "SELECT migration FROM migrations ORDER BY id";
        let before = self.db.column(sql);
        self.artisan(binary, &["migrate", "--force"]);
        assert_eq!(self.db.column(sql), before);
        let routes = self.artisan(binary, &["route:list"]);
        let tables = self.tables();
        if features.is_empty() {
            assert!(
                !routes.contains("/admin/v1/")
                    && !self.artisan(binary, &["list"]).contains("admin:user")
            );
            for table in tables {
                assert!(
                    !["admin_", "blog_", "cms_", "forum_"]
                        .iter()
                        .any(|p| table.starts_with(p)),
                    "{table}"
                );
            }
            let server = self.launch(binary);
            for path in ["/admin", "/vendor/admin/admin.js", "/api/admin/v1/session"] {
                assert_eq!(
                    server.send("GET", path, "*/*", None).status(),
                    404,
                    "{path}"
                );
            }
            return;
        }
        if self.db.column("SELECT id FROM users").is_empty() {
            self.db.fixture_write(site::ACCOUNT);
            self.artisan(binary, &["admin:user", "1"]);
        }
        let server = self.launch(binary);
        for path in ["/admin", "/vendor/admin/admin.js"] {
            let response = server.send("GET", path, "*/*", None);
            if features.contains(&"admin") {
                assert_eq!(response.status(), 200, "{path}");
                assert!(!response.body.is_empty());
            } else {
                assert_eq!(response.status(), 404, "{path}");
            }
        }
        let mut admin = Session::login(&server, "admin");
        let menu = admin.call("GET", "menus", Value::Null, 200);
        for (module, resource) in RESOURCES {
            let enabled = features.contains(&module);
            assert_eq!(
                menu.as_array()
                    .unwrap()
                    .iter()
                    .any(|item| item["resource"] == resource),
                enabled,
                "{menu}"
            );
            assert_eq!(routes.contains(&format!("/admin/v1/{resource}")), enabled);
            let table = resource.replace('-', "_");
            let exists = enabled || self.retained.contains_key(module);
            assert_eq!(tables.contains(&table), exists, "{table}");
            if module == "blog" {
                assert_eq!(tables.iter().any(|s| s == "blog_article_revisions"), exists);
                if self.retained.contains_key(module) {
                    assert_eq!(
                        self.db.column("SELECT content FROM blog_article_revisions"),
                        ["保留正文"]
                    );
                }
            }
            if enabled {
                let body = if module == "cms" {
                    "description"
                } else {
                    "content"
                };
                let id = self.retained.entry(module.into()).or_insert_with(|| {
                    let mut draft = json!({"title":module,(body):"保留正文"});
                    if let Some(extra) = extra[module].as_object() {
                        draft.as_object_mut().unwrap().extend(extra.clone());
                    }
                    if module == "forum" {
                        draft["kind"] = json!("discussion");
                    }
                    admin.call("POST", resource, draft, 201)["id"]
                        .as_i64()
                        .unwrap()
                });
                let row = admin.call("GET", &format!("{resource}/{id}"), Value::Null, 200);
                if module == "blog" {
                    let data = admin.envelope(
                        "GET",
                        &format!("{resource}/{id}?blocks=1"),
                        Value::Null,
                        200,
                    );
                    assert_eq!(data["blocks"][0]["items"][0][0], "#1");
                }
                assert_eq!(row["revision"], 1);
                assert_eq!(row["title"], module);
                assert_eq!(row[body], "保留正文");
            } else {
                admin.call("GET", resource, Value::Null, 404);
            }
            if self.retained.contains_key(module) {
                assert_eq!(
                    self.db.column(&format!("SELECT title FROM {table}")),
                    [module]
                );
            }
        }
    }
}
