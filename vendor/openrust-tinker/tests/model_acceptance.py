"""通过默认 Tinker 工作区验收隔离应用适配层的 SQLite 事务。"""

import argparse
from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import tomllib


def verify(artisan, engine, app, stage):
    manifest = app / "Cargo.toml"
    if "lib" in tomllib.loads(manifest.read_text(encoding="utf-8")):
        raise ValueError(f"验收需要尚未配置 [lib] 的隔离应用快照：{manifest}")
    config = app / "storage/framework/tinker"
    config.mkdir(parents=True)
    adapter = Path(__file__).with_name("fixtures") / "model_adapter.rs"
    with (app / "tinker_application_probe.rs").open("xb") as output:
        output.write(adapter.read_bytes())
    with manifest.open("a", encoding="utf-8") as output:
        output.write('\n[lib]\nname = "tinker_application_probe"\npath = "tinker_application_probe.rs"\n')
    run = Path(tempfile.mkdtemp(prefix="default-model-", dir=stage))
    database = run / "notebook.sqlite"
    with closing(sqlite3.connect(database)) as connection:
        connection.executescript("""
            CREATE TABLE notebook_entries (id INTEGER PRIMARY KEY, title TEXT NOT NULL);
            CREATE TABLE audit (operation TEXT, title TEXT);
            CREATE TRIGGER insert_audit AFTER INSERT ON notebook_entries
            BEGIN INSERT INTO audit VALUES ('insert', new.title); END;
        """)
    (config / "init.evcxr").write_text(
        f':dep tinker_application_probe = {{ package = "openrust", path = {json.dumps(app.as_posix(), ensure_ascii=False)}, features = ["tinker"] }}\n',
        encoding="utf-8",
    )
    (config / "prelude.rs").write_text(
        "use tinker_application_probe::{Db, Model, NotebookEntry, Session, Transaction, Value};\n"
        "let session: Session = Session::boot();\n",
        encoding="utf-8",
    )
    env = {
        key: value for key, value in os.environ.items()
        if not key.startswith(("APP_", "DB_", "QUEUE_", "CACHE_", "SESSION_"))
    }
    env.update(
        APP_BASE_PATH=str(app),
        APP_ENV="local",
        APP_LOCALE="en",
        DB_CONNECTION="sqlite",
        DB_DATABASE=str(database),
        CARGO_PROFILE_DEV_DEBUG="0",
        CARGO_PROFILE_DEV_OPT_LEVEL="0",
        CARGO_PROFILE_DEV_CODEGEN_UNITS="16",
        CARGO_PROFILE_DEV_INCREMENTAL="false",
    )
    expressions = [
        'println!("SINGLETON={}", session.increment());',
        'println!("SINGLETON={}", session.increment());',
        'session.verify_commands(); println!("ARTISAN_COMMANDS");',
        'let mut transaction: Transaction = session.evaluate(|| async { Db::begin_transaction().await.unwrap() }); println!("BEGIN");',
        'session.evaluate({ let connection = &mut transaction; || async move { let mut row = NotebookEntry::new_instance([("title".into(), Value::Text("draft".into()))].into()).unwrap(); assert!(row.save_in_transaction(connection).await.unwrap()); } }); println!("INSERT");',
        'session.evaluate({ let connection = &mut transaction; || async move { connection.commit().await.unwrap(); } }); println!("COMMIT");',
        'println!("AFTER={:?}", session.evaluate(|| async { NotebookEntry::find(1_i64).await.unwrap().unwrap().get_attribute("title").cloned() }));',
    ]
    stdout = run / "stdout.log"
    stderr = run / "stderr.log"
    with stdout.open("w", encoding="utf-8") as output, stderr.open("w", encoding="utf-8") as errors:
        result = subprocess.run(
            [artisan, "artisan", "tinker", "--engine", engine, "--plain"],
            cwd=app, env=env, input="\n".join([*expressions, ":quit", ""]), text=True,
            encoding="utf-8", stdout=output, stderr=errors, timeout=3600,
        )
    assert result.returncode == 0, (result.returncode, stderr)
    output = stdout.read_text(encoding="utf-8")
    for expected in ('SINGLETON=1', 'SINGLETON=2', 'ARTISAN_COMMANDS', 'BEGIN', 'INSERT', 'COMMIT', 'AFTER=Some(Text("draft"))'):
        assert any(line.rstrip().endswith(expected) for line in output.splitlines()), (expected, stdout)
    with closing(sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)) as connection:
        assert connection.execute("pragma integrity_check").fetchone() == ("ok",)
        assert connection.execute("select id, title from notebook_entries").fetchall() == [(1, "draft")]
        assert connection.execute("select operation, title from audit").fetchall() == [("insert", "draft")]
    assert not list((app / "target/tmp/tinker").iterdir())
    print("PASS default workspace startup, singleton identity, transaction and cleanup", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("artisan", "engine"):
        parser.add_argument(name, type=Path)
    parser.add_argument("app", type=Path, help="将写入适配层和预载文件的隔离应用源码快照")
    parser.add_argument("stage", type=Path)
    args = parser.parse_args()
    args.stage.mkdir(parents=True, exist_ok=True)
    verify(args.artisan.resolve(), args.engine.resolve(), args.app.resolve(), args.stage.resolve())
