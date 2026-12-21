//! 在原隔离宿主之外恢复整站。数据库与私有文件以同一段无写入窗口为准。
use super::{Host, Session, Topic, http, site};
use acceptance::Scratch;
use serde_json::{Value::Null, json};
use std::{
    fs,
    path::{Component, Path},
    process::Command,
};

#[path = "../../../support/database_snapshot.rs"]
mod database_snapshot;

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
    let home = scratch.path().join("restore_forum");
    fs::create_dir(&home).unwrap();
    let root = home.as_path();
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
    let snapshot = database_snapshot::Snapshot::capture(
        &host.db,
        &host.root.join("db.sqlite"),
        scratch.path().join("database-backup"),
    );
    snapshot
        .restore(
            &snapshot.path,
            root,
            &mut cmd,
            &[
                "migrations",
                "forum_topics",
                "forum_replies",
                "admin_media_references",
                "forum_sanctions",
                "notifications",
            ],
        )
        .unwrap();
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
