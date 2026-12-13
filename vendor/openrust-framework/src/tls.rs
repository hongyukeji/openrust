use rustls::crypto::CryptoProvider;

pub(crate) fn install_crypto_provider() {
    // 应用可在首次使用 TLS 前设置进程级提供方。
    if CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    }
}
