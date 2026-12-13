//! Application encryption and key rotation.

mod encrypted;
mod encrypter;
mod encryption_service_provider;
mod facade;
mod payload;
mod request;

pub(crate) use request::RequestEncrypter;

#[doc(hidden)]
pub use encrypted::{__encrypted_json_from_value, __encrypted_json_value};
pub use encrypted::{Encryptable, Encrypted};
pub(crate) use encrypted::{decode_payload_with, encrypt_model_value, encrypter_for};
pub use encrypter::Encrypter;
pub use encryption_service_provider::EncryptionServiceProvider;
pub(crate) use encryption_service_provider::{configured_cipher, resolve as resolve_encrypter};
pub use facade::Crypt;
pub(crate) use facade::encrypter_key_error;

/// Cipher profiles supported by the application encrypter.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cipher {
    Aes128Cbc,
    Aes256Cbc,
    Aes128Gcm,
    Aes256Gcm,
}

/// 应用加密密钥或加密器配置无法使用。
#[derive(Debug)]
#[non_exhaustive]
pub enum KeyError {
    Missing,
    InvalidEncoding,
    InvalidLength {
        cipher: Cipher,
        length: usize,
    },
    /// 历史密钥在配置数组中的位置，从 1 开始。
    InvalidPreviousKey {
        cipher: Cipher,
        position: usize,
    },
    UnsupportedCipher(String),
    /// 配置值的类型不符合加密器要求。
    InvalidConfiguration(&'static str),
    Configuration(crate::config::ConfigError),
    Unavailable(crate::contracts::container::BindingResolutionError),
}

impl std::fmt::Display for KeyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing => f.write_str("应用未配置加密密钥，请运行 key:generate。"),
            Self::InvalidEncoding => f.write_str("应用加密密钥的 Base64 编码无效。"),
            Self::InvalidLength { cipher, length } => write!(
                f,
                "应用加密密钥为 {length} 字节，{cipher:?} 需要 {} 字节。",
                cipher.key_length()
            ),
            Self::InvalidPreviousKey { cipher, position } => {
                write!(f, "第 {position} 个历史密钥不是有效的 {cipher:?} 密钥。")
            }
            Self::UnsupportedCipher(_) => f.write_str("应用配置的加密算法不受支持。"),
            Self::InvalidConfiguration(key) => write!(f, "加密配置项 {key} 的类型无效。"),
            Self::Configuration(_) => f.write_str("无法读取应用加密配置。"),
            Self::Unavailable(_) => f.write_str("应用加密器不可用。"),
        }
    }
}

impl std::error::Error for KeyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Configuration(error) => Some(error),
            Self::Unavailable(error) => Some(error),
            _ => None,
        }
    }
}

/// Encryption, key configuration, or serialization failure.
#[derive(Debug)]
#[non_exhaustive]
pub enum EncryptException {
    MissingKey,
    InvalidKey,
    Unavailable(crate::contracts::container::BindingResolutionError),
    UnsupportedCipher,
    Serialization,
    EncryptionFailed,
}

/// An encrypted payload could not be authenticated or decoded.
#[derive(Debug)]
#[non_exhaustive]
pub enum DecryptException {
    InvalidPayload,
    Unavailable(crate::contracts::container::BindingResolutionError),
    AuthenticationFailed,
    Deserialization,
    KeyStatusUnavailable,
}

impl Cipher {
    pub fn key_length(self) -> usize {
        match self {
            Self::Aes128Cbc | Self::Aes128Gcm => 16,
            Self::Aes256Cbc | Self::Aes256Gcm => 32,
        }
    }
}

impl std::str::FromStr for Cipher {
    type Err = EncryptException;

    fn from_str(cipher: &str) -> Result<Self, Self::Err> {
        match cipher.to_ascii_lowercase().as_str() {
            "aes-128-cbc" => Ok(Self::Aes128Cbc),
            "aes-256-cbc" => Ok(Self::Aes256Cbc),
            "aes-128-gcm" => Ok(Self::Aes128Gcm),
            "aes-256-gcm" => Ok(Self::Aes256Gcm),
            _ => Err(EncryptException::UnsupportedCipher),
        }
    }
}

impl std::fmt::Display for EncryptException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::MissingKey => "No application encryption key has been specified.",
            Self::InvalidKey => "Incorrect application encryption key length or encoding.",
            Self::UnsupportedCipher => "Unsupported application encryption cipher.",
            Self::Unavailable(_) => "The application encrypter is unavailable.",
            Self::Serialization | Self::EncryptionFailed => "Could not encrypt the data.",
        })
    }
}

impl std::error::Error for EncryptException {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Unavailable(error) => Some(error),
            _ => None,
        }
    }
}

impl std::fmt::Display for DecryptException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidPayload => "The payload is invalid.",
            Self::AuthenticationFailed => "Could not decrypt the data.",
            Self::Deserialization => "The decrypted data is not a serialized PHP string.",
            Self::Unavailable(_) => "The application encrypter is unavailable.",
            Self::KeyStatusUnavailable => "当前加密服务无法报告命中的密钥。",
        })
    }
}

impl std::error::Error for DecryptException {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Unavailable(error) => Some(error),
            _ => None,
        }
    }
}
