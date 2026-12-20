//! Mailpit 只监听本机，不配置外部转发。复用驱动组合的 mail_notifications。
#[path = "../../../support/child.rs"]
mod child;
use super::{SUITE, Service};
use crate::service::docker;
use acceptance::{Scratch, run, source};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    net::SocketAddr,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::Duration,
};

fn volumes() -> BTreeSet<String> {
    docker(&["volume", "ls", "-q"])
        .lines()
        .map(str::to_string)
        .collect()
}
fn certificate(dir: &Path, name: &str, ca: bool) {
    let mut req = Command::new("openssl");
    req.current_dir(dir).stderr(Stdio::null()).args([
        "req",
        "-newkey",
        "rsa:2048",
        "-nodes",
        "-subj",
        &format!("/CN={name}"),
        "-keyout",
        &format!("{name}.key"),
        "-out",
        &format!("{name}.{}", if ca { "pem" } else { "csr" }),
    ]);
    if ca {
        req.args([
            "-x509",
            "-days",
            "2",
            "-addext",
            "basicConstraints=critical,CA:TRUE",
            "-addext",
            "keyUsage=critical,keyCertSign,cRLSign",
        ]);
    }
    assert!(run(&mut req, 60).success());
    if !ca {
        fs::write(dir.join("server.ext"),"subjectAltName=DNS:localhost\nbasicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\n").unwrap();
        assert!(
            run(
                Command::new("openssl").current_dir(dir).args([
                    "x509",
                    "-req",
                    "-in",
                    "localhost.csr",
                    "-CA",
                    "ca.pem",
                    "-CAkey",
                    "ca.key",
                    "-CAcreateserial",
                    "-days",
                    "2",
                    "-extfile",
                    "server.ext",
                    "-out",
                    "localhost.pem"
                ]),
                60
            )
            .success()
        );
    }
}

fn greeting(root: &Path, addr: SocketAddr, flag: &str) {
    let out = root.join(flag);
    let mut peer = Command::new("openssl")
        .current_dir(root)
        .args([
            "s_client",
            "-quiet",
            "-connect",
            &addr.to_string(),
            "-servername",
            "localhost",
            "-CAfile",
            "ca.pem",
            "-verify_return_error",
            "-verify_hostname",
            "localhost",
            flag,
        ])
        .stdin(Stdio::piped())
        .stdout(fs::File::create_new(&out).unwrap())
        .spawn()
        .unwrap();
    peer.stdin.take().unwrap().write_all(b"QUIT\r\n").unwrap();
    assert!(child::wait(&mut peer, 3).success(), "{flag}");
    assert!(
        fs::read_to_string(out).unwrap().starts_with("220"),
        "{flag}"
    );
}
fn get(http: SocketAddr, path: &str) -> Option<Vec<u8>> {
    let out = Command::new("curl")
        .args([
            "-qfs",
            "--noproxy",
            "*",
            "--max-time",
            "3",
            &format!("http://{http}/api/v1/{path}"),
        ])
        .output()
        .unwrap();
    out.status.success().then_some(out.stdout)
}
fn inbox(http: SocketAddr) -> Option<Value> {
    serde_json::from_slice(&get(http, "messages")?).ok()
}
fn test_inbox(dir: &Path, evidence: &Path, mode: &str, results: &mut Vec<Value>) {
    let database = format!("--database=/fixture/{mode}.sqlite");
    let mut flags = vec!["--disable-version-check", "--smtp-disable-rdns", &database];
    if mode != "plaintext" {
        flags.extend([
            "--smtp-tls-cert=/fixture/localhost.pem",
            "--smtp-tls-key=/fixture/localhost.key",
            "--smtp-auth-file=/fixture/auth.txt",
        ]);
        flags.push(if mode == "smtps" {
            "--smtp-require-tls"
        } else {
            "--smtp-require-starttls"
        });
    }
    if mode == "recipient-policy" {
        flags.push("--smtp-allowed-recipients=^allowed@example[.]test$");
    }
    let server = Service::smtp(dir, &flags);
    let smtp = server.address(1025);
    let http = server.address(8025);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert!(
            (0..100).any(|_| {
                if inbox(http).is_some() {
                    true
                } else {
                    thread::sleep(Duration::from_millis(100));
                    false
                }
            }),
            "Mailpit 还未就绪"
        );
        if mode == "smtps" {
            for (flag, version) in [("-tls1_2", "TLSv1.2"), ("-tls1_3", "TLSv1.3")] {
                greeting(dir, smtp, flag);
                results.push(json!({"case":version,"passed":true}));
            }
        }
        let mut variants = vec![""];
        if matches!(mode, "starttls" | "smtps") {
            variants.extend(["-wrong-password", "-untrusted-ca", "-wrong-hostname"]);
        }
        if mode == "starttls" {
            variants.extend(["-configured-sender", "-explicit-sender"]);
        }
        for variant in variants {
            let label = format!("{mode}{variant}");
            let rejected = matches!(mode, "plaintext" | "recipient-policy")
                || matches!(
                    variant,
                    "-wrong-password" | "-untrusted-ca" | "-wrong-hostname"
                );
            let mut cmd = SUITE.test("mail_notifications");
            for name in ["REJECT", "ERROR", "FROM_NAME", "EXPLICIT_FROM"] {
                cmd.env_remove(format!("SMTP_FIXTURE_{name}"));
            }
            let sender = match variant {
                "-explicit-sender" => {
                    cmd.env("SMTP_FIXTURE_FROM_NAME", "Billing Desk")
                        .env("SMTP_FIXTURE_EXPLICIT_FROM", "1");
                    "Order Desk"
                }
                "-configured-sender" => {
                    cmd.env("SMTP_FIXTURE_FROM_NAME", "Billing Desk");
                    "Billing Desk"
                }
                _ => "Receipt Portal",
            };
            let scheme = if mode == "smtps" { "smtps" } else { "smtp" };
            let password = if variant == "-wrong-password" {
                "wrong"
            } else {
                "fixture-secret"
            };
            let host = if variant == "-wrong-hostname" {
                "127.0.0.1"
            } else {
                "localhost"
            };
            let root = if variant == "-untrusted-ca" {
                "other.pem"
            } else {
                "ca.pem"
            };
            cmd.env("SSL_CERT_FILE", dir.join(root))
                .env("SSL_CERT_DIR", dir.join("empty-roots"))
                .env(
                    "SMTP_FIXTURE_URL",
                    format!("{scheme}://fixture-user:{password}@{host}:{}", smtp.port()),
                );
            if rejected {
                cmd.env("SMTP_FIXTURE_REJECT", "1");
            }
            if variant == "-wrong-password" {
                cmd.env(
                    "SMTP_FIXTURE_ERROR",
                    "SMTP server rejected the message (535)",
                );
            }
            if mode == "recipient-policy" {
                cmd.env(
                    "SMTP_FIXTURE_ERROR",
                    "SMTP server rejected the message (550)",
                );
            }
            let before = inbox(http).unwrap()["total"].as_u64().unwrap();
            let path = evidence.join(format!("{label}.log"));
            let log = fs::File::create_new(&path).unwrap();
            let status = run(
                cmd.args([
                    "smtp_delivery_fixture",
                    "--ignored",
                    "--exact",
                    "--nocapture",
                ])
                .stdout(log.try_clone().unwrap())
                .stderr(log),
                45,
            );
            assert!(
                status.success()
                    && fs::read_to_string(&path)
                        .unwrap()
                        .contains("test result: ok. 1 passed; 0 failed; 0 ignored;"),
                "见 {path:?}"
            );
            let after = inbox(http).unwrap();
            let count = after["total"].as_u64().unwrap();
            assert_eq!(count, before + u64::from(!rejected), "{label}");
            if !rejected {
                let message = &after["messages"][0];
                assert!(
                    message["Subject"]
                        .as_str()
                        .unwrap()
                        .contains("Order receipt")
                );
                assert_eq!(message["From"]["Name"], sender);
                let id = message["ID"].as_str().unwrap();
                let raw = get(http, &format!("message/{id}/raw")).unwrap();
                let text = String::from_utf8_lossy(&raw);
                assert!(
                    text.contains("recipient@example.test") && !text.contains("fixture-secret")
                );
                fs::write(evidence.join(format!("{label}.eml")), raw).unwrap();
            }
            results
                .push(json!({"case":label,"rejected":rejected,"inbox_count":count,"passed":true}));
            println!("通过 {label}");
        }
    }));
    let log = Command::new("docker")
        .args(["logs", server.id()])
        .output()
        .unwrap();
    fs::write(
        evidence.join(format!("{mode}-server.log")),
        [log.stdout, log.stderr].concat(),
    )
    .unwrap();
    if let Err(e) = result {
        std::panic::resume_unwind(e)
    }
}

#[test]
fn smtp_delivery() {
    std::sync::LazyLock::force(&SUITE);
    let temp = Scratch::new("smtp");
    let dir = temp.path().join("mailpit");
    let evidence = source()
        .join("target/tmp")
        .join(format!("smtp-{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(evidence.parent().unwrap()).unwrap();
    for folder in [&dir, &evidence] {
        let mut create = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            create.mode(0o700);
        }
        create.create(folder).unwrap();
    }
    println!("SMTP 证据目录 {}", evidence.display());
    fs::create_dir(dir.join("empty-roots")).unwrap();
    let before = volumes();
    for name in ["ca", "other", "localhost"] {
        certificate(&dir, name, name != "localhost");
    }
    fs::write(dir.join("auth.txt"), "fixture-user:fixture-secret\n").unwrap();
    let mut results = Vec::new();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        for mode in ["starttls", "smtps", "plaintext", "recipient-policy"] {
            test_inbox(&dir, &evidence, mode, &mut results);
        }
    }));
    fs::write(
        evidence.join("results.json"),
        serde_json::to_vec_pretty(&results).unwrap(),
    )
    .unwrap();
    assert!(before.is_subset(&volumes()), "既有 Docker 数据卷丢失");
    if let Err(e) = result {
        std::panic::resume_unwind(e)
    }
    assert_eq!(results.len(), 14);
}
