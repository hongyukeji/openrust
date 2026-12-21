//! 后台邮件只允许试发给登录人。用本地 SMTP 记录信封并控制最终回执。
use super::{Scratch, Session, build, db, http, run, site, source};
use serde_json::{Value::Null, json};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
    time::{Duration, Instant},
};

fn receive(listener: &TcpListener, accepted: bool, subject: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut socket = loop {
        match listener.accept() {
            Ok((socket, _)) => break socket,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(10))
            }
            Err(e) => panic!("等待本地 SMTP 连接失败 {e}"),
        }
    };
    socket.set_nonblocking(false).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut reader = BufReader::new(socket.try_clone().unwrap());
    socket.write_all(b"220 localhost ESMTP\r\n").unwrap();
    for (prefix, response) in [
        ("EHLO ", "250 localhost\r\n"),
        ("MAIL FROM:<desk@example.test>", "250 OK\r\n"),
        ("RCPT TO:<admin@example.test>", "250 OK\r\n"),
        ("DATA", "354 Start\r\n"),
    ] {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with(prefix), "{prefix}");
        socket.write_all(response.as_bytes()).unwrap();
    }
    let mut message = String::new();
    loop {
        let mut line = String::new();
        assert_ne!(reader.read_line(&mut line).unwrap(), 0);
        if line == ".\r\n" {
            break;
        }
        message.push_str(&line);
        assert!(message.len() < 64 * 1024);
    }
    assert!(message.contains(&format!("Subject: {subject}")));
    let reply = if accepted {
        "250 OK\r\n"
    } else {
        "550 mail-private-fixture\r\n"
    };
    socket.write_all(reply.as_bytes()).unwrap();
}

#[test]
fn smtp() {
    let bin = build(&source(), &["admin-api"]);
    let scratch = Scratch::new("admin-mail");
    let root = scratch.path();
    let db = db::Database::new("sqlite", root);
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let command = || {
        let mut cmd = site::command(&bin, root);
        db.configure(&mut cmd);
        cmd.env("QUEUE_CONNECTION", "database");
        cmd.env_remove("MAIL_URL")
            .env_remove("MAIL_USERNAME")
            .env_remove("MAIL_PASSWORD")
            .env("MAIL_HOST", "127.0.0.1")
            .env(
                "MAIL_PORT",
                listener.local_addr().unwrap().port().to_string(),
            )
            .env("MAIL_SCHEME", "smtp")
            .env("MAIL_FROM_ADDRESS", "default@example.test");
        cmd
    };
    assert!(run(command().args(["artisan", "migrate", "--force"]), 45).success());
    db.fixture_write(site::ACCOUNT);
    assert!(run(command().args(["artisan", "admin:user", "1"]), 45).success());
    let first = http::Server::launch(&mut command());
    let second = http::Server::launch(command().env("MAIL_URL", "invalid:mail-private-fixture"));
    let mut admin = Session::login(&first, "admin");
    let mut peer = Session::login(&second, "admin");
    let path = "settings/ui_mail";
    let send = "settings/ui_mail/send-test";
    let initial = admin.call("GET", path, Null, 200);
    assert_eq!(initial["values"]["enabled"], false);
    let old = json!({"revision":initial["revision"]});
    peer.call("POST", send, old.clone(), 409);
    for invalid in [
        json!({"password":"mail-private-fixture"}),
        json!({"host":"127.0.0.1"}),
        json!({"from_address":"invalid"}),
    ] {
        admin.call(
            "PATCH",
            path,
            json!({"original":initial["values"],"revision":initial["revision"],"values":invalid}),
            422,
        );
    }
    let sender = json!({"enabled":true,"from_name":"Editorial","from_address":"desk@example.test"});
    admin.call(
        "PATCH",
        path,
        json!({"original":initial["values"],"revision":initial["revision"],"values":sender}),
        204,
    );
    let saved = peer.call("GET", path, Null, 200);
    assert_eq!(saved["values"], sender);
    let test = json!({"revision":saved["revision"]});
    peer.call("POST", send, old, 409);
    let failed = peer.envelope("POST", send, test.clone(), 503);
    // 两个节点共用限流计数，切换目录后再独立验证回执。
    assert!(!failed.to_string().contains("mail-private-fixture"));
    admin.call("POST", send, test.clone(), 429);

    let next =
        || http::Server::launch(command().env("APP_STORAGE_PATH", root.join("smtp-storage")));
    let mut bad = test.clone();
    bad["to"] = json!("other@example.test");
    let server = next();
    let mut editor = Session::login(&server, "admin");
    editor.call("POST", send, bad, 422);
    assert!(listener.accept().is_err());
    thread::scope(|s| {
        let receiver = s.spawn(|| receive(&listener, true, "OpenRust Admin SMTP"));
        editor.call("POST", send, test.clone(), 204);
        receiver.join().unwrap();
    });
    let trial = super::message_trial(&mut editor, "mail");
    thread::scope(|s| {
        let receiver = s.spawn(|| receive(&listener, true, "Notice Issue"));
        editor.call(
            "POST",
            &trial,
            json!({"revision":1,"values":{"name":"Issue"}}),
            204,
        );
        receiver.join().unwrap();
    });
    let batch = super::queued_notice(&mut editor, &trial);
    thread::scope(|s| {
        let receiver = s.spawn(|| receive(&listener, false, "Notice Issue"));
        super::consume(command());
        receiver.join().unwrap();
    });
    super::check_status(&mut editor, batch, "uncertain", "***@***");
    assert!(listener.accept().is_err());
    let failure = next();
    let mut other = Session::login(&failure, "admin");
    let refused = thread::scope(|s| {
        let receiver = s.spawn(|| receive(&listener, false, "OpenRust Admin SMTP"));
        let response = other.envelope("POST", send, test.clone(), 502);
        receiver.join().unwrap();
        response
    });
    assert!(!refused.to_string().contains("mail-private-fixture"));
    editor.call("POST", send, test.clone(), 429);
    let log = editor.call(
        "GET",
        "audit?event=admin.api.settings.ui_mail.send_test",
        Null,
        200,
    );
    let rows = log["items"].as_array().unwrap();
    for status in [204, 502, 503] {
        assert!(rows.iter().any(|r| r["status"] == status));
    }
    for secret in [
        "mail-private-fixture",
        "desk@example.test",
        "admin@example.test",
    ] {
        assert!(!log.to_string().contains(secret));
    }
    admin.call(
        "PATCH",
        path,
        json!({"original":saved["values"],"revision":saved["revision"],"values":{"enabled":false}}),
        204,
    );
    assert_eq!(
        peer.call("GET", path, Null, 200)["values"]["enabled"],
        false
    );
    db.fixture_write(
        "DELETE FROM admin_role_permissions WHERE ability='admin.settings.ui_mail.update'",
    );
    // 上一个节点仍在限流窗口内。独立缓存下核对撤权，不能将 429 误作授权拒绝。
    admin.call("POST", send, test.clone(), 429);
    let limited = http::Server::launch(command().env("APP_STORAGE_PATH", root.join("restricted")));
    Session::login(&limited, "admin").call("POST", send, test, 403);
    assert!(listener.accept().is_err());
}
