//! 直连隔离应用或通过独占的 Nginx 进程验证 HTTPS、SNI、私有 CA 和原始重复头。
use super::*;
use std::{
    io::Write,
    process::{Child, Stdio},
    thread,
    time::Instant,
};
pub(super) const HOST: &str = "callback.example.test";
pub(super) struct Ingress {
    addr: SocketAddr,
    tls: Option<Proxy>,
}
struct Proxy {
    nginx: Child,
    port: u16,
    ca: PathBuf,
}
impl Drop for Proxy {
    fn drop(&mut self) {
        let _ = self.nginx.kill();
        let _ = self.nginx.wait();
    }
}
impl Proxy {
    fn curl(&self, path: &str, trust: bool) -> Command {
        let mut c = Command::new("curl");
        c.args([
            "-q",
            "--silent",
            "--show-error",
            "--http1.1",
            "--max-time",
            "12",
            "--noproxy",
            "*",
            "--connect-to",
            &format!("{HOST}:443:127.0.0.1:{}", self.port),
        ]);
        if trust {
            c.arg("--cacert").arg(&self.ca);
        }
        c.arg(format!("https://{HOST}{path}"));
        c
    }
    fn start(app: &App<'_>, binary: PathBuf) -> Self {
        let certs = PathBuf::from(env::var_os("TEST_MODERATION_CALLBACK_CERTS").unwrap())
            .canonicalize()
            .unwrap();
        let port = TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let prefix = app.root.join("callback-nginx");
        fs::create_dir_all(prefix.join("logs")).unwrap();
        let conf = prefix.join("nginx.conf");
        let key = certs.join("server.key");
        let cert = certs.join("server.pem");
        fs::write(
            &conf,
            format!(
                r#"
error_log stderr crit;
events {{}}
http {{
 access_log off;
 server {{
  listen 127.0.0.1:{port} ssl;
  server_name {HOST};
  ssl_protocols TLSv1.2 TLSv1.3;
  ssl_certificate "{}";
  ssl_certificate_key "{}";
  location / {{
   proxy_pass http://{};
   proxy_set_header Host $http_host;
   proxy_set_header X-Forwarded-Proto $scheme;
  }}
 }}
}}
"#,
                cert.display(),
                key.display(),
                app.addr
            ),
        )
        .unwrap();
        let log = fs::File::create_new(prefix.join("nginx.log")).unwrap();
        let nginx = Command::new(binary.canonicalize().unwrap())
            .arg("-p")
            .arg(&prefix)
            .arg("-c")
            .arg(&conf)
            .args(["-g", "daemon off; master_process off;"])
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        let mut proxy = Self {
            nginx,
            port,
            ca: certs.join("ca.pem"),
        };
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            assert!(proxy.nginx.try_wait().unwrap().is_none(), "Nginx 提前退出");
            let check = proxy.curl("/", true).arg("--head").output().unwrap();
            if check.status.success() {
                break;
            }
            assert!(
                check.status.code() == Some(7) && Instant::now() < deadline,
                "{}",
                String::from_utf8_lossy(&check.stderr)
            );
            thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(
            proxy
                .curl("/", false)
                .arg("--head")
                .output()
                .unwrap()
                .status
                .code(),
            Some(60)
        );
        proxy
    }
}
impl Ingress {
    pub fn new(app: &App<'_>) -> Self {
        Self {
            addr: app.addr,
            tls: env::var_os("TEST_MODERATION_CALLBACK_NGINX").map(|p| Proxy::start(app, p.into())),
        }
    }
    pub fn post(&self, path: &str, headers: &[(&str, &str)], body: &[u8]) -> (u16, String) {
        let Some(proxy) = &self.tls else {
            let reply = http::request_bytes(
                self.addr,
                "POST",
                path,
                "application/json",
                headers.iter().copied(),
                body,
                Duration::from_secs(12),
            )
            .unwrap();
            return (reply.status(), reply.body);
        };
        let mut cmd = proxy.curl(path, true);
        cmd.args([
            "-H",
            "Accept: application/json",
            "--write-out",
            "\n%{http_code}",
            "--data-binary",
            "@-",
        ]);
        for (name, value) in headers {
            cmd.arg("-H").arg(if value.is_empty() {
                format!("{name};")
            } else {
                format!("{name}: {value}")
            });
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(body).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout).unwrap();
        let (data, code) = text.rsplit_once('\n').unwrap();
        (code.parse().unwrap(), data.into())
    }
}
