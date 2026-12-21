use super::{LOCK, db, http::Server, modes::Host, site};
use acceptance::{Scratch, build, run, source};
use std::{net::TcpListener, process::Command};

fn verify(driver: &'static str, with_chat: bool) {
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = Scratch::new("forum-direct");
    let host = Host::new(tmp.path().join("site"), driver);
    // 官方 admin-api 预设包含 Chat。另编译精简宿主核对模块没有直接依赖。
    let _manifest = (!with_chat).then(|| {
        super::host::HostFile::edit(
            source().join("Cargo.toml"),
            &[(r#""reverb", "chat", "sms""#, r#""reverb", "sms""#)],
        )
    });
    let app = build(&source(), &["admin", "forum"]);
    let binary = host.root.join(app.file_name().unwrap());
    std::fs::copy(&app, &binary).unwrap();
    host.artisan(&binary, &["migrate", "--force"]);
    host.artisan(&binary, &["module:migrate", "Forum", "--force"]);
    host.db.fixture_write(site::ACCOUNT);
    for name in ["alice", "bob"] {
        host.db.fixture_write(&format!("INSERT INTO users(name,email,password) SELECT '{name}','{name}@example.test',password FROM users WHERE id=1"));
    }
    for id in ["1", "2", "3"] {
        host.artisan(&binary, &["admin:user", id]);
    }
    host.db
        .fixture_write("INSERT INTO forum_boards(id,name,visibility) VALUES(1,'Forum','members')");
    host.db.fixture_write("INSERT INTO forum_topics(id,board_id,author_id,title,kind,content,state) VALUES(1,1,2,'Direct test','discussion','Test','open')");
    if !with_chat {
        assert!(
            host.db
                .column("SELECT name FROM sqlite_master WHERE type='table' AND name LIKE 'chat_%'")
                .is_empty()
        );
        let server = host.launch(&binary);
        let reader = super::Session::login(&server, "admin");
        let cookies = reader
            .cookies
            .values()
            .cloned()
            .collect::<Vec<_>>()
            .join("; ");
        let get = |path| server.send("GET", path, "text/html", Some(("Cookie", &cookies)));
        let page = get("/forum/topics/1");
        assert_eq!(page.status(), 200);
        assert!(page.body.contains("Direct test"));
        assert!(!page.body.contains("class=\"direct\""));
        assert_eq!(get("/chat").status(), 404);
        println!("Forum without Chat: no tables, links or route PASS");
        return;
    }
    let socket = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
        .to_string();
    let launch = |enabled: &str| {
        Server::launch(host.command(&binary).envs([
            ("APP_URL", "http://127.0.0.1"),
            ("REVERB_ENABLED", enabled),
            ("REVERB_SERVER_HOST", "127.0.0.1"),
            ("REVERB_SERVER_PORT", &socket),
            ("REVERB_HOST", "127.0.0.1"),
            ("REVERB_PORT", &socket),
            ("REVERB_SCHEME", "http"),
            ("REVERB_APP_ID", "42"),
            ("REVERB_APP_KEY", "probe"),
            ("REVERB_APP_SECRET", "forum-test-secret"),
            ("REVERB_SCALING_ENABLED", "false"),
            ("APP_DISABLED_RUNNERS", "queue"),
        ]))
    };
    let first = launch("true");
    let second = launch("false");
    assert!(
        run(
            Command::new("node")
                .current_dir(source())
                .arg("modules/forum/tests/direct.mjs")
                .arg(format!("http://{}", first.address))
                .arg(format!("http://{}", second.address)),
            120
        )
        .success()
    );
    assert_eq!(
        host.db
            .column("SELECT COUNT(*) FROM chat_messages WHERE conversation='direct:1:2'"),
        ["4"]
    );
    assert_eq!(host.db.column("SELECT COUNT(*) FROM chat_blocks"), ["0"]);
    assert_eq!(
        host.db
            .column("SELECT COUNT(DISTINCT request_id) FROM chat_messages"),
        ["4"]
    );
    println!("{driver} 论坛私信、双节点重放、屏蔽、真实私有频道和重连通过");
}

#[test]
fn sqlite() {
    verify("sqlite", true)
}
#[test]
fn mysql() {
    db::isolated("direct::mysql", "mysql", || verify("mysql", true))
}
#[test]
fn postgres() {
    db::isolated("direct::postgres", "postgres", || verify("pgsql", true))
}

#[test]
fn without_chat() {
    verify("sqlite", false)
}
