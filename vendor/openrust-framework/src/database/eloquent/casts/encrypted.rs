use std::any::TypeId;

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value as Json;
use zeroize::Zeroizing;

use crate::{
    contracts::{container::BindingResolutionError, encryption::Encrypter},
    database::{Connection, DatabaseError, DatabaseResult, Value},
    encryption::{
        DecryptException, EncryptException, Encryptable, Encrypted, decode_payload_with,
        encrypt_model_value, encrypter_for as encrypter,
    },
    support::Collection,
};

use super::{
    AttributeCast, BuildJsonCollection, MapJsonItem, collection_cast,
    primitive::{json_value, scalar_string},
};

/// Encrypted JSON backed by an array object.
pub struct AsEncryptedArrayObject;

impl AsEncryptedArrayObject {
    pub const fn cast() -> AttributeCast {
        AttributeCast::Encrypted(EncryptedCast::ArrayObject)
    }
}

/// Encrypted JSON backed by a collection.
pub struct AsEncryptedCollection;

impl AsEncryptedCollection {
    pub const fn cast() -> AttributeCast {
        AttributeCast::Encrypted(EncryptedCast::CollectionObject)
    }

    /// Projects each item through its application type after decryption.
    pub const fn of<T: DeserializeOwned + Serialize>() -> AttributeCast {
        Self::map(collection_cast::project_item::<T>)
    }

    pub const fn map(mapper: MapJsonItem) -> AttributeCast {
        AttributeCast::Encrypted(EncryptedCast::CollectionWith {
            factory: None,
            mapper: Some(mapper),
        })
    }

    /// Builds the decrypted collection before applying its optional mapper.
    pub const fn using(factory: BuildJsonCollection, mapper: Option<MapJsonItem>) -> AttributeCast {
        AttributeCast::Encrypted(EncryptedCast::CollectionWith {
            factory: Some(factory),
            mapper,
        })
    }
}

/// The plaintext representation of an encrypted model attribute.
#[derive(Clone, Copy)]
pub enum EncryptedCast {
    String,
    Array,
    Json,
    Object,
    Collection,
    ArrayObject,
    CollectionObject,
    CollectionWith {
        factory: Option<BuildJsonCollection>,
        mapper: Option<MapJsonItem>,
    },
    Typed(TypedEncryptedCast),
}

/// 模型的类型化加密声明，由 `Column::encrypted_cast` 构造。
#[derive(Clone, Copy)]
pub struct TypedEncryptedCast {
    plain_type: fn() -> TypeId,
    normalize: fn(Value) -> DatabaseResult<Value>,
    text: bool,
    nullable: bool,
}

impl TypedEncryptedCast {
    pub(in crate::database::eloquent) const fn new<T: Encryptable>(nullable: bool) -> Self {
        Self {
            plain_type: TypeId::of::<T>,
            normalize: |value| T::__from_value(value)?.__to_value(),
            text: T::__TEXT,
            nullable,
        }
    }

    pub(super) fn check<T: Encryptable>(self, nullable: Option<bool>) -> DatabaseResult<()> {
        if (self.plain_type)() == TypeId::of::<T>()
            && nullable.is_none_or(|nullable| self.nullable == nullable)
        {
            Ok(())
        } else {
            Err(DatabaseError::InvalidQuery("加密列声明与字段类型不符"))
        }
    }

    fn read(self, raw: &Value, connection: Option<&Connection>) -> DatabaseResult<Value> {
        if raw == &Value::Null && self.nullable {
            return Ok(Value::Null);
        }
        let encrypter = encrypter(connection).map_err(decryption_unavailable)?;
        self.decode(raw, encrypter.as_ref()).map(|(plain, _)| plain)
    }

    fn decode(self, raw: &Value, encrypter: &dyn Encrypter) -> DatabaseResult<(Value, bool)> {
        let Value::Text(payload) = raw else {
            return Err(DatabaseError::AttributeDecryption(
                DecryptException::InvalidPayload,
            ));
        };
        let (plain, previous) = decode_payload_with(encrypter, payload, self.text)?;
        Ok(((self.normalize)(plain)?, previous))
    }

    pub(super) fn write(
        self,
        value: Value,
        current: Option<&Value>,
        connection: Option<&Connection>,
    ) -> DatabaseResult<Value> {
        if value == Value::Null && self.nullable {
            return Ok(Value::Null);
        }
        let value = (self.normalize)(value)?;
        let encrypter = encrypter(connection)
            .map_err(EncryptException::Unavailable)
            .map_err(DatabaseError::AttributeEncryption)?;
        if let Some(current @ Value::Text(_)) = current {
            let (existing, previous) = self.decode(current, encrypter.as_ref())?;
            if !previous && existing == value {
                return Ok(current.clone());
            }
        }
        encrypt_model_value(encrypter.as_ref(), value)
    }
}

pub(super) fn column_error(column: &str, source: DatabaseError) -> DatabaseError {
    DatabaseError::EncryptedColumn {
        column: column.to_owned(),
        source: Box::new(source),
    }
}

pub(super) fn read_typed<T: Encryptable>(
    raw: &Value,
    connection: Option<&Connection>,
) -> DatabaseResult<Encrypted<T>> {
    let Value::Text(payload) = raw else {
        return Err(DatabaseError::AttributeDecryption(
            DecryptException::InvalidPayload,
        ));
    };
    Encrypted::<T>::decode_on(payload.clone(), connection)
}

impl EncryptedCast {
    pub(super) fn read(
        self,
        raw: &Value,
        connection: Option<&Connection>,
    ) -> DatabaseResult<Value> {
        if let Self::Typed(cast) = self {
            return cast.read(raw, connection);
        }
        if matches!(raw, Value::Null) {
            return Ok(Value::Null);
        }
        let encrypter = encrypter(connection).map_err(decryption_unavailable)?;
        let plain = decrypt(raw, encrypter.as_ref())?;
        if matches!(self, Self::String) {
            return std::str::from_utf8(&plain)
                .map(|value| Value::Text(value.to_owned()))
                .map_err(|_| DatabaseError::InvalidQuery("encrypted attribute UTF-8"));
        }
        let json = super::Json::for_model(connection)?
            .decode_bytes_lossy(&plain)?
            .unwrap_or(Json::Null);
        if let Self::CollectionWith { factory, mapper } = self {
            return collection_cast::project_collection(
                Collection::from_value(json),
                factory,
                mapper,
            )?
            .to_array()
            .map(Value::Json)
            .map_err(|_| collection_cast::invalid());
        }
        Ok(Value::Json(match (self, json) {
            (Self::ArrayObject, value) if !value.is_array() && !value.is_object() => {
                return Err(DatabaseError::InvalidQuery("encrypted array object"));
            }
            (Self::Collection | Self::CollectionObject, Json::Null) => Json::Array(Vec::new()),
            (Self::Collection | Self::CollectionObject, scalar)
                if !scalar.is_array() && !scalar.is_object() =>
            {
                Json::Array(vec![scalar])
            }
            (_, json) => json,
        }))
    }

    pub(super) fn write(
        self,
        value: Value,
        connection: Option<&Connection>,
    ) -> DatabaseResult<Value> {
        if let Self::Typed(cast) = self {
            return cast.write(value, None, connection);
        }
        if matches!(value, Value::Null) {
            return Ok(Value::Null);
        }
        let encrypter = encrypter(connection)
            .map_err(EncryptException::Unavailable)
            .map_err(DatabaseError::AttributeEncryption)?;
        let plain = Zeroizing::new(if matches!(self, Self::String) {
            scalar_string(&value)?.into_bytes()
        } else {
            super::Json::for_model(connection)?
                .encode(&json_value(value)?)?
                .into_bytes()
        });
        encrypter
            .encrypt_string(&plain)
            .map(Value::Text)
            .map_err(DatabaseError::AttributeEncryption)
    }

    pub(super) fn equivalent(
        self,
        current: &Value,
        original: &Value,
        connection: Option<&Connection>,
    ) -> DatabaseResult<bool> {
        if matches!(self, Self::Typed(_)) {
            // 类型化赋值已经在写入阶段复用了原密文。
            return Ok(false);
        }
        let encrypter = encrypter(connection).map_err(decryption_unavailable)?;
        if !encrypter.get_previous_keys().is_empty() {
            return Ok(false);
        }
        let current = decrypt(current, encrypter.as_ref())?;
        let original = decrypt(original, encrypter.as_ref())?;
        Ok(match self {
            Self::String
            | Self::ArrayObject
            | Self::CollectionObject
            | Self::CollectionWith { .. } => current.as_slice() == original.as_slice(),
            _ => {
                let codec = super::Json::for_model(connection)?;
                codec.decode_bytes_lossy(&current)?.unwrap_or(Json::Null)
                    == codec.decode_bytes_lossy(&original)?.unwrap_or(Json::Null)
            }
        })
    }
}

pub(super) fn read_json(raw: &Value, connection: Option<&Connection>) -> DatabaseResult<Json> {
    let encrypter = encrypter(connection).map_err(decryption_unavailable)?;
    let plain = decrypt(raw, encrypter.as_ref())?;
    let text = std::str::from_utf8(&plain).map_err(|_| super::json_path::invalid())?;
    super::Json::for_model(connection)?.decode(text)
}

fn decrypt(raw: &Value, encrypter: &dyn Encrypter) -> DatabaseResult<Zeroizing<Vec<u8>>> {
    let Value::Text(raw) = raw else {
        return Err(DatabaseError::AttributeDecryption(
            DecryptException::InvalidPayload,
        ));
    };
    encrypter
        .decrypt_string(raw)
        .map(Zeroizing::new)
        .map_err(DatabaseError::AttributeDecryption)
}

fn decryption_unavailable(error: BindingResolutionError) -> DatabaseError {
    DatabaseError::AttributeDecryption(DecryptException::Unavailable(error))
}
