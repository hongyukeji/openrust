//! 在独立应用生成文章、商品资源，复用真实审核夹具定制文章行为。
use super::{
    db::{Database, GeneratorSchema},
    site,
};
use acceptance::{Scratch, build, run, source};
use serde_json::Value;
use std::{fs, io::Write, path::PathBuf, process::Command};

pub struct Article {
    pub root: PathBuf,
    pub db: Database,
    pub bin: PathBuf,
    _scratch: Scratch,
}
pub const GENERATE: &[&str] = &["make:admin-resource", "Article", "--generate", "--global"];
pub const FILE: &str = "app/admin/resources/article_resource.rs";
impl Article {
    pub fn prepare(feature: &str) -> Self {
        let scratch = Scratch::new("article-generator");
        let root = scratch.application(&source());
        let models = root.join("app/models");
        let mut module = fs::OpenOptions::new()
            .append(true)
            .open(models.join("mod.rs"))
            .unwrap();
        writeln!(module, "\npub(crate) mod article;\npub(crate) mod product;").unwrap();
        let model = r#"use openrust::model::model;

#[model(fillable = ["title", "content", "api_key", "status", "author_id"], hidden = ["internal"])]
pub struct Article {
    pub id: u64,
    pub title: String,
    pub content: String,
    pub status: String,
    pub author_id: u64,
    pub api_key: Option<String>,
    pub internal: Option<String>,
}
"#;
        fs::write(models.join("article.rs"), model).unwrap();
        fs::write(
            models.join("product.rs"),
            model.replace("struct Article", "struct Product"),
        )
        .unwrap();
        let bin = build(&root, &[feature]);
        let db = Database::new("sqlite", &root);
        let host = Self {
            root,
            bin,
            db,
            _scratch: scratch,
        };
        host.artisan(&["migrate", "--force"], true);
        host.artisan(GENERATE, false);
        host.artisan(&["make:admin-resource", "../Article"], false);
        assert!(!host.root.join("app/admin").exists());
        host.db.generator_schema(GeneratorSchema::Articles);
        host.db.fixture_write(site::ACCOUNT);
        host
    }
    pub fn command(&self) -> Command {
        let mut cmd = site::command(&self.bin, &self.root);
        self.db.configure(&mut cmd);
        cmd.env("CACHE_STORE", "array")
            .env("APP_KEY", "b".repeat(32));
        cmd
    }
    pub fn artisan(&self, args: &[&str], success: bool) -> String {
        let scratch = Scratch::new("article-command");
        let file = scratch.path().join("stdout");
        let status = run(
            self.command()
                .arg("artisan")
                .args(args)
                .stdout(fs::File::create_new(&file).unwrap()),
            30,
        );
        let output = fs::read_to_string(file).unwrap();
        assert!(status.code().is_some());
        assert_eq!(status.success(), success, "{args:?} {output}");
        output
    }
    pub fn generate(&self) {
        let args = [GENERATE, &["--search=title", "--search=content"]].concat();
        self.artisan(&args, true);
        assert!(
            self.artisan(&[&args[..], &["--dry-run"]].concat(), true)
                .contains("内容相同")
        );
        self.artisan(&["make:admin-resource", "Product", "--generate"], true);
        let product =
            fs::read_to_string(self.root.join("app/admin/resources/product_resource.rs")).unwrap();
        assert!(
            product.contains("Field::new(\"content\"")
                && product.contains("sometimes|nullable|string")
        );
        let resource = fs::read_to_string(self.root.join(FILE)).unwrap();
        for field in ["api_key", "internal", "undeclared"] {
            assert!(!resource.contains(field));
        }
    }
    pub fn customize(&self) {
        let fixture =
            fs::read_to_string(self.root.join("vendor/openrust-admin/tests/access.rs")).unwrap();
        let behavior = fixture
            .split_once("    const BELONGS_TO:")
            .unwrap()
            .1
            .split_once("\n}")
            .unwrap()
            .0;
        let resource = self.root.join(FILE);
        let generated = fs::read_to_string(&resource).unwrap();
        let source = generated.split_once("    // 授权前").unwrap().0;
        let mut code = format!(
            "{}    const FIELDS:{}    const BELONGS_TO:{behavior}\n}}\n",
            source.split_once("    const SEARCH:").unwrap().0,
            source.split_once("    const FIELDS:").unwrap().1
        );
        for (before, after) in [
            (
                "database::query::Builder",
                "database::query::{Builder, Values}",
            ),
            (
                r#"Field::new("title", "title")"#,
                r#"Field::new("title", "标题").sortable()"#,
            ),
            (
                r#"Field::new("status", "status").kind(FieldType::Textarea)"#,
                r#"Field::new("status", "状态").filterable()"#,
            ),
            (
                r#"Field::new("author_id", "author_id").kind(FieldType::Integer)"#,
                r#"Field::new("author", "作者")"#,
            ),
        ] {
            assert!(code.contains(before), "{before}");
            code = code.replace(before, after);
        }
        fs::write(resource, code).unwrap();
        for (id, name) in [(7, "author"), (9, "other"), (10, "editor")] {
            self.db.fixture_write(&format!("INSERT INTO users(id,name,email,password) SELECT {id},'{name}','{name}@example.test',password FROM users WHERE id=1"));
        }
        self.db.fixture_write(
            "INSERT INTO articles(id,title,content,author_id) VALUES(1,'入门','正文',7)",
        );
    }
    pub fn spec(&self) -> Value {
        serde_json::from_str(&self.artisan(&["admin:openapi"], true)).unwrap()
    }
}
