//! 临时私有 S3 桶。容器和本机二进制复用同一组签名与访问控制检查。
use crate::service::Service;
use acceptance::Scratch;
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
pub fn isolated(test: impl FnOnce(&Bucket)) {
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
            let bucket = Bucket {
                access: access.clone(),
                secret: secret.clone(),
                endpoint: url,
                name: "webhook-attachments".into(),
            };
            bucket.put("", b"");
            bucket.put("?ownershipControls",br#"<OwnershipControls xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><Rule><ObjectOwnership>ObjectWriter</ObjectOwnership></Rule></OwnershipControls>"#);
            test(&bucket)
        },
    )
}

pub struct Bucket {
    pub endpoint: String,
    pub name: String,
    pub access: String,
    pub secret: String,
}
impl Bucket {
    pub fn configure(&self, cmd: &mut Command) {
        cmd.env("AWS_ACCESS_KEY_ID", &self.access)
            .env("AWS_SECRET_ACCESS_KEY", &self.secret)
            .env("AWS_SESSION_TOKEN", "")
            .env("AWS_BUCKET", &self.name)
            .env("AWS_ENDPOINT", &self.endpoint)
            .env("AWS_DEFAULT_REGION", "us-east-1")
            .env("AWS_USE_PATH_STYLE_ENDPOINT", "true")
            .env("FIXTURE_ATTACHMENT_DISK", "s3");
    }
    pub fn put(&self, path: &str, body: &[u8]) {
        self.request(path, Some(body), true, 200);
    }
    pub fn request(&self, path: &str, body: Option<&[u8]>, signed: bool, status: u16) -> Vec<u8> {
        let tmp = Scratch::new("bucket");
        let mut command = Command::new("curl");
        command.args([
            "-qsS",
            "--noproxy",
            "*",
            "--max-time",
            "10",
            "--write-out",
            "\n%{http_code}",
            "--config",
            "-",
        ]);
        if let Some(data) = body {
            let content = tmp.path().join("body");
            fs::write(&content, data).unwrap();
            command.args([
                "--request",
                "PUT",
                "--header",
                &format!(
                    "x-amz-content-sha256: {}",
                    hex::encode(Sha256::digest(data))
                ),
                "--data-binary",
                &format!("@{}", content.display()),
            ]);
        }
        let mut child = command
            .arg(format!("{}/{}{path}", self.endpoint, self.name))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        if signed {
            writeln!(
                input,
                "user = \"{}:{}\"\naws-sigv4 = \"aws:amz:us-east-1:s3\"",
                self.access, self.secret
            )
            .unwrap();
        }
        drop(input);
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        let mut data = out.stdout;
        assert!(
            data.ends_with(format!("\n{status}").as_bytes()),
            "S3 响应状态与预期 {status} 不一致"
        );
        data.truncate(data.len() - 4);
        data
    }
}
