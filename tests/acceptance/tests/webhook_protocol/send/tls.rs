//! 每个案例在临时目录创建自己的测试根证书，不改系统信任配置。
use super::*;
use rustls::{
    RootCertStore, ServerConfig, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, pem::PemObject},
    server::WebPkiClientVerifier,
};
use std::{net::TcpStream, path::Path};
use transport::Proxy;

struct Certificates(PathBuf);
impl Certificates {
    fn openssl(&self, args: &[&str]) {
        let output = Command::new("openssl")
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    fn ca(&self, name: &str) {
        self.openssl(&[
            "req",
            "-x509",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:P-256",
            "-noenc",
            "-subj",
            &format!("/CN={name}"),
            "-days",
            "2",
            "-keyout",
            &format!("{name}.key"),
            "-out",
            &format!("{name}.pem"),
        ]);
    }
    fn leaf(&self, name: &str, authority: &str, serial: &str, ext: &str, expired: bool) {
        self.openssl(&[
            "req",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:P-256",
            "-noenc",
            "-subj",
            &format!("/CN={name}"),
            "-keyout",
            &format!("{name}.key"),
            "-out",
            &format!("{name}.csr"),
        ]);
        fs::write(self.0.join(format!("{name}.ext")), ext).unwrap();
        let dates: &[&str] = if expired {
            &[
                "-not_before",
                "200101000000Z",
                "-not_after",
                "200102000000Z",
            ]
        } else {
            &["-days", "2"]
        };
        self.openssl(
            &[
                &[
                    "x509",
                    "-req",
                    "-in",
                    &format!("{name}.csr"),
                    "-CA",
                    &format!("{authority}.pem"),
                    "-CAkey",
                    &format!("{authority}.key"),
                    "-set_serial",
                    serial,
                    "-extfile",
                    &format!("{name}.ext"),
                    "-out",
                    &format!("{name}.pem"),
                ][..],
                dates,
            ]
            .concat(),
        );
    }
    fn cert(&self, name: &str) -> CertificateDer<'static> {
        CertificateDer::from_pem_file(self.0.join(format!("{name}.pem"))).unwrap()
    }
    fn config(&self, name: &str, client: bool) -> Arc<ServerConfig> {
        let verifier = if client || name == "proxy" {
            let mut store = RootCertStore::empty();
            store.add(self.cert("ca")).unwrap();
            let verifier = WebPkiClientVerifier::builder_with_provider(
                Arc::new(store),
                Arc::new(rustls::crypto::ring::default_provider()),
            );
            let verifier = if name == "proxy" {
                verifier.allow_unauthenticated()
            } else {
                verifier
            };
            Some(verifier.build().unwrap())
        } else {
            None
        };
        acceptance::tls::server(
            self.0.join(format!("{name}.pem")),
            self.0.join(format!("{name}.key")),
            verifier,
        )
    }
    fn new(path: &Path, profile: &str, ip: &str, proxy_tls: bool) -> Self {
        fs::create_dir(path).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let ca = Self(path.into());
        ca.ca("ca");
        ca.ca("other-ca");
        let san = match profile {
            "wrong-host" | "proxy-wrong-host" => "DNS:wrong-name.invalid".to_owned(),
            "proxy-ip" => format!("IP:{ip}"),
            _ => "DNS:outgoing-fixture.invalid".to_owned(),
        };
        ca.leaf(
            "server",
            "ca",
            "1",
            &format!("subjectAltName={san}\nextendedKeyUsage=serverAuth\n"),
            profile == "expired",
        );
        if matches!(profile, "mutual" | "proxy-mutual") {
            for (name, issuer, id) in [
                ("client", "ca", "2"),
                ("other-client", "other-ca", "3"),
                ("expired-client", "ca", "4"),
            ] {
                ca.leaf(
                    name,
                    issuer,
                    id,
                    "extendedKeyUsage=clientAuth\n",
                    name == "expired-client",
                );
            }
        }
        if proxy_tls {
            ca.ca("proxy-ca");
            ca.leaf(
                "proxy",
                "proxy-ca",
                "1",
                "subjectAltName=DNS:proxy-fixture.invalid\nextendedKeyUsage=serverAuth\n",
                false,
            );
        }
        ca
    }
}
#[derive(Default)]
struct Info {
    names: Mutex<Vec<String>>,
    clients: Mutex<Vec<Option<Vec<u8>>>>,
}
impl Info {
    fn connect(
        &self,
        mut sock: TcpStream,
        config: Arc<ServerConfig>,
    ) -> Option<StreamOwned<ServerConnection, TcpStream>> {
        sock.set_read_timeout(Some(Duration::from_secs(6))).unwrap();
        let mut conn = ServerConnection::new(config).unwrap();
        let result = conn.complete_io(&mut sock);
        self.names
            .lock()
            .unwrap()
            .push(conn.server_name().unwrap_or_default().to_owned());
        result.ok()?;
        self.clients.lock().unwrap().push(
            conn.peer_certificates()
                .and_then(|cs| cs.first())
                .map(|cert| cert.as_ref().to_vec()),
        );
        Some(StreamOwned::new(conn, sock))
    }
}
fn cases(profile: &str, protocol: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut cases = match profile {
        "server" => vec![
            ("tls-default", "normal", "unknown"),
            ("tls-ca", "normal", "succeeded"),
            ("tls-wrong-ca", "normal", "unknown"),
            ("tls-insecure-denied", "tls-insecure", "rejected"),
            ("tls-insecure", "tls-insecure", "succeeded"),
            ("tls-verified-again", "tls-verified-again", "unknown"),
            ("redirect", "normal", "http_failure"),
        ],
        "mutual" => vec![
            ("tls-no-client", "normal", "unknown"),
            ("tls-client", "normal", "succeeded"),
            ("tls-client-wrong", "normal", "unknown"),
            ("tls-client-expired", "normal", "unknown"),
            ("tls-client-mismatched", "normal", "rejected"),
            ("tls-client-unverified", "tls-insecure", "rejected"),
        ],
        "proxy" => vec![
            ("proxy-missing", "proxy", "rejected"),
            ("proxy-wrong-name", "proxy", "rejected"),
            ("proxy-wrong-password", "proxy", "unknown"),
            ("proxy-good", "proxy", "succeeded"),
            ("redirect", "proxy", "http_failure"),
            ("proxy-direct", "normal", "succeeded"),
            ("proxy-map-https", "proxy-map", "succeeded"),
            ("proxy-map-configured", "proxy-map-config", "succeeded"),
            ("proxy-map-bypass", "proxy-map-excluded", "succeeded"),
            (
                "proxy-map-missing-scheme",
                "proxy-map-missing-https",
                "succeeded",
            ),
            (
                "proxy-map-not-authorized",
                "proxy-map-unregistered",
                "rejected",
            ),
        ],
        "proxy-ip" => vec![
            ("proxy-good", "proxy", "succeeded"),
            (
                "proxy-map-ip-literal",
                "proxy-map-ip-exclusion",
                "succeeded",
            ),
            ("tls-wrong-ca", "proxy", "unknown"),
        ],
        "proxy-clear" => vec![
            ("proxy-missing", "proxy", "rejected"),
            ("proxy-wrong-name", "proxy", "rejected"),
            ("proxy-wrong-password", "proxy", "unknown"),
            ("proxy-good", "proxy", "succeeded"),
            ("proxy-map-http", "proxy-map-http", "succeeded"),
            ("redirect", "proxy", "http_failure"),
            ("proxy-direct", "normal", "succeeded"),
        ],
        "proxy-mutual" => vec![
            ("tls-client", "proxy", "succeeded"),
            ("tls-no-client", "proxy", "unknown"),
        ],
        "proxy-wrong-host" => vec![("tls-ca", "proxy", "unknown")],
        "wrong-host" => vec![("tls-ca", "normal", "unknown")],
        "expired" => vec![("tls-ca", "normal", "unknown")],
        _ => panic!("未知 TLS 配置"),
    };
    match (profile, protocol) {
        ("proxy-clear", "socks5") => {
            cases = vec![
                ("proxy-good", "proxy", "rejected"),
                ("proxy-direct", "normal", "succeeded"),
            ]
        }
        ("proxy" | "proxy-clear", "connect-tls") => {
            cases.extend([
                ("proxy-tls-wrong-ca", "proxy", "unknown"),
                ("proxy-tls-wrong-host", "proxy", "unknown"),
            ]);
            if profile == "proxy" {
                cases.push(("tls-wrong-ca", "proxy", "unknown"))
            }
        }
        _ => {}
    }
    cases
}
impl Site {
    fn transport(&self, profile: &str, protocol: &str, proxy: Option<SocketAddr>) {
        for (key, mode, outcome) in cases(profile, protocol) {
            let id = self.submit(key, mode, BODY, 202);
            self.enqueue(&id);
            let payload = self.sql("SELECT payload FROM jobs WHERE queue='webhook-outgoing'");
            assert!(payload.contains(&id));
            assert!(
                ![
                    "PRIVATE KEY",
                    "BEGIN CERTIFICATE",
                    "fixture-user",
                    "local p@ss"
                ]
                .iter()
                .any(|s| payload.contains(s))
            );
            self.work();
            let status = match outcome {
                "succeeded" => 204,
                "http_failure" => 302,
                _ => 0,
            };
            assert_eq!(
                self.attempts(&id),
                format!("1\t{outcome}\t{status}"),
                "{key} {}",
                self.state(&id)
            );
            assert_eq!(
                self.sql("SELECT COUNT(*) FROM jobs WHERE queue='webhook-outgoing'"),
                "0",
                "{key}"
            );
            let snapshot = self.sql(&format!(
                "SELECT snapshot FROM webhook_deliveries WHERE id='{id}'"
            ));
            assert!(
                !snapshot.contains("PRIVATE KEY") && !snapshot.contains("FIXTURE_SEND_TLS_DIR")
            );
            let v = json(&snapshot);
            if matches!(
                mode,
                "proxy"
                    | "proxy-map"
                    | "proxy-map-config"
                    | "proxy-map-unregistered"
                    | "proxy-map-http"
            ) {
                assert_eq!(
                    v["proxy"],
                    if mode == "proxy-map-unregistered" {
                        "fixture-missing"
                    } else {
                        "fixture-egress"
                    }
                );
                assert!(!payload.contains("unused-egress") && !snapshot.contains("unused-egress"));
                assert!(
                    !snapshot.contains("fixture-user")
                        && !snapshot.contains("local p@ss")
                        && !snapshot.contains(&proxy.unwrap().to_string())
                );
            } else {
                assert!(v.get("proxy").is_none())
            }
            if mode == "tls-insecure" {
                assert_eq!(v["unverified_tls"], true)
            } else {
                assert!(v.get("unverified_tls").is_none())
            }
            if status > 0 {
                self.captured(key, 1, &[])
            } else {
                assert_eq!(self.receiver.count(key), 0, "{key}")
            }
        }
        self.receiver.clean();
    }
}

pub(super) fn exercise(driver: &'static str, profile: &str, protocol: &str, ipv6: bool) {
    let mut app = App::new("webhook-tls", Some(driver));
    let dir = app.root.path().join("tls");
    let proxy_tls = protocol == "connect-tls";
    let clear = profile == "proxy-clear";
    let mutual = matches!(profile, "mutual" | "proxy-mutual");
    let ip = if ipv6 { "::1" } else { "127.0.0.1" };
    let ca = Certificates::new(&dir, profile, ip, proxy_tls);
    let info = Arc::new(Info::default());
    let proxy_info = Arc::new(Info::default());
    let proxy = Arc::new(Proxy::default());
    let receiver = Arc::new(Receiver::default());
    let listener = Listener::bind(ip, {
        let info = info.clone();
        let receiver = receiver.clone();
        let config = ca.config("server", mutual);
        move |mut sock| {
            if clear {
                receiver.handle(&mut sock);
            } else if let Some(mut stream) = info.connect(sock, config.clone()) {
                receiver.handle(&mut stream);
            }
        }
    });
    let dest = listener.addr;
    let tunnel = profile.starts_with("proxy").then(|| {
        let info = proxy_info.clone();
        let proxy = proxy.clone();
        let config = proxy_tls.then(|| ca.config("proxy", false));
        let socks = protocol == "socks5";
        Listener::bind(ip, move |mut sock| {
            let poll = Some(Duration::from_millis(12));
            if let Some(config) = &config {
                if let Some(mut stream) = info.connect(sock, config.clone()) {
                    stream.sock.set_read_timeout(poll).unwrap();
                    proxy.handle(&mut stream, dest, false);
                }
            } else {
                sock.set_read_timeout(poll).unwrap();
                proxy.handle(&mut sock, dest, socks);
            }
        })
    });
    let address = tunnel.as_ref().map(|p| p.addr);
    app.vars.extend([
        ("FIXTURE_SEND_TLS_DIR", dir.display().to_string()),
        ("FIXTURE_SEND_TLS", profile.to_owned()),
    ]);
    if let Some(addr) = address {
        app.vars.extend([
            ("FIXTURE_SEND_PROXY_ADDRESS", addr.to_string()),
            ("FIXTURE_SEND_PROXY_PROTOCOL", protocol.to_owned()),
        ])
    }
    let netloc = if profile == "proxy-ip" {
        dest.to_string()
    } else {
        format!("outgoing-fixture.invalid:{}", dest.port())
    };
    let site = Site::prepare(
        app,
        driver,
        receiver,
        dest,
        netloc,
        if clear { "http" } else { "https" },
    );
    site.run(|s| s.transport(profile, protocol, address));
    drop(tunnel);
    drop(listener);
    let names = info.names.lock().unwrap();
    let clients = info.clients.lock().unwrap();
    if mutual {
        assert_eq!(
            clients.as_slice(),
            [Some(ca.cert("client").as_ref().to_vec())]
        );
        assert_eq!(site.receiver.count("tls-client"), 1);
    }
    if clear {
        assert!(names.is_empty() && clients.is_empty())
    } else {
        let expected = if profile == "proxy-ip" {
            ""
        } else {
            "outgoing-fixture.invalid"
        };
        assert!(
            !names.is_empty() && names.iter().all(|s| s == expected),
            "{names:?}"
        );
    }
    if profile.starts_with("proxy") {
        let untrusted = clear && protocol == "socks5";
        let n = match profile {
            "proxy" => 4 + usize::from(proxy_tls),
            "proxy-ip" | "proxy-mutual" => 2,
            "proxy-clear" if untrusted => 0,
            "proxy-clear" => 3,
            _ => 1,
        };
        assert_eq!(*proxy.targets.lock().unwrap(), vec![dest; n]);
        let rejected = usize::from(matches!(profile, "proxy" | "proxy-clear") && !untrusted);
        assert_eq!(
            proxy.rejected.load(std::sync::atomic::Ordering::SeqCst),
            rejected
        );
        if proxy_tls {
            let mut expected = vec!["proxy-fixture.invalid"; n + rejected];
            if matches!(profile, "proxy" | "proxy-clear") {
                expected.extend(["proxy-fixture.invalid", "wrong-proxy.invalid"]);
            }
            expected.sort_unstable();
            let mut actual = proxy_info.names.lock().unwrap().clone();
            actual.sort_unstable();
            assert_eq!(actual, expected);
            assert_eq!(
                *proxy_info.clients.lock().unwrap(),
                vec![None; n + rejected]
            );
        }
    }
    eprintln!("{driver} {profile} {protocol} {ip} 已验证");
}
