use super::{App, MODULES, host::VITE, http};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    net::{TcpListener, TcpStream},
    process::Command,
    thread,
    time::{Duration, Instant},
};

impl App<'_> {
    pub(super) fn http(&self, compiled: bool) {
        let mut cmd = Command::new(&self.binary);
        self.configure(&mut cmd);
        cmd.env("APP_DISABLED_RUNNERS", "queue,schedule,grpc,reverb")
            .env("APP_PUBLIC_PATH", self.work.join("public"))
            .env("INERTIA_HOME", "true");
        let address = (self.feature == "grpc").then(|| {
            let addr = TcpListener::bind(("127.0.0.1", 0))
                .unwrap()
                .local_addr()
                .unwrap();
            cmd.env("GRPC_HOST", "127.0.0.1")
                .env("GRPC_PORT", addr.port().to_string())
                .env("APP_DISABLED_RUNNERS", "queue,schedule,reverb");
            addr
        });
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut server = http::Server::launch(&mut cmd);
        loop {
            match http::request(
                server.address,
                "GET",
                "/up",
                "*/*",
                [],
                "",
                Duration::from_secs(1),
            ) {
                Ok(response) if response.status() == 200 => break,
                response => assert!(
                    server.child.try_wait().unwrap().is_none() && Instant::now() < deadline,
                    "{} /up 未就绪，{:?}",
                    self.feature,
                    response.map(|reply| reply.status())
                ),
            }
            thread::sleep(Duration::from_millis(100));
        }
        if let Some(addr) = address {
            if compiled {
                while TcpStream::connect_timeout(&addr, Duration::from_secs(1)).is_err() {
                    assert!(
                        server.child.try_wait().unwrap().is_none() && Instant::now() < deadline
                    );
                    thread::sleep(Duration::from_millis(100));
                }
            } else {
                assert!(TcpStream::connect(addr).is_err());
            }
        }
        let get = |path: &str, accept: &str| server.send("GET", path, accept, None);
        if self.module() {
            for (module, resource) in MODULES {
                let route = format!("/api/admin/v1/{resource}");
                assert_eq!(
                    get(&route, "application/json").status(),
                    if compiled && module == self.feature {
                        401
                    } else {
                        404
                    },
                    "{resource}"
                );
            }
        }
        if matches!(self.feature, "admin-api" | "admin") {
            let ui = compiled && self.feature == "admin";
            let page = get("/admin/roles", "*/*");
            assert_eq!(page.status(), if ui { 200 } else { 404 });
            if ui {
                assert!(page.header("Cache-Control").unwrap().contains("no-store"));
            }
            for route in ["/vendor/admin/admin.js", "/vendor/admin/app.css"] {
                let asset = get(route, "*/*");
                assert_eq!(asset.status(), if ui { 200 } else { 404 });
                if !ui {
                    continue;
                }
                assert!(!asset.body.is_empty());
                let version = &hex::encode(Sha256::digest(asset.body.as_bytes()))[..16];
                let url = format!("{route}?id={version}");
                assert!(page.body.contains(&url));
                assert_eq!(asset.header("ETag").unwrap(), format!("\"{version}\""));
                let fresh = get(&url, "*/*");
                assert_eq!(fresh.status(), 200);
                assert!(fresh.header("Cache-Control").unwrap().contains("immutable"));
                assert_eq!(fresh.body, asset.body);
                let stale = get(&format!("{route}?id=old"), "*/*");
                assert_eq!(stale.status(), 200);
                assert_eq!(stale.header("Cache-Control"), Some("no-cache"));
                assert_eq!(stale.body, asset.body);
            }
            let session = get("/api/admin/v1/session", "*/*");
            assert_eq!(session.status(), if compiled { 200 } else { 404 });
            if compiled {
                let json: Value = serde_json::from_str(&session.body).unwrap();
                assert!(!json["data"]["csrf_token"].as_str().unwrap().is_empty());
            }
        }
        if self.feature == "inertia" {
            let version = hex::encode(md5::Md5::digest(VITE));
            let response = server.send_headers(
                "GET",
                "/",
                "*/*",
                [
                    ("X-Inertia", "true"),
                    ("X-Inertia-Version", version.as_str()),
                ],
            );
            assert_eq!(response.status(), 200);
            if compiled {
                assert_eq!(response.header("X-Inertia"), Some("true"));
                assert_eq!(
                    serde_json::from_str::<Value>(&response.body).unwrap()["component"],
                    "Welcome"
                );
            } else {
                assert!(response.header("X-Inertia").is_none());
                assert!(
                    response
                        .header("Content-Type")
                        .unwrap()
                        .contains("text/html")
                );
            }
        }
        #[cfg(unix)]
        {
            use rustix::process::{Pid, Signal, kill_process};
            kill_process(Pid::from_child(&server.child), Signal::TERM).unwrap();
        }
        #[cfg(windows)]
        server.child.kill().unwrap();
        let end = Instant::now() + Duration::from_secs(15);
        while server.child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(30));
        }
    }
}
