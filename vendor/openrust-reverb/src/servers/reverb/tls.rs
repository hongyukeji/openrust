use std::{
    io,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use axum::serve::Listener;
use serde::Deserialize;
use tokio::{
    net::{TcpListener, TcpStream},
    task::JoinSet,
};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{
        ServerConfig,
        crypto::aws_lc_rs,
        pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
    },
    server::TlsStream,
};

#[derive(Clone, Default, Deserialize)]
pub(super) struct Options {
    #[serde(default)]
    tls: Tls,
}

#[derive(Clone, Default, Deserialize)]
struct Tls {
    certificate: Option<PathBuf>,
    key: Option<PathBuf>,
}

impl Options {
    pub(super) fn acceptor(&self, base: &Path) -> io::Result<Option<TlsAcceptor>> {
        let Some(certificate) = &self.tls.certificate else {
            return Ok(None);
        };
        let certificate = base.join(certificate);
        let key = self
            .tls
            .key
            .as_ref()
            .map(|path| base.join(path))
            .unwrap_or_else(|| certificate.clone());
        let chain = CertificateDer::pem_file_iter(&certificate)
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .map_err(|error| io::Error::other(format!("读取 Reverb TLS 证书失败：{error}")))?;
        let key = PrivateKeyDer::from_pem_file(key)
            .map_err(|error| io::Error::other(format!("读取 Reverb TLS 私钥失败：{error}")))?;
        let mut config =
            ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
                .with_safe_default_protocol_versions()
                .map_err(io::Error::other)?
                .with_no_client_auth()
                .with_single_cert(chain, key)
                .map_err(|error| io::Error::other(format!("Reverb TLS 证书或私钥无效：{error}")))?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Some(TlsAcceptor::from(Arc::new(config))))
    }
}

type Connection = (TlsStream<TcpStream>, SocketAddr);

pub(super) struct TlsListener {
    listener: TcpListener,
    acceptor: TlsAcceptor,
    pending: JoinSet<Option<Connection>>,
}

impl TlsListener {
    pub(super) fn new(listener: TcpListener, acceptor: TlsAcceptor) -> Self {
        Self {
            listener,
            acceptor,
            pending: JoinSet::new(),
        }
    }
}

impl Listener for TlsListener {
    type Io = TlsStream<TcpStream>;
    type Addr = SocketAddr;

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    async fn accept(&mut self) -> Connection {
        // 慢握手不阻塞后续连接；停止监听时 JoinSet 同时取消在途握手。
        loop {
            tokio::select! {
                result = self.pending.join_next(), if !self.pending.is_empty() => {
                    if let Some(Ok(Some(connection))) = result {
                        return connection;
                    }
                }
                (stream, address) = Listener::accept(&mut self.listener), if self.pending.len() < 1024 => {
                    let _ = stream.set_nodelay(true);
                    let acceptor = self.acceptor.clone();
                    self.pending.spawn(async move {
                        let stream = tokio::time::timeout(Duration::from_secs(10), acceptor.accept(stream))
                            .await.ok()?.ok()?;
                        Some((stream, address))
                    });
                }
            }
        }
    }
}
