use std::{env, fs, path::PathBuf, sync::Arc, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    task::JoinHandle,
    time::timeout,
};
use tokio_rustls::{
    TlsAcceptor, TlsConnector,
    rustls::{
        ClientConfig, RootCertStore, ServerConfig,
        crypto::aws_lc_rs,
        pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
    },
};

pub(super) struct Proxy {
    pub port: u16,
    // Nginx 容器由外层验收按本批独立标签回收。
    listener: Option<JoinHandle<()>>,
}
impl Drop for Proxy {
    fn drop(&mut self) {
        if let Some(task) = self.listener.take() {
            task.abort()
        }
    }
}
fn file(key: &str) -> PathBuf {
    env::var_os(key).unwrap().into()
}
pub(super) async fn start(port: u16, http_port: Option<u16>) -> Proxy {
    if let Some(http) = http_port {
        return nginx(port, http).await;
    }
    let chain = CertificateDer::pem_file_iter(file("REVERB_TLS_CERT"))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let key = PrivateKeyDer::from_pem_file(file("REVERB_TLS_KEY")).unwrap();
    let config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let exposed = listener.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        let mut clients = tokio::task::JoinSet::new();
        loop {
            tokio::select! {
                incoming = listener.accept() => {
                    let (socket, _) = incoming.unwrap();
                    let tls = acceptor.clone();
                    clients.spawn(async move {
                        // 错误 CA 和错误主机名的负例会主动中断握手。
                        let Ok(Ok(mut secure)) = timeout(Duration::from_secs(10), tls.accept(socket)).await else {
                            return;
                        };
                        let mut backend = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                        let _ = tokio::io::copy_bidirectional(&mut secure, &mut backend).await;
                    });
                },
                Some(done) = clients.join_next() => done.unwrap(),
            }
        }
    });
    Proxy {
        port: exposed,
        listener: Some(task),
    }
}
async fn docker(args: &[&str]) -> String {
    let output = timeout(
        Duration::from_secs(20),
        tokio::process::Command::new("docker")
            .args(args)
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}
async fn nginx(port: u16, http: u16) -> Proxy {
    let cert = file("REVERB_TLS_CERT");
    let root = cert.parent().unwrap();
    let name = root.file_name().unwrap().to_str().unwrap();
    let template = include_str!("../../../../docker/nginx/default.conf");
    let mut conf = template
        .replace(
            "listen 80;",
            "listen 443 ssl;\n    ssl_certificate /fixture/server.pem;\n    ssl_certificate_key /fixture/server.key;",
        )
        .replace(
            "app:8000;",
            &format!("host.docker.internal:{http};\n    set $reverb_backend host.docker.internal:{port};"),
        );
    let end = conf.rfind('}').unwrap();
    let ws = conf[conf.find("    location / {").unwrap()..end]
        .replace("location / {", "location /socket/ {")
        .replace("$app_backend", "$reverb_backend");
    conf.insert_str(end, &ws);
    let config = root.join(format!("nginx-{port}.conf"));
    fs::write(&config, conf).unwrap();
    let bind = |path: &std::path::Path, container: &str| {
        format!(
            "type=bind,source={},target={container},readonly",
            path.display()
        )
    };
    let id = docker(&[
        "run",
        "--detach",
        "--rm",
        "--pull",
        "never",
        "--label",
        &format!("openrust.reverb.transport={name}"),
        "--network",
        name,
        "--publish",
        "127.0.0.1::443",
        "--mount",
        &bind(&cert, "/fixture/server.pem"),
        "--mount",
        &bind(&file("REVERB_TLS_KEY"), "/fixture/server.key"),
        "--mount",
        &bind(&config, "/etc/nginx/conf.d/default.conf"),
        &env::var("REVERB_TLS_NGINX_IMAGE").unwrap(),
    ])
    .await;
    let mapped = docker(&["port", &id, "443/tcp"]).await;
    let exposed = mapped
        .strip_prefix("127.0.0.1:")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let mut roots = RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_file(file("REVERB_TLS_CA")).unwrap())
        .unwrap();
    let client = ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let tls = TlsConnector::from(Arc::new(client));
    for _ in 0..50 {
        let ready = async {
            let socket = TcpStream::connect(("127.0.0.1", exposed)).await?;
            tls.connect("localhost".try_into().unwrap(), socket).await
        };
        if matches!(timeout(Duration::from_secs(1), ready).await, Ok(Ok(_))) {
            return Proxy {
                port: exposed,
                listener: None,
            };
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("Nginx TLS 握手失败 {}", docker(&["logs", &id]).await);
}
