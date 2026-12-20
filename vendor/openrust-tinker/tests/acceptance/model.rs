use super::{Scratch, capture, cli, engine, evidence, fs, source};
use rusqlite::{Connection, OpenFlags};

#[test]
fn model_transaction() {
    let tmp = Scratch::new("tinker-model");
    let app = tmp.application(&source());
    let logs = evidence("model");
    let config = app.join("storage/framework/tinker");
    fs::create_dir_all(&config).unwrap();
    // 仅替换本次独占快照的库入口，避免给已有应用重复追加 [lib]。
    let manifest = app.join("Cargo.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    let target = "[lib]\nname = \"app\"\npath = \"lib.rs\"";
    assert_eq!(text.matches(target).count(), 1);
    // Evcxr 首次编译空 eval 会重解依赖。沿用应用锁定的编辑类型版本，保持序列化契约。
    let lock = fs::read_to_string(app.join("Cargo.lock")).unwrap();
    assert!(lock.contains("name = \"mago-text-edit\"\nversion = \"1.23.0\""));
    // 多次求值共用应用和内置 SQLite 的同一份动态库，跨输入持有事务时不能切换运行实例。
    fs::write(
        manifest,
        text.replace(
            target,
            "[lib]\nname = \"tinker_application_probe\"\npath = \"tinker_application_probe.rs\"\ncrate-type = [\"dylib\"]",
        ),
    )
    .unwrap();
    let probe = app.join("tinker_application_probe.rs");
    fs::File::create_new(&probe).unwrap();
    fs::write(probe, include_str!("../fixtures/model_adapter.rs")).unwrap();
    let db = logs.join("notebook.sqlite");
    Connection::open(&db)
        .unwrap()
        .execute_batch(
            "
 CREATE TABLE notebook_entries (id INTEGER PRIMARY KEY, title TEXT NOT NULL);
 CREATE TABLE audit (operation TEXT, title TEXT);
 CREATE TRIGGER insert_audit AFTER INSERT ON notebook_entries
 BEGIN INSERT INTO audit VALUES ('insert', new.title); END;",
        )
        .unwrap();
    let path = serde_json::to_string(&app.to_str().unwrap().replace('\\', "/")).unwrap();
    fs::write(config.join("init.evcxr"),format!(":dep mago-text-edit = \"=1.23.0\"\n:dep tinker_application_probe = {{ package = \"openrust\", path = {path}, features = [\"tinker\"] }}\n")).unwrap();
    fs::write(config.join("prelude.rs"),"use tinker_application_probe::{Db, Model, NotebookEntry, Session, Transaction, Value};\nlet session: Session = Session::boot();\n").unwrap();
    let mut command = cli(&app);
    for (name, _) in std::env::vars_os() {
        if ["APP_", "DB_", "QUEUE_", "CACHE_", "SESSION_"]
            .iter()
            .any(|p| name.to_string_lossy().starts_with(p))
        {
            command.env_remove(name);
        }
    }
    command
        .env("APP_BASE_PATH", &app)
        .env("APP_ENV", "local")
        .env("APP_LOCALE", "en")
        .env("DB_CONNECTION", "sqlite")
        .env("DB_DATABASE", &db)
        .env("CARGO_PROFILE_DEV_DEBUG", "0")
        .env("CARGO_PROFILE_DEV_OPT_LEVEL", "0")
        .env("CARGO_PROFILE_DEV_CODEGEN_UNITS", "16")
        .env("CARGO_PROFILE_DEV_INCREMENTAL", "false")
        .arg("--engine")
        .arg(engine())
        .arg("--plain");
    // macOS 的 rust-objcopy 无法处理引擎生成的部分动态链接目标。
    if cfg!(target_os = "macos") {
        command.env("CARGO_PROFILE_DEV_STRIP", "none");
    }
    let input = r#"println!("SINGLETON={}", session.increment());
println!("SINGLETON={}", session.increment());
session.verify_commands(); println!("ARTISAN_COMMANDS");
let mut transaction: Transaction = session.evaluate(|| async { Db::begin_transaction().await.unwrap() }); println!("BEGIN");
session.evaluate({ let connection = &mut transaction; || async move { let mut row = NotebookEntry::new_instance([("title".into(), Value::Text("draft".into()))].into()).unwrap(); assert!(row.save_in_transaction(connection).await.unwrap()); } }); println!("INSERT");
session.evaluate({ let connection = &mut transaction; || async move { connection.commit().await.unwrap(); } }); println!("COMMIT");
println!("AFTER={:?}", session.evaluate(|| async { NotebookEntry::find(1_i64).await.unwrap().unwrap().get_attribute("title").cloned() }));
:quit
"#;
    let (status, out, err) = capture(&mut command, &logs, "session", input, 3600);
    assert_eq!(status, 0, "{err}");
    for expected in [
        "SINGLETON=1",
        "SINGLETON=2",
        "ARTISAN_COMMANDS",
        "BEGIN",
        "INSERT",
        "COMMIT",
        "AFTER=Some(Text(\"draft\"))",
    ] {
        assert!(
            out.lines().any(|s| s.trim_end().ends_with(expected)),
            "缺少 {expected}: {out} {err}"
        );
    }
    let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let rows = |sql: &str| {
        conn.prepare(sql)
            .unwrap()
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert_eq!(
        rows("select integrity_check,'' from pragma_integrity_check"),
        [("ok".into(), String::new())]
    );
    assert_eq!(
        rows("select cast(id as text),title from notebook_entries"),
        [("1".into(), "draft".into())]
    );
    assert_eq!(
        rows("select operation,title from audit"),
        [("insert".into(), "draft".into())]
    );
    assert!(
        fs::read_dir(app.join("target/tmp/tinker"))
            .unwrap()
            .next()
            .is_none()
    );
}
