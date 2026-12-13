use crate::{
    container::ServiceKey, contracts::container::BindingResolutionError, support::facades::Facade,
};

use super::{DecryptException, EncryptException, Encrypter, KeyError};

/// Resolves the encrypter bound to the current application.
pub struct Crypt;

impl Facade for Crypt {
    type Service = Encrypter;

    fn get_facade_accessor() -> ServiceKey {
        "encrypter".into()
    }
}

impl Crypt {
    pub fn encrypt(value: impl AsRef<[u8]>, serialize: bool) -> Result<String, EncryptException> {
        Self::get_facade_root()
            .map_err(encrypter_error)?
            .encrypt(value.as_ref(), serialize)
    }

    pub fn decrypt(payload: &str, unserialize: bool) -> Result<Vec<u8>, DecryptException> {
        Self::get_facade_root()
            .map_err(DecryptException::Unavailable)?
            .decrypt(payload, unserialize)
    }

    pub fn encrypt_string(value: impl AsRef<[u8]>) -> Result<String, EncryptException> {
        Self::encrypt(value, false)
    }

    pub fn decrypt_string(payload: &str) -> Result<Vec<u8>, DecryptException> {
        Self::decrypt(payload, false)
    }

    pub fn appears_encrypted(payload: &str) -> bool {
        Encrypter::appears_encrypted(payload)
    }
}

fn encrypter_error(error: BindingResolutionError) -> EncryptException {
    match encrypter_key_error(error) {
        KeyError::Missing => EncryptException::MissingKey,
        KeyError::UnsupportedCipher(_) | KeyError::InvalidConfiguration("app.cipher") => {
            EncryptException::UnsupportedCipher
        }
        KeyError::Unavailable(error) => EncryptException::Unavailable(error),
        _ => EncryptException::InvalidKey,
    }
}

pub(crate) fn encrypter_key_error(error: BindingResolutionError) -> KeyError {
    match error {
        BindingResolutionError::FactoryFailed {
            service: "encrypter",
            source,
        } => match source.downcast::<KeyError>() {
            Ok(error) => *error,
            Err(source) => KeyError::Unavailable(BindingResolutionError::FactoryFailed {
                service: "encrypter",
                source,
            }),
        },
        error => KeyError::Unavailable(error),
    }
}
