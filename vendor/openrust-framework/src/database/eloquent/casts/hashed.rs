use std::sync::Arc;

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

pub(in crate::database::eloquent) async fn hash_password(
    password: Password,
    connection: Option<&Connection>,
) -> DatabaseResult<Value> {
    if password.as_str().len() > MAX_PASSWORD_BYTES {
        return Err(DatabaseError::AttributeHashing(HashError::PasswordTooLong));
    }
    hasher(connection)?
        .make(password.as_ref(), &HashOptions::new())
        .await
        .map(Value::Text)
        .map_err(DatabaseError::AttributeHashing)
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
