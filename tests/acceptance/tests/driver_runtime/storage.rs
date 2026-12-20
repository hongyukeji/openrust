use super::{Binaries, Scratch, Service, check};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Write,
    net::TcpListener,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
const IMAGE: &str =
    "chrislusf/seaweedfs@sha256:ccad23e18639c8b98cee17e7100b95830a06077b56d8e5b006d6dcf8ec5e94a0";

struct Native(Child);
impl Drop for Native {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn serve(keys: &[(&str, &str)], test: impl FnOnce(u16)) {
    if let Some(binary) = env::var_os("TEST_WEBHOOK_SEAWEEDFS_BINARY") {
        let binary = fs::canonicalize(binary).unwrap();
        assert!(
            Command::new(&binary)
                .arg("version")
                .status()
                .unwrap()
                .success()
        );
        let temp = Scratch::new("seaweedfs");
        let mut cmd = Command::new(binary);
        let mut ports = Vec::new();
        cmd.current_dir(temp.path())
            .envs(keys.iter().copied())
            .args([
                "mini",
                "-dir=.",
                "-ip=127.0.0.1",
                "-ip.bind=127.0.0.1",
                "-admin.port.legacy=0",
                "-s3.port.iceberg=0",
                "-s3.port.lance=0",
                "-webdav.port=0",
            ]);
        for name in ["s3", "filer", "master", "volume", "admin"] {
            for suffix in ["", ".grpc"] {
                let socket = TcpListener::bind(("127.0.0.1", 0)).unwrap();
                cmd.arg(format!(
                    "-{name}.port{suffix}={}",
                    socket.local_addr().unwrap().port()
                ));
                ports.push(socket);
            }
        }
        let port = ports[0].local_addr().unwrap().port();
        drop(ports);
        let _child = Native(cmd.spawn().unwrap());
        test(port);
    } else {
        let server = Service::with_env_args(IMAGE, &[8333], keys, &["mini", "-dir=/data"]);
        test(server.address(8333).port());
    }
}
pub(super) fn s3(suite: &Binaries) {
    let mut key = [0; 32];
    getrandom::fill(&mut key).unwrap();
    let access = hex::encode(&key[..12]);
    let secret = hex::encode(&key[12..]);
    serve(
        &[
            ("AWS_ACCESS_KEY_ID", &access),
            ("AWS_SECRET_ACCESS_KEY", &secret),
        ],
        |port| {
            let url = format!("http://127.0.0.1:{port}");
            let limit = Instant::now() + Duration::from_secs(30);
            loop {
                let probe = Command::new("curl")
                    .args([
                        "-qs",
                        "--noproxy",
                        "*",
                        "--max-time",
                        "2",
                        "-o",
                        "/dev/null",
                        "-w",
                        "%{http_code}",
                        &url,
                    ])
                    .output()
                    .unwrap();
                if probe.status.success() && probe.stdout == b"403" {
                    break;
                }
                assert!(Instant::now() < limit, "SeaweedFS 未就绪");
                thread::sleep(Duration::from_millis(200));
            }
            let tmp = Scratch::new("bucket");
            let content = tmp.path().join("body");
            for (query, body) in [
                ("", ""),
                (
                    "?ownershipControls",
                    r#"<OwnershipControls xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><Rule><ObjectOwnership>ObjectWriter</ObjectOwnership></Rule></OwnershipControls>"#,
                ),
            ] {
                fs::write(&content, body).unwrap();
                let mut child = Command::new("curl")
                    .args([
                        "-qsS",
                        "--noproxy",
                        "*",
                        "--max-time",
                        "10",
                        "--request",
                        "PUT",
                        "--write-out",
                        "\n%{http_code}",
                        "--config",
                        "-",
                        "--header",
                        &format!(
                            "x-amz-content-sha256: {}",
                            hex::encode(Sha256::digest(body.as_bytes()))
                        ),
                        "--data-binary",
                        &format!("@{}", content.display()),
                        &format!("{url}/webhook-attachments{query}"),
                    ])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()
                    .unwrap();
                writeln!(
                    child.stdin.take().unwrap(),
                    "user = \"{access}:{secret}\"\naws-sigv4 = \"aws:amz:us-east-1:s3\""
                )
                .unwrap();
                let out = child.wait_with_output().unwrap();
                assert!(
                    out.status.success() && out.stdout.ends_with(b"\n200"),
                    "桶配置失败 {query}"
                );
            }
            let mut cmd = suite.test("filesystem_s3");
            for prefix in ["TEST_S3", "TEST_S3_ACL", "TEST_S3_NO_ACL"] {
                cmd.env(format!("{prefix}_ENDPOINT"), &url)
                    .env(format!("{prefix}_ACCESS_KEY"), &access)
                    .env(format!("{prefix}_SECRET_KEY"), &secret);
            }
            check(&mut cmd, 240, 8);
        },
    );
}
