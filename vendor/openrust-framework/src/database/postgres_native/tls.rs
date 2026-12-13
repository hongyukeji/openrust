use std::{path::Path, sync::Arc};

use rustls::{
    ClientConfig, DigitallySignedStruct, Error, RootCertStore, SignatureScheme,
    client::{
        WebPkiServerVerifier,
        danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    },
    crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature},
    pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime, pem::PemObject as _},
};
use sqlx::postgres::PgSslMode;
use tokio_postgres::config::SslMode;
use tokio_postgres_rustls::MakeRustlsConnect;

use crate::database::{DatabaseError, DatabaseResult};

#[derive(Clone)]
pub(in crate::database) enum Tls {
    Disabled,
    Enabled(MakeRustlsConnect),
    Allow(MakeRustlsConnect),
}

impl Tls {
    pub(in crate::database) fn new(
        mode: PgSslMode,
        ca: Option<&Path>,
        identity: Option<(&Path, &Path)>,
    ) -> DatabaseResult<(SslMode, Self)> {
        if matches!(mode, PgSslMode::Disable) {
            return Ok((SslMode::Disable, Self::Disabled));
        }
        let provider = CryptoProvider::get_default()
            .cloned()
            .unwrap_or_else(|| Arc::new(rustls::crypto::aws_lc_rs::default_provider()));
        let builder = ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .map_err(tls_setup_error)?;
        let builder = match mode {
            PgSslMode::VerifyFull => builder.with_root_certificates(roots(ca)?),
            PgSslMode::VerifyCa | PgSslMode::Require
                if ca.is_some() || matches!(mode, PgSslMode::VerifyCa) =>
            {
                let verifier =
                    WebPkiServerVerifier::builder_with_provider(Arc::new(roots(ca)?), provider)
                        .build()
                        .map_err(tls_setup_error)?;
                builder
                    .dangerous()
                    .with_custom_certificate_verifier(Arc::new(VerifyCa(verifier)))
            }
            _ => builder
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(VerifySignature(provider))),
        };
        let client = match identity {
            Some((cert, key)) => {
                let chain = CertificateDer::pem_file_iter(cert)
                    .and_then(Iterator::collect::<Result<Vec<_>, _>>)
                    .map_err(tls_setup_error)?;
                let key = PrivateKeyDer::from_pem_file(key).map_err(tls_setup_error)?;
                builder
                    .with_client_auth_cert(chain, key)
                    .map_err(tls_setup_error)?
            }
            None => builder.with_no_client_auth(),
        };
        let connector = MakeRustlsConnect::new(client);
        Ok(match mode {
            PgSslMode::Allow => (SslMode::Require, Self::Allow(connector)),
            PgSslMode::Prefer => (SslMode::Prefer, Self::Enabled(connector)),
            _ => (SslMode::Require, Self::Enabled(connector)),
        })
    }
}

fn tls_setup_error(error: impl std::error::Error + Send + Sync + 'static) -> DatabaseError {
    DatabaseError::driver("configure PostgreSQL TLS")(sqlx::Error::Configuration(Box::new(error)))
}

fn roots(ca: Option<&Path>) -> DatabaseResult<RootCertStore> {
    let mut store = RootCertStore::empty();
    if let Some(ca) = ca {
        let certs = CertificateDer::pem_file_iter(ca)
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .map_err(tls_setup_error)?;
        if certs.is_empty() {
            return Err(DatabaseError::InvalidConfiguration("sslrootcert"));
        }
        for cert in certs {
            store.add(cert).map_err(tls_setup_error)?;
        }
    } else {
        store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        store.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    }
    Ok(store)
}

/// `prefer` 和不带 CA 的 `require` 验证握手签名，沿用 PostgreSQL 的信任策略。
#[derive(Debug)]
struct VerifySignature(Arc<CryptoProvider>);

impl ServerCertVerifier for VerifySignature {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(
            message,
            cert,
            signature,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(
            message,
            cert,
            signature,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

#[derive(Debug)]
struct VerifyCa(Arc<WebPkiServerVerifier>);

impl ServerCertVerifier for VerifyCa {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        match self
            .0
            .verify_server_cert(end_entity, intermediates, name, ocsp, now)
        {
            Err(Error::InvalidCertificate(
                rustls::CertificateError::NotValidForName
                | rustls::CertificateError::NotValidForNameContext { .. },
            )) => Ok(ServerCertVerified::assertion()),
            result => result,
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.0.verify_tls12_signature(message, cert, signature)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.0.verify_tls13_signature(message, cert, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.supported_verify_schemes()
    }
}
