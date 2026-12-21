//! 测试进程的本地 TLS 服务端。调用方选择是否要求客户端证书。
use rustls::{
    ServerConfig,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
    server::danger::ClientCertVerifier,
};
use std::{path::Path, sync::Arc};

pub fn server(
    chain: impl AsRef<Path>,
    key: impl AsRef<Path>,
    verifier: Option<Arc<dyn ClientCertVerifier>>,
) -> Arc<ServerConfig> {
    let builder =
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap();
    let builder = match verifier {
        Some(client) => builder.with_client_cert_verifier(client),
        None => builder.with_no_client_auth(),
    };
    let certs = CertificateDer::pem_file_iter(chain)
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let key = PrivateKeyDer::from_pem_file(key).unwrap();
    Arc::new(builder.with_single_cert(certs, key).unwrap())
}
