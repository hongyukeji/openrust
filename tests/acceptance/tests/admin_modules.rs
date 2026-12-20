//! 独立 Shop 模块的生成、编译、迁移、界面与纯客户端契约。
#[path = "../../support/http_fixture.rs"]
pub mod fixture;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/shop.rs"]
mod shop;
#[path = "admin/site.rs"]
mod site;
#[path = "admin/blog_tokens.rs"]
mod tokens;
#[path = "admin/typescript.rs"]
mod typescript;
use acceptance::{Scratch, build, run, source};
use rusqlite::{Connection, OpenFlags};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use toml_edit::DocumentMut;

struct Shop {
    root: PathBuf,
    bin: PathBuf,
}
impl Shop {
    fn command(&self) -> Command {
        let mut cmd = site::command(&self.bin, &self.root);
        cmd.env("DB_CONNECTION", "sqlite")
            .env("DB_DATABASE", self.root.join("app.sqlite"));
        cmd
    }
    fn db(&self) -> Connection {
        Connection::open_with_flags(
            self.root.join("app.sqlite"),
            OpenFlags::SQLITE_OPEN_READ_WRITE,
        )
        .unwrap()
    }
    fn call(&self, args: &[&str], ok: bool) -> String {
        let tmp = Scratch::new("shop-call");
        let file = tmp.path().join("out");
        let err = tmp.path().join("err");
        let response = run(
            self.command()
                .arg("artisan")
                .args(args)
                .stdout(fs::File::create_new(&file).unwrap())
                .stderr(fs::File::create_new(&err).unwrap()),
            if args[0] == "install:admin" { 900 } else { 30 },
        );
        let output = read(file);
        assert!(
            response.code().is_some() && response.success() == ok,
            "{args:?} {output} {}",
            read(err)
        );
        output
    }
    fn artisan(&self, args: &[&str]) -> String {
        self.call(args, true)
    }
    fn fails(&self, args: &[&str]) {
        self.call(args, false);
    }
    fn tables(&self, yes: &[&str], no: &[&str]) {
        let db = self.db();
        let mut stmt = db
            .prepare("SELECT name FROM sqlite_master WHERE type='table'")
            .unwrap();
        let names = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<Result<BTreeSet<_>, _>>()
            .unwrap();
        for name in yes {
            assert!(names.contains(*name), "{name} {names:?}");
        }
        for name in no {
            assert!(!names.contains(*name), "{name} {names:?}");
        }
    }
    fn compile(&self, locked: bool) {
        let mut cmd = acceptance::cargo();
        cmd.current_dir(&self.root).args([
            "build",
            "--offline",
            "-p",
            "openrust",
            "--features",
            "shop",
        ]);
        if locked {
            cmd.arg("--locked");
        }
        assert!(run(&mut cmd, 900).success());
    }
}
fn read(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p).unwrap()
}
fn manifest(p: impl AsRef<Path>) -> DocumentMut {
    read(p).parse().unwrap()
}
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(root).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            files.extend(snapshot(&path));
        } else if path.extension().is_some_and(|v| v == "rs") {
            files.insert(path.clone(), fs::read(path).unwrap());
        }
    }
    files
}
fn components(host: &Shop, src: &Path) {
    for reserved in ["Update", "ViewAnyAction", "ForceDelete", "Import", "Export"] {
        host.fails(&["make:admin-action", reserved, "--module=Shop"]);
    }
    for (kind, dir, name, slug) in [
        ("Page", "pages", "Inventory", "inventory_page"),
        ("Widget", "widgets", "Restock", "restock_widget"),
        ("Action", "actions", "Approve", "approve_action"),
    ] {
        let cmd = format!("make:admin-{}", kind.to_lowercase());
        let help = host.artisan(&["help", &cmd]);
        assert!(help.contains("--module") && help.contains("--dry-run"));
        host.fails(&[&cmd, "../Bad"]);
        host.fails(&[&cmd, "Other/Nested"]);
        host.fails(&[&cmd, name, "--module=Unknown"]);
        let args = [cmd.as_str(), name, "--module=Shop"];
        let dry = [cmd.as_str(), name, "--module=Shop", "--dry-run"];
        let file = src.join(format!("admin/{dir}/{slug}.rs"));
        let prior = snapshot(src);
        assert!(host.artisan(&dry).contains(&format!("{slug}.rs")));
        assert_eq!(snapshot(src), prior);
        host.artisan(&args);
        assert!(file.is_file() && host.artisan(&dry).contains("内容相同"));
        assert!(
            host.artisan(&[&cmd, &format!("{name}{kind}"), "--module=Shop", "--dry-run"])
                .contains(&format!("{slug}.rs"))
        );
        let mut content = read(&file);
        if kind != "Action" {
            content = content.replace(
                "请按当前用户的数据范围加载区块内容。",
                &format!("{name} custom content"),
            );
        }
        fs::write(file, format!("{content}\n// 扩展示例保留定制\n")).unwrap();
        let after = snapshot(src);
        let conflict = host.artisan(&dry);
        assert!(conflict.contains("冲突") && !conflict.contains("扩展示例保留定制"));
        host.fails(&args);
        assert_eq!(snapshot(src), after);
    }
    host.artisan(&["make:admin-page", "Warehouse"]);
    assert!(
        host.root
            .join("app/admin/pages/warehouse_page.rs")
            .is_file()
    );
}

fn prepare(host: &Shop) -> BTreeSet<String> {
    let base = source();
    let file = host.root.join("Cargo.toml");
    let cargo = manifest(base.join("Cargo.toml"));
    let mut files = vec![
        "Cargo.toml".to_owned(),
        "Cargo.lock".to_owned(),
        "vendor/openrust-admin/Cargo.toml".to_owned(),
    ];
    let mut business = BTreeSet::new();
    for (name, dep) in cargo["dependencies"].as_table().unwrap() {
        if let Some(module) = name.strip_prefix("module-") {
            business.insert(module.to_owned());
            let relative = Path::new(dep["path"].as_str().unwrap()).join("Cargo.toml");
            assert!(
                base.join(&relative)
                    .canonicalize()
                    .unwrap()
                    .starts_with(&base)
            );
            files.push(relative.to_str().unwrap().to_owned());
        }
    }
    for path in files {
        let dest = host.root.join(&path);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(base.join(&path), dest).unwrap();
    }
    fs::File::create_new(host.root.join("app.sqlite")).unwrap();
    let initial = read(&file);
    for name in ["blog", "cms", "forum"] {
        assert!(business.contains(name));
    }
    for name in std::iter::once("admin").chain(business.iter().map(String::as_str)) {
        assert!(
            host.artisan(&[&format!("install:{name}"), "--dry-run"])
                .contains(name)
        );
    }
    let caps = cargo["features"]
        .as_table()
        .unwrap()
        .iter()
        .map(|(k, _)| k.to_owned())
        .filter(|name| {
            !matches!(name.as_str(), "default" | "standalone") && !business.contains(name)
        })
        .collect::<BTreeSet<_>>();
    for api in [false, true] {
        let mut args = vec!["install:admin"];
        let mut expected = caps.clone();
        if api {
            args.push("--api-only");
            expected.remove("admin");
        }
        args.push("--dry-run");
        let plan = host.artisan(&args);
        let planned = plan
            .trim()
            .trim_end_matches('。')
            .split_whitespace()
            .last()
            .unwrap()
            .split('、')
            .map(String::from)
            .collect::<BTreeSet<_>>();
        assert_eq!(planned, expected, "{plan}");
    }
    for bad in ["../Bad", "Default", "Admin"] {
        host.fails(&["make:module", bad]);
    }
    host.fails(&["module:enable", "Settings", "--dry-run"]);
    assert_eq!(read(&file), initial);
    host.artisan(&["make:module", "Shop"]);
    let updated = read(&file);
    assert_eq!(
        manifest(&file)["features"]["shop"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect::<Vec<_>>(),
        ["admin-api", "dep:module-shop"]
    );
    let modules = host.artisan(&["module:list"]);
    assert!(modules.contains("shop:") && !modules.contains("admin:"));
    for action in ["install", "enable", "disable"] {
        assert!(
            host.artisan(&[&format!("module:{action}"), "Shop", "--dry-run"])
                .contains("shop")
        );
    }
    host.fails(&["make:module", "Shop"]);
    assert_eq!(read(&file), updated);
    host.artisan(&["make:model", "Product", "--module=Shop"]);
    host.artisan(&["make:controller", "ProductController", "--module=Shop"]);
    let module = host.root.join("modules/shop");
    for relative in [
        "src/providers/mod.rs",
        "build.rs",
        "database/migrations/.gitkeep",
        "src/models/product.rs",
        "src/http/controllers/product_controller.rs",
    ] {
        assert!(module.join(relative).is_file(), "{relative}");
    }
    let shop = manifest(module.join("Cargo.toml"));
    let dep = shop["dependencies"]["openrust-admin"]
        .as_table_like()
        .unwrap();
    assert_eq!(dep.len(), 2);
    assert_eq!(
        dep.get("path").unwrap().as_str(),
        Some("../../vendor/openrust-admin")
    );
    assert_eq!(dep.get("default-features").unwrap().as_bool(), Some(false));
    assert!(!host.root.join("app").exists());
    host.fails(&["module:migrate", "Shop"]);
    host.fails(&["module:seed", "Blog", "--force"]);
    host.artisan(&["module:migrate", "Blog", "--force"]);
    host.tables(
        &["blog_articles", "blog_article_revisions"],
        &["admin_roles", "users", "forum_topics", "cms_sections"],
    );
    assert!(modules.contains("cms: 默认启用=false 已编译=true"));
    for _ in 0..2 {
        host.artisan(&["module:migrate", "Cms", "--force"]);
    }
    host.tables(&["cms_sections"], &["admin_roles", "users", "forum_topics"]);
    for name in ["Forum", "Blog"] {
        host.artisan(&["module:migrate", name, "--force"]);
    }
    caps
}

fn install(host: &Shop) {
    // 将同一快照的其他源码移入刚生成的骨架，保留已经登记 Shop 的清单。
    let scratch = Scratch::new("modules-copy");
    let copy = scratch.application(&source());
    let cargo = host.root.join("Cargo.toml");
    let updated = read(&cargo);
    // Artisan 可提前创建 storage 下的目录，合并时不覆盖运行数据或生成的模块。
    fn merge(path: &Path, dest: &Path) {
        if !dest.try_exists().unwrap() {
            fs::rename(path, dest).unwrap();
        } else if path.is_dir() {
            assert!(dest.is_dir() && !dest.is_symlink());
            for item in fs::read_dir(path).unwrap() {
                let item = item.unwrap();
                merge(&item.path(), &dest.join(item.file_name()));
            }
        } else {
            assert!(!dest.is_symlink());
            assert_eq!(fs::read(path).unwrap(), fs::read(dest).unwrap(), "{dest:?}");
        }
    }
    for item in fs::read_dir(&copy).unwrap() {
        let entry = item.unwrap();
        if entry.file_name() != "Cargo.toml" {
            merge(&entry.path(), &host.root.join(entry.file_name()));
        }
    }
    assert_eq!(read(&cargo), updated);
    assert!(!host.root.join("modules/admin").exists());
    assert!(
        run(
            acceptance::cargo()
                .current_dir(&host.root)
                .args(["tree", "-q", "--offline", "--features", "shop"])
                .stdout(Stdio::null()),
            180
        )
        .success()
    );
    let instructions = host.artisan(&["install:admin"]);
    assert!(instructions.contains("make:module") && instructions.contains("vendor/openrust-admin"));
    let installed = read(&cargo);
    host.artisan(&["install:admin"]);
    assert_eq!(read(&cargo), installed);
    host.artisan(&[
        "install:api",
        "--without-migration-prompt",
        "--no-interaction",
    ]);
    assert!(read(host.root.join("config/auth.rs")).contains("User, sanctum"));
    // 只有隔离的文章资源显式开放令牌。
    let blog = host
        .root
        .join("modules/blog/src/admin/resources/articles.rs");
    assert!(
        blog.canonicalize()
            .unwrap()
            .starts_with(host.root.canonicalize().unwrap())
    );
    let code = read(&blog);
    let anchor = "impl Resource for Articles {";
    assert_eq!(code.matches(anchor).count(), 1);
    assert!(!code.contains("const BEARER:"));
    fs::write(
        &blog,
        code.replace(anchor, &format!("{anchor}\n    const BEARER: bool = true;")),
    )
    .unwrap();
    let module = host.root.join("modules/shop");
    let src = module.join("src");
    fs::write(
        src.join("models/product.rs"),
        r#"use openrust::model::model;

#[model(fillable = ["title", "stock"])]
pub struct Product {
    pub id: u64,
    pub title: String,
    pub stock: i64,
    pub revision: i64,
}
"#,
    )
    .unwrap();
    fs::OpenOptions::new()
        .append(true)
        .open(src.join("lib.rs"))
        .unwrap()
        .write_all(
            br#"
pub mod models { pub mod product; }
pub mod http { pub mod controllers { pub mod product_controller; } }
#[openrust::database::seeder(default)]
async fn seed_shop() -> openrust::support::ProviderResult {
    openrust::support::facades::Db::connection(None)?
        .statement("CREATE TABLE shop_marker (id INTEGER)", &[]).await?;
    Ok(())
}
"#,
        )
        .unwrap();
    let file = module.join("Cargo.toml");
    fs::write(
        &file,
        read(&file).replace(
            "[dependencies]",
            "[dependencies]\nmodule-blog = { path = \"../blog\" }",
        ),
    )
    .unwrap();
    let dep = "\"dep:module-shop\"";
    assert_eq!(read(&cargo).matches(dep).count(), 1);
    fs::write(
        &cargo,
        read(&cargo).replace(dep, "\"dep:module-shop\", \"blog\""),
    )
    .unwrap();
    assert!(
        manifest(&cargo)["features"]["shop"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some("blog"))
    );
}
fn resource(host: &Shop) {
    let mut articles = fs::read_dir(host.root.join("modules/blog/database/migrations"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|path| path.to_str().unwrap().ends_with("_create_blog_articles.rs"));
    let migration = read(articles.next().unwrap())
        .replace("\"blog_articles\"", "\"products\"")
        .replace(
            "table.long_text(\"content\");",
            "table.big_integer(\"stock\");",
        );
    assert!(articles.next().is_none());
    let shop = host.root.join("modules/shop");
    fs::write(
        shop.join("database/migrations/2026_12_19_000000_create_products.rs"),
        migration,
    )
    .unwrap();
    host.compile(true);
    host.artisan(&["module:migrate", "Shop", "--force"]);
    let make = &[
        "make:admin-resource",
        "Product",
        "--module=Shop",
        "--generate",
    ][..];
    let src = shop.join("src");
    let prior = snapshot(&src);
    let preview = host.artisan(&[make, &["--dry-run", "--exclude=stock"]].concat());
    assert!(preview.contains("product_resource.rs") && !preview.contains("Field::new(\"stock\""));
    host.fails(&[make, &["--exclude=id"]].concat());
    assert_eq!(prior, snapshot(&src));
    host.artisan(make);
    let dry = [make, &["--dry-run"]].concat();
    assert!(host.artisan(&dry).contains("内容相同"));
    let file = src.join("admin/resources/product_resource.rs");
    let product = read(&file);
    assert!(
        product.contains("Err(openrust::abort(403).into())") && !product.contains("Db::table(")
    );
    let prefix = product.split_once("    // 授权前").unwrap().0;
    assert!(prefix.contains("Field::new(\"stock\"") && !prefix.contains("Field::new(\"summary\""));
    components(host, &src);
    let fixture = include_str!("../../fixtures/admin/shop.stub");
    fs::write(file,format!("{prefix}    const ACTIONS: &'static [openrust_admin::Action] = &[crate::admin::actions::approve_action::ACTION, RESTOCK];\n{fixture}")).unwrap();
    let custom = snapshot(&src);
    let conflict = host.artisan(&dry);
    assert!(conflict.contains("冲突") && !conflict.contains("LowStock"));
    host.fails(make);
    assert_eq!(custom, snapshot(&src));
    host.compile(true);
    assert!(host.artisan(&["admin:openapi"]).contains("/products"));
    for _ in 0..2 {
        host.artisan(&["module:migrate", "Shop", "--force"]);
    }
    host.tables(
        &["products", "shop_marker", "blog_articles", "forum_topics"],
        &["admin_roles", "users"],
    );
}
#[test]
fn shop() {
    let scratch = Scratch::new("admin-shop");
    let host = Shop {
        root: scratch.path().to_owned(),
        bin: build(&source(), &["admin", "blog", "cms", "forum"]),
    };
    let caps = prepare(&host);
    install(&host);
    host.compile(false);
    assert_eq!(
        host.artisan(&["package:discover"])
            .split_whitespace()
            .filter(|&v| v == "openrust-admin")
            .count(),
        1
    );
    let status = host.artisan(&["install:list"]);
    for feature in caps {
        if feature != "admin-excel" {
            assert!(
                status.contains(&format!("{feature}: 已启用，当前二进制已编译")),
                "{status}"
            );
        }
    }
    assert!(host.artisan(&["route:list"]).contains("admin.api.session"));
    host.artisan(&["module:seed", "Shop", "--force"]);
    host.db().prepare("SELECT id FROM shop_marker").unwrap();
    resource(&host);
    shop::verify(&host);
}
