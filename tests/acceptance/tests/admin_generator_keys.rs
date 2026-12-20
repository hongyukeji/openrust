//! 在三种空库上核对生成器的主键约束、外键只读和结构化预览。
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/site.rs"]
pub mod site;
use acceptance::{Scratch, build, run, source};
use serde_json::{Value, json};
use std::{fs, path::Path, process::ExitStatus};

fn verify(binary: &Path, driver: &'static str, preview_only: bool) {
    let tmp = Scratch::new("admin-keys");
    let root = tmp.path();
    let database = db::Database::new(driver, root);
    use db::GeneratorSchema;
    let tables = match driver {
        "sqlite" => "SELECT name FROM sqlite_master WHERE type='table'",
        "mysql" => "SELECT table_name FROM information_schema.tables WHERE table_schema=DATABASE()",
        "pgsql" => {
            "SELECT table_name FROM information_schema.tables WHERE table_schema=current_schema()"
        }
        _ => unreachable!(),
    };
    assert!(database.column(tables).is_empty());
    fs::create_dir(root.join("app")).unwrap();
    let module = root.join("app/mod.rs");
    let resource = root.join("app/admin/resources/user_resource.rs");
    let initial = if preview_only {
        "pub(crate) mod models;\n"
    } else {
        "// 保留\n"
    };
    fs::write(&module, initial).unwrap();
    let pristine = || {
        assert!(!root.join("app/admin").exists());
        assert_eq!(fs::read_to_string(&module).unwrap(), initial);
    };
    let invoke = |flags: &[&str]| -> (ExitStatus, String, String) {
        let mut cmd = site::command(binary, root);
        database.configure(&mut cmd);
        let out = root.join("stdout");
        let err = root.join("stderr");
        let result = run(
            cmd.env("CACHE_STORE", "array")
                .env("APP_LOCALE", "zh-Hans")
                .args(["artisan", "make:admin-resource", "User"])
                .args(flags)
                .stdout(fs::File::create(&out).unwrap())
                .stderr(fs::File::create(&err).unwrap()),
            if preview_only { 30 } else { 35 },
        );
        (
            result,
            fs::read_to_string(out).unwrap(),
            fs::read_to_string(err).unwrap(),
        )
    };
    let generate = |flags: &[&str]| {
        let (result, out, err) = invoke(flags);
        assert!(result.success(), "{flags:?} {out} {err}");
        out
    };
    let reject = |flags: &[&str], expected: &str, code: Option<i32>| {
        let (result, out, err) = invoke(flags);
        assert!(
            !result.success()
                && code.is_none_or(|c| result.code() == Some(c))
                && format!("{out}{err}").contains(expected),
            "{flags:?} {result} {out} {err}"
        );
        pristine();
    };
    if preview_only {
        database.generator_schema(GeneratorSchema::Preview);
        database.fixture_write(
            "INSERT INTO users(id,name,email) VALUES (7,'Before','owner@example.test')",
        );
        let preview = generate(&["--generate", "--dry-run", "--exclude=email"]);
        for text in [
            "user_resource.rs",
            "mod user_resource;",
            "sometimes|nullable|string|max:34",
        ] {
            assert!(preview.contains(text), "{preview}");
        }
        if driver != "sqlite" {
            assert!(preview.contains("显示名称"), "{preview}");
        }
        for field in ["password", "remember_token", "email"] {
            assert!(!preview.contains(&format!("\"{field}\"")), "{preview}");
        }
        for arg in ["--exclude=id", "--exclude=unknown"] {
            assert!(!invoke(&["--generate", arg]).0.success());
            pristine();
        }
        generate(&["--generate", "--exclude=email"]);
        let generated = fs::read_to_string(&resource).unwrap();
        assert!(!generated.is_empty() && preview.contains(&generated));
        assert!(generate(&["--generate", "--exclude=email", "--dry-run"]).contains("内容相同"));
        let custom = format!("// custom guard\n{generated}");
        fs::write(&resource, &custom).unwrap();
        let conflict = generate(&["--generate", "--dry-run"]);
        assert!(
            conflict.contains("冲突")
                && !conflict.contains("custom guard")
                && conflict.contains("\"email\""),
            "{conflict}"
        );
        assert!(!invoke(&["--generate"]).0.success());
        assert_eq!(fs::read_to_string(&resource).unwrap(), custom);
        #[cfg(unix)]
        {
            let original = resource.with_extension("saved");
            fs::rename(&resource, &original).unwrap();
            std::os::unix::fs::symlink(&original, &resource).unwrap();
            for args in [&["--generate", "--dry-run"][..], &["--generate"]] {
                assert!(!invoke(args).0.success());
                assert_eq!(fs::read_to_string(&original).unwrap(), custom);
                assert!(resource.is_symlink());
            }
        }
        assert_eq!(
            database.column("SELECT name FROM users WHERE id=7"),
            ["Before"]
        );
        return;
    }
    for schema in [
        GeneratorSchema::CompositeKey,
        GeneratorSchema::StringKey,
        GeneratorSchema::ManualKey,
    ] {
        database.generator_schema(schema);
        for flags in [
            &["--generate", "--dry-run"][..],
            &["--generate"],
            &["--global"],
            &["--global", "--generate"],
        ] {
            reject(flags, "自增整数", Some(1));
        }
        database.generator_schema(GeneratorSchema::DropUsers);
    }
    database.generator_schema(GeneratorSchema::Directory);
    for composite in [false, true] {
        database.generator_schema(GeneratorSchema::ForeignKey { composite });
        let preview = generate(&["--generate", "--dry-run"]);
        for key in ["email", "name"] {
            let needle = format!("Field::new(\"{key}\"");
            let fields: Vec<_> = preview.lines().filter(|s| s.contains(&needle)).collect();
            assert_eq!(fields.len(), 1, "{preview}");
            assert_eq!(
                fields[0].contains(".writable("),
                key == "name" && !composite,
                "{}",
                fields[0]
            );
        }
        pristine();
        database.generator_schema(GeneratorSchema::DropUsers);
    }
    database.generator_schema(GeneratorSchema::Search);
    let check = |body: &str| {
        assert!(
            body.contains("Field::new(\"name\"")
                && !body.contains("Field::new(\"password\"")
                && body.contains(" = &[\"name\"];"),
            "{body}"
        );
    };
    check(&generate(&["--global", "--generate", "--dry-run"]));
    pristine();
    for opts in [
        &["--search=password"][..],
        &["--search=name,name"],
        &["--search=id"],
        &["--search=missing"],
        &["--search=name", "--exclude=name"],
        &["--search=name", "--no-search"],
    ] {
        reject(&[&["--generate"][..], opts].concat(), "--search", None);
    }
    let preview = |extra: &[&str], expected: &str| {
        let raw = generate(&[&["--generate", "--dry-run", "--json"][..], extra].concat());
        let data: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(data["status"], expected, "{raw}");
        (data, raw)
    };
    let (data, raw) = preview(&[], "new");
    assert_eq!(data.get("line"), Some(&Value::Null));
    assert_eq!(data["path"], "app/admin/resources/user_resource.rs");
    assert!(!raw.contains("password") && !raw.contains(root.to_str().unwrap()));
    assert_eq!(data["search"], json!(["name"]));
    assert!(
        data["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["name"] == "name")
    );
    pristine();
    assert!(
        generate(&["--generate", "--no-search", "--dry-run"])
            .contains("const SEARCH: &'static [&'static str] = &[];")
    );
    pristine();
    generate(&["--generate", "--global", "--search=name"]);
    let content = fs::read_to_string(&resource).unwrap();
    check(&content);
    preview(&["--global", "--search=name"], "identical");
    preview(&[], "conflict");
    assert_eq!(fs::read_to_string(resource).unwrap(), content);
}

fn exercise(driver: &'static str, preview: bool) {
    static BUILD: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _lock = BUILD.lock().unwrap_or_else(|e| e.into_inner());
    verify(&build(&source(), &["admin"]), driver, preview);
}
#[test]
fn sqlite() {
    exercise("sqlite", false);
}
#[test]
fn mysql() {
    db::isolated("mysql", "mysql", || exercise("mysql", false));
}
#[test]
fn postgres() {
    db::isolated("postgres", "postgres", || exercise("pgsql", false));
}
#[test]
fn preview_sqlite() {
    exercise("sqlite", true);
}
#[test]
fn preview_mysql() {
    db::isolated("preview_mysql", "mysql", || exercise("mysql", true));
}
#[test]
fn preview_postgres() {
    db::isolated("preview_postgres", "postgres", || exercise("pgsql", true));
}
