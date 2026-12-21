//! 在原隔离宿主之外恢复整站。数据库与私有文件以同一段无写入窗口为准。
use super::{Host, Session, Topic, http, site};
use acceptance::{Scratch, run};
use serde_json::{Value::Null, json};
use std::{
    env, fs,
    path::{Component, Path},
    process::Command,
};

fn restore_database(host: &Host, target: &Path, app: &mut Command) {
    let dump = target.join("snapshot");
    if host.db.driver == "sqlite" {
        let source = rusqlite::Connection::open_with_flags(
            host.root.join("db.sqlite"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        source
            .execute("VACUUM INTO ?1", [dump.to_str().unwrap()])
            .unwrap();
        let db = target.join("restored.sqlite");
        fs::copy(&dump, &db).unwrap();
        let restored = rusqlite::Connection::open(&db).unwrap();
        assert_eq!(
            restored
                .query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "ok"
        );
        app.env("DB_CONNECTION", "sqlite").env("DB_DATABASE", db);
        return;
    }
    // Database::new 已核对 Docker tmpfs、验收标签、URL 和相同容器的端口。
    let (engine, backup, restore) = match host.db.driver {
        "mysql" => (
            "MYSQL",
            r#"export MYSQL_PWD="$MYSQL_ROOT_PASSWORD"
            exec mysqldump -uroot --single-transaction --quick --no-tablespaces --hex-blob --set-gtid-purged=OFF --skip-add-drop-table "$MYSQL_DATABASE""#,
            r#"export MYSQL_PWD="$MYSQL_ROOT_PASSWORD"
            mysql -uroot -e 'CREATE DATABASE forum_restore'
            exec mysql -uroot --default-character-set=utf8mb4 forum_restore"#,
        ),
        "pgsql" => (
            "POSTGRES",
            r#"export PGPASSWORD="$POSTGRES_PASSWORD"
            exec pg_dump -h 127.0.0.1 -U "$POSTGRES_USER" -Fc "$POSTGRES_DB""#,
            r#"export PGPASSWORD="$POSTGRES_PASSWORD"
            createdb -h 127.0.0.1 -U "$POSTGRES_USER" forum_restore
            exec pg_restore -h 127.0.0.1 -U "$POSTGRES_USER" -d forum_restore --no-owner --no-privileges --single-transaction"#,
        ),
        _ => unreachable!(),
    };
    let container = env::var(format!("ACCEPTANCE_{engine}_CONTAINER")).unwrap();
    let url = env::var(format!("TEST_{engine}_URL")).unwrap();
    let prefix = url.strip_suffix("/acceptance_fixture").unwrap();
    let exec = |script: &str| {
        let mut c = Command::new("docker");
        c.args(["exec", "-i", &container, "sh", "-ec", script]);
        c
    };
    assert!(
        run(
            exec(backup).stdout(fs::File::create_new(&dump).unwrap()),
            60
        )
        .success()
    );
    assert!(fs::metadata(&dump).unwrap().len() > 0);
    assert!(
        exec(restore)
            .stdin(fs::File::open(&dump).unwrap())
            .status()
            .unwrap()
            .success()
    );
    let client = if engine == "MYSQL" {
        r#"MYSQL_PWD="$MYSQL_ROOT_PASSWORD" exec mysql -uroot --batch --skip-column-names forum_restore -e "$1""#
    } else {
        r#"PGPASSWORD="$POSTGRES_PASSWORD" exec psql -h 127.0.0.1 -U "$POSTGRES_USER" -d forum_restore -Atc "$1""#
    };
    for table in [
        "migrations",
        "forum_topics",
        "forum_replies",
        "admin_media_references",
        "forum_sanctions",
        "notifications",
    ] {
        let query = format!("SELECT COUNT(*) FROM {table}");
        let output = exec(client).args(["sh", &query]).output().unwrap();
        assert!(
            output.status.success(),
            "还原后无法查询 {table}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            host.db.column(&query),
            [String::from_utf8(output.stdout).unwrap().trim()],
            "{table}"
        );
    }
    app.env("DB_CONNECTION", host.db.driver)
        .env("DB_DATABASE", "forum_restore")
        .env("DB_URL", format!("{prefix}/forum_restore"));
}

fn verify_media(backup: &Path, private: &Path, paths: &[String]) -> bool {
    paths.iter().all(|path| {
        let Ok(expected) = fs::read(backup.join(path)) else {
            return false;
        };
        !expected.is_empty() && fs::read(private.join(path)).is_ok_and(|data| data == expected)
    })
}

pub(super) fn verify(host: &Host, binary: &Path, original: &http::Server) {
    let scratch = Scratch::new("forum-restore");
    let root = scratch.path();
    let mut cmd = site::command(binary, root);
    // 与原站共用夹具的连接配置，清除会覆盖 DB_URL 的空 DATABASE_URL，再指定恢复库。
    host.db.configure(&mut cmd);
    let source = host.root.join("storage/app/private");
    let private = root.join("storage/app/private");
    let backup = root.join("private-snapshot");
    let paths = host.db.column("SELECT path FROM admin_media ORDER BY id");
    assert!(paths.len() >= 3);
    assert_eq!(host.db.column("SELECT COUNT(*) FROM jobs"), ["0"]);
    for path in &paths {
        assert!(
            Path::new(path)
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
        );
        let dst = backup.join(path);
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::copy(source.join(path), dst).unwrap();
    }
    restore_database(host, root, &mut cmd);
    assert!(!verify_media(&backup, &private, &paths));
    for path in &paths {
        let dst = private.join(path);
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::copy(backup.join(path), dst).unwrap();
    }
    assert!(verify_media(&backup, &private, &paths));
    let id = host
        .db
        .column("SELECT id FROM forum_topics WHERE title='Hot topic'")[0]
        .parse()
        .unwrap();
    let server = http::Server::launch(&mut cmd);
    let threads = Topic {
        first: original,
        second: original,
        id,
    };
    let read = |node: &http::Server| {
        threads
            .replies(None, node, &Null, "?after=30", false, &[200])
            .1
    };
    let before = read(original);
    assert_eq!(before.as_array().unwrap().len(), 2);
    assert_eq!(before, read(&server));
    assert_ne!(original.address, server.address);
    let user = Session::login(&server, "editor");
    assert_eq!(
        threads.post(
            &user,
            &json!({"content":"Only in recovery","request_id":"restored-isolation-1"}),
            201
        )["floor"],
        33
    );
    assert_eq!(read(&server).as_array().unwrap().len(), 3);
    assert_eq!(read(original), before);
    let article = host
        .db
        .column("SELECT id FROM forum_topics WHERE title='Merged files'")[0]
        .parse::<u64>()
        .unwrap();
    let file = host
        .db
        .column("SELECT id FROM admin_media WHERE name='walk.png'")[0]
        .parse::<u64>()
        .unwrap();
    let asset = format!("/forum/topics/{article}/files/2/{file}");
    assert_eq!(server.send("GET", &asset, "*/*", None).status(), 404);
    let admin = Session::login(&server, "admin");
    let cookie = admin
        .cookies
        .values()
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    let response = Command::new("curl")
        .args([
            "-q",
            "--noproxy",
            "*",
            "--max-time",
            "8",
            "--fail",
            "--silent",
            "--show-error",
            "--cookie",
            &cookie,
            &format!("http://{}{asset}", server.address),
        ])
        .output()
        .unwrap();
    assert!(response.status.success());
    let stored = host
        .db
        .column("SELECT path FROM admin_media WHERE name='walk.png'");
    assert_eq!(response.stdout, fs::read(backup.join(&stored[0])).unwrap());
    drop(server);
    assert!(verify_media(&backup, &source, &paths));
    assert_eq!(read(original), before);
    println!(
        "{} native snapshot, missing media rejected, recovered file ACL and bytes, isolated write and switchback PASS",
        host.db.driver
    );
}
