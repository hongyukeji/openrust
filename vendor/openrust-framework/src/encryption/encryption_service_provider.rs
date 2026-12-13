use std::sync::Arc;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use zeroize::Zeroizing;

use crate::{
    contracts::{
        config::Repository,
        container::{BindingResolutionError, Container as _},
        foundation::Application as _,
    },
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

use super::{Cipher, EncryptException, Encrypter, KeyError};

/// Registers the application encrypter in the service container.
pub struct EncryptionServiceProvider;

impl ServiceProvider for EncryptionServiceProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let container = app.container();
            container.singleton_named("encrypter", |container| {
                let config = container.get::<dyn Repository>("config")?;
                resolve(config.as_ref()).map(Arc::new).map_err(|source| {
                    BindingResolutionError::FactoryFailed {
                        service: "encrypter",
                        source: Box::new(source),
                    }
                })
            })?;
            container.alias(
                "encrypter",
                crate::container::ServiceKey::typed::<Encrypter>(),
            )?;
            container.singleton::<dyn crate::contracts::encryption::Encrypter, _>(|container| {
                let encrypter = container.get::<Encrypter>("encrypter")?;
                Ok(encrypter)
            })?;
            Ok(())
        })
    }
}

pub(crate) fn resolve(config: &dyn Repository) -> Result<Encrypter, KeyError> {
    let cipher = read_cipher(config)?;
    let key = config.get("app.key").unwrap_or_default();
    let key = Zeroizing::new(match key {
        serde_json::Value::Null => return Err(KeyError::Missing),
        serde_json::Value::String(key) => key,
        _ => return Err(KeyError::InvalidConfiguration("app.key")),
    });
    let key = decode_key(&key, cipher)?;
    let mut keys = Zeroizing::new(Vec::<Vec<u8>>::new());
    match config.get("app.previous_keys") {
        None | Some(serde_json::Value::Null) => {}
        Some(serde_json::Value::Array(previous)) => {
            for (index, value) in previous.into_iter().enumerate() {
                let invalid = || KeyError::InvalidPreviousKey {
                    cipher,
                    position: index + 1,
                };
                let serde_json::Value::String(value) = value else {
                    return Err(invalid());
                };
                let value = Zeroizing::new(value);
                let mut key = decode_key(&value, cipher).map_err(|_| invalid())?;
                keys.push(std::mem::take(&mut *key));
            }
        }
        _ => return Err(KeyError::InvalidConfiguration("app.previous_keys")),
    }
    Ok(Encrypter::from_validated_keys(cipher, key, keys))
}

pub(crate) fn configured_cipher(config: &dyn Repository) -> Result<Cipher, EncryptException> {
    read_cipher(config).map_err(|_| EncryptException::UnsupportedCipher)
}

fn read_cipher(config: &dyn Repository) -> Result<Cipher, KeyError> {
    match config.get("app.cipher") {
        Some(serde_json::Value::String(cipher)) => cipher
            .parse()
            .map_err(|_| KeyError::UnsupportedCipher(cipher)),
        None => Ok(Cipher::Aes256Cbc),
        _ => Err(KeyError::InvalidConfiguration("app.cipher")),
    }
}

fn decode_key(encoded: &str, cipher: Cipher) -> Result<Zeroizing<Vec<u8>>, KeyError> {
    if encoded.is_empty() {
        return Err(KeyError::Missing);
    }
    let key = Zeroizing::new(match encoded.strip_prefix("base64:") {
        Some(encoded) => STANDARD
            .decode(encoded)
            .map_err(|_| KeyError::InvalidEncoding)?,
        None => encoded.as_bytes().to_vec(),
    });
    if !Encrypter::supported(&key, cipher) {
        return Err(KeyError::InvalidLength {
            cipher,
            length: key.len(),
        });
    }
    Ok(key)
}
