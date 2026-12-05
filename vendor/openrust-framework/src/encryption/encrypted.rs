use std::{
    collections::{BTreeMap, HashMap},
    fmt,
    hash::Hash,
    ops::Deref,
    sync::Arc,
};

use serde::{Serialize, de::DeserializeOwned};
use zeroize::Zeroizing;

use crate::{
    contracts::{
        container::{BindingResolutionError, Container as _},
        encryption::Encrypter,
    },
    database::{
        Connection, DatabaseError, DatabaseResult, QueryDecode, QueryParameter, QueryValue, Value,
    },
};

use super::{DecryptException, EncryptException};

/// 由应用密钥保护的列值。使用解引用显式取得明文。
#[derive(Clone)]
pub struct Encrypted<T> {
    value: T,
    payload: String,
    previous_key: bool,
}

impl<T> Encrypted<T> {
    #[must_use]
    pub fn into_inner(self) -> T {
        self.value
    }

    /// 指明当前值是否由配置的旧密钥解密。
    #[must_use]
    pub const fn uses_previous_key(&self) -> bool {
        self.previous_key
    }
}

impl<T: Encryptable> Encrypted<T> {
    pub(crate) fn decode_on(
        payload: String,
        connection: Option<&Connection>,
    ) -> DatabaseResult<Self> {
        let encrypter = encrypter_for(connection).map_err(decryption_unavailable)?;
        let (raw, previous_key) = decode_payload_with(encrypter.as_ref(), &payload, T::__TEXT)?;
        let value = T::__from_value(raw)?;
        Ok(Self {
            value,
            payload,
            previous_key,
        })
    }
}

impl<T> Deref for Encrypted<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.value
    }
}

impl AsRef<str> for Encrypted<String> {
    fn as_ref(&self) -> &str {
        &self.value
    }
}

impl<T> fmt::Debug for Encrypted<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Encrypted([redacted])")
    }
}

impl<T: PartialEq> PartialEq for Encrypted<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T: Eq> Eq for Encrypted<T> {}

impl<T: Encryptable> QueryDecode for Encrypted<T> {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        let text = String::decode_query_value(value)?;
        Self::decode_on(text, None)
    }
}

impl<T> QueryParameter for Encrypted<T> {
    fn query_value(&self) -> QueryValue<'_> {
        QueryValue::Text(Some(&self.payload))
    }

    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Text(None)
    }
}

/// 可存入类型化加密列的明文类型。
pub trait Encryptable: Sized + Send + Sync + 'static {
    #[doc(hidden)]
    const __TEXT: bool = false;

    #[doc(hidden)]
    fn __to_value(&self) -> DatabaseResult<Value>;

    #[doc(hidden)]
    fn __from_value(value: Value) -> DatabaseResult<Self>;
}

impl Encryptable for String {
    const __TEXT: bool = true;

    fn __to_value(&self) -> DatabaseResult<Value> {
        Ok(Value::Text(self.clone()))
    }

    fn __from_value(value: Value) -> DatabaseResult<Self> {
        match value {
            Value::Text(text) => Ok(text),
            _ => Err(DatabaseError::InvalidQuery("加密列需要文本")),
        }
    }
}

#[doc(hidden)]
pub fn __encrypted_json_value(value: &impl Serialize) -> DatabaseResult<Value> {
    serde_json::to_value(value)
        .map(Value::Json)
        .map_err(|_| DatabaseError::InvalidQuery("加密列的 JSON 编码失败"))
}

#[doc(hidden)]
pub fn __encrypted_json_from_value<T: DeserializeOwned>(value: Value) -> DatabaseResult<T> {
    let Value::Json(json) = value else {
        return Err(DatabaseError::InvalidQuery("加密列需要 JSON 值"));
    };
    serde_json::from_value(json)
        .map_err(|_| DatabaseError::InvalidQuery("加密列的 JSON 与声明类型不符"))
}

macro_rules! encrypted_json_types {
    ($([$($bounds:tt)*] $ty:ty;)*) => {$(
        impl<$($bounds)*> Encryptable for $ty {
            fn __to_value(&self) -> DatabaseResult<Value> {
                __encrypted_json_value(self)
            }

            fn __from_value(value: Value) -> DatabaseResult<Self> {
                __encrypted_json_from_value(value)
            }
        }
    )*};
}

encrypted_json_types! {
    [T: Serialize + DeserializeOwned + Send + Sync + 'static] Vec<T>;
    [K: Serialize + DeserializeOwned + Eq + Hash + Send + Sync + 'static,
     V: Serialize + DeserializeOwned + Send + Sync + 'static] HashMap<K, V>;
    [K: Serialize + DeserializeOwned + Ord + Send + Sync + 'static,
     V: Serialize + DeserializeOwned + Send + Sync + 'static] BTreeMap<K, V>;
    [] serde_json::Value;
}

pub(crate) fn encrypter_for(
    connection: Option<&Connection>,
) -> Result<Arc<dyn Encrypter>, BindingResolutionError> {
    Connection::model_container(connection)
        .ok_or_else(|| BindingResolutionError::NotBound {
            service: "encrypter".into(),
        })?
        .make::<dyn Encrypter>()
}

fn decryption_unavailable(error: BindingResolutionError) -> DatabaseError {
    DatabaseError::AttributeDecryption(DecryptException::Unavailable(error))
}

pub(crate) fn decode_payload_with(
    encrypter: &dyn Encrypter,
    payload: &str,
    text: bool,
) -> DatabaseResult<(Value, bool)> {
    let (bytes, previous) = encrypter
        .decrypt_string_with_key_status(payload)
        .map_err(DatabaseError::AttributeDecryption)?;
    let bytes = Zeroizing::new(bytes);
    let value = if text {
        Value::Text(
            std::str::from_utf8(&bytes)
                .map_err(|_| DatabaseError::InvalidQuery("加密列明文不是 UTF-8"))?
                .to_owned(),
        )
    } else {
        Value::Json(
            serde_json::from_slice(&bytes)
                .map_err(|_| DatabaseError::InvalidQuery("加密列明文不是有效 JSON"))?,
        )
    };
    Ok((value, previous))
}

pub(crate) fn encrypt_model_value(
    encrypter: &dyn Encrypter,
    value: Value,
) -> DatabaseResult<Value> {
    let bytes = Zeroizing::new(match value {
        Value::Text(text) => text.into_bytes(),
        Value::Json(json) => serde_json::to_vec(&json)
            .map_err(|_| DatabaseError::AttributeEncryption(EncryptException::Serialization))?,
        _ => return Err(DatabaseError::InvalidQuery("加密列需要文本或 JSON 值")),
    });
    encrypter
        .encrypt_string(&bytes)
        .map(Value::Text)
        .map_err(DatabaseError::AttributeEncryption)
}
