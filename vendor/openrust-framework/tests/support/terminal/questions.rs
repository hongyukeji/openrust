#[path = "interactive.rs"]
mod interactive;

use interactive::{Output, Session};
use rustix::termios::{LocalModes, tcgetattr};
use serde_json::{Value, json};
use std::{thread, time::Duration};

pub fn exercise(fixture: &str, stderr: bool) {
    let mut cases = vec!["style", "style-cancel"];
    if fixture == "style_questions_cli_driver" {
        cases.extend(["typed-default", "typed-invalid", "typed-cancel"]);
    }
    let mut results = Vec::new();
    for case in cases {
        let typed = case.starts_with("typed-");
        let cancel = case.ends_with("-cancel");
        let root = tempfile::tempdir().unwrap();
        let release = root.path().join("release");
        let mut session = Session::start(fixture, typed, |cmd| {
            cmd.env("STYLE_QUESTIONS_ROOT", root.path())
                .env("STYLE_QUESTIONS_LIVE", "1")
                .env("STYLE_QUESTIONS_RELEASE", &release)
                .env_remove("STYLE_QUESTIONS_TYPED")
                .env_remove("STYLE_QUESTIONS_INVALID");
            if typed {
                cmd.env("STYLE_QUESTIONS_TYPED", "1");
            }
        });
        let prompt = |o: &Output| {
            String::from_utf8_lossy(if stderr { &o.stderr } else { &o.stdout }).into_owned()
        };
        let until = |session: &mut Session, key: &str| {
            session.wait_for(|o| {
                let text = prompt(o);
                text.contains(key) && text.ends_with(" > ")
            });
        };
        until(&mut session, "Name");
        thread::sleep(Duration::from_millis(100));
        if case == "style" {
            session.send("bad\r");
            session.wait_for(|o| {
                let text = prompt(o);
                text.matches("Name").count() >= 2 && text.ends_with(" > ")
            });
            assert!(prompt(&session.output).contains("Try again"));
        }
        session.send(if typed { "\r" } else { "Ada\r" });
        until(&mut session, "Password");
        thread::sleep(Duration::from_millis(100));
        assert!(
            !tcgetattr(&session.tty.slave)
                .unwrap()
                .local_modes
                .contains(LocalModes::ECHO)
        );
        let expected = if cancel {
            session.send("\x03");
            130
        } else if case == "typed-invalid" {
            session.send("bad-secret\r");
            1
        } else {
            session.send(if typed { "\r" } else { "sample-secret\r" });
            until(&mut session, "Continue");
            session.send("\r");
            if !typed {
                until(&mut session, "Color");
                session.send("\r");
            }
            0
        };
        let marker = format!("STYLE_QUESTIONS_STATUS:{expected}");
        session.wait_for(|o| String::from_utf8_lossy(&o.stderr).contains(&marker));
        session.tty.restored();
        std::fs::write(&release, []).unwrap();
        let output = session.finish(expected);
        let out = String::from_utf8(output.stdout).unwrap();
        let err = String::from_utf8(output.stderr).unwrap();
        let echo = String::from_utf8(output.echo).unwrap();
        let all = format!("{out}{err}{echo}");
        for secret in ["sample-secret", "bad-secret", "default-secret"] {
            assert!(!all.contains(secret), "隐藏输入发生回显");
        }
        match case {
            "style" => {
                let line = err
                    .lines()
                    .find_map(|s| s.strip_prefix("STYLE_QUESTIONS_META:"))
                    .unwrap();
                assert_eq!(
                    serde_json::from_str::<Value>(line).unwrap(),
                    json!({"name":{"name":"ADA"},"secret":{"length":13},"confirm":true,"choice":"green"})
                );
            }
            "typed-default" => assert!(out.contains("RESULT=Guest/14/true")),
            "typed-invalid" => assert!(err.contains("密码校验失败")),
            _ => {}
        }
        results.push(json!({"case":case,"cancel":cancel,"passed":true,"exitcode":expected,"hidden_echo_disabled":true,"terminal_restored":true,"password_not_echoed":true}));
    }
    println!("{}", json!({"cases":results,"passed":true}));
}
