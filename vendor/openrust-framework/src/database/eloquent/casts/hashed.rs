use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use aws_lc_rs::{hmac, rand};
use tokio::sync::OnceCell;
use zeroize::Zeroizing;

use crate::{
    contracts::{
        container::{BindingResolutionError, Container as _},
        hashing::Hasher,
    },
    database::{Connection, DatabaseError, DatabaseResult, Value},
    hashing::{HashError, HashOptions, MAX_PASSWORD_BYTES, Password},
};

enum Input {
    Ready(Value),
    Plain(Arc<dyn Hasher>, Zeroizing<String>),
}

type PasswordHashes = HashMap<[u8; 32], Arc<OnceCell<Value>>>;

struct FactoryPasswordHashes {
    key: hmac::Key,
    hashes: Mutex<PasswordHashes>,
}

impl FactoryPasswordHashes {
    fn new() -> Result<Arc<Self>, BindingResolutionError> {
        let mut key = Zeroizing::new([0; 32]);
        rand::fill(key.as_mut()).map_err(|_| BindingResolutionError::FactoryFailed {
            service: "factory password hashes",
            source: Box::new(HashError::HashingFailed),
        })?;
        Ok(Arc::new(Self {
            key: hmac::Key::new(hmac::HMAC_SHA256, key.as_ref()),
            hashes: Mutex::default(),
        }))
    }

    fn entry(&self, password: &Password) -> Arc<OnceCell<Value>> {
        // 应用级索引只保留带密钥的摘要。
        let tag = hmac::sign(&self.key, password.as_ref());
        let digest = tag.as_ref().try_into().expect("SHA-256 摘要长度");
        self.hashes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(digest)
            .or_default()
            .clone()
    }
}

fn prepare(value: Value, connection: Option<&Connection>) -> DatabaseResult<Input> {
    let text = Zeroizing::new(match value {
        Value::Null => return Ok(Input::Ready(Value::Null)),
        Value::Text(text) => text,
        value => super::primitive::scalar_string(&value)?,
    });
    let hasher = hasher(connection)?;
    if hasher
        .info(&text)
        .map_err(DatabaseError::AttributeHashing)?
        .algo
        .is_none()
    {
        return Ok(Input::Plain(hasher, text));
    }
    if !hasher
        .verify_configuration(&text)
        .map_err(DatabaseError::AttributeHashing)?
    {
        return Err(DatabaseError::AttributeHashing(HashError::InvalidOptions));
    }
    Ok(Input::Ready(Value::Text((*text).clone())))
}

fn hasher(connection: Option<&Connection>) -> DatabaseResult<Arc<dyn Hasher>> {
    Connection::model_container(connection)
        .ok_or_else(|| BindingResolutionError::NotBound {
            service: "hash".into(),
        })
        .and_then(|container| container.make::<dyn Hasher>())
        .map_err(Into::into)
        .map_err(DatabaseError::AttributeHashing)
}

fn validate_password(password: &Password) -> DatabaseResult<()> {
    if password.as_str().len() > MAX_PASSWORD_BYTES {
        return Err(DatabaseError::AttributeHashing(HashError::PasswordTooLong));
    }
    Ok(())
}

pub(in crate::database::eloquent) async fn hash_password(
    password: Password,
    connection: Option<&Connection>,
) -> DatabaseResult<Value> {
    validate_password(&password)?;
    hasher(connection)?
        .make(password.as_ref(), &HashOptions::new())
        .await
        .map(Value::Text)
        .map_err(DatabaseError::AttributeHashing)
}

pub(in crate::database::eloquent) async fn hash_factory_password(
    password: Password,
    connection: Option<&Connection>,
) -> DatabaseResult<Value> {
    validate_password(&password)?;
    let Some(application) = Connection::model_container(connection) else {
        return hash_password(password, connection).await;
    };
    let hashes = application
        .singleton_if::<FactoryPasswordHashes, _>(|_| FactoryPasswordHashes::new())
        .and_then(|()| application.make::<FactoryPasswordHashes>())
        .map_err(HashError::from)
        .map_err(DatabaseError::AttributeHashing)?;
    hashes
        .entry(&password)
        .get_or_try_init(|| hash_password(password, connection))
        .await
        .cloned()
}

pub(super) fn write(value: Value, connection: Option<&Connection>) -> DatabaseResult<Value> {
    match prepare(value, connection)? {
        Input::Ready(value) => Ok(value),
        Input::Plain(..) => Err(DatabaseError::InvalidQuery(
            "hashed attribute requires async assignment",
        )),
    }
}

pub(super) async fn write_async(
    value: Value,
    connection: Option<&Connection>,
) -> DatabaseResult<Value> {
    match prepare(value, connection)? {
        Input::Ready(value) => Ok(value),
        Input::Plain(hasher, text) => hasher
            .make(text.as_bytes(), &HashOptions::new())
            .await
            .map(Value::Text)
            .map_err(DatabaseError::AttributeHashing),
    }
}
