use std::{
    fmt,
    sync::Weak,
    time::{SystemTime, UNIX_EPOCH},
};

use subtle::ConstantTimeEq;

use crate::{
    config::Value,
    container::Container,
    contracts::container::Container as _,
    http::{HttpError, Request, StatusCode},
};

use super::{UrlGenerator, url_generator::signature};

/// 请求签名校验失败的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum InvalidSignature {
    Incorrect,
    Expired,
}

impl fmt::Display for InvalidSignature {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Incorrect => "Invalid signature.",
            Self::Expired => "This link has expired.",
        })
    }
}

impl std::error::Error for InvalidSignature {}

inventory::submit! {
    crate::errors::__Status {
        of: |error| error.is::<InvalidSignature>().then_some(StatusCode::FORBIDDEN),
    }
}

impl From<InvalidSignature> for HttpError {
    fn from(error: InvalidSignature) -> Self {
        crate::Error::new(StatusCode::FORBIDDEN, error).into()
    }
}

#[derive(Clone)]
pub(crate) struct SigningApplication(pub(crate) Weak<Container>);

pub(crate) fn validate(
    request: &Request,
    ignore: &[String],
    protected: &[&str],
) -> Result<(), InvalidSignature> {
    let container = request
        .extension::<SigningApplication>()
        .and_then(|app| app.0.upgrade())
        .ok_or(InvalidSignature::Incorrect)?;
    let urls = container
        .get::<UrlGenerator>("url")
        .map_err(|_| InvalidSignature::Incorrect)?;
    urls.validate_absolute_signature(request, ignore, protected)
}

pub(super) fn verify(
    keys: impl IntoIterator<Item = Value>,
    origin: &str,
    path: &str,
    query: Option<&str>,
    ignored: impl Fn(&str) -> bool,
    now: SystemTime,
) -> Result<(), InvalidSignature> {
    let mut supplied = None;
    let mut expires = None;
    let mut signed = Vec::new();
    if let Some(query) = query {
        for part in query.split('&') {
            match url::form_urlencoded::parse(part.as_bytes()).next() {
                Some((name, value)) if name == "signature" => {
                    if supplied.replace(value).is_some() {
                        return Err(InvalidSignature::Incorrect);
                    }
                }
                Some((name, value)) if name == "expires" => {
                    if expires.replace(value).is_some() {
                        return Err(InvalidSignature::Incorrect);
                    }
                    signed.push(part);
                }
                Some((name, _)) if ignored(&name) => {}
                _ => signed.push(part),
            }
        }
    }
    let supplied = supplied
        .ok_or(InvalidSignature::Incorrect)?
        .to_ascii_lowercase();
    let query = signed.join("&");
    let target = payload(origin, path, Some(&query));
    let valid = keys.into_iter().any(|key| {
        key.as_str()
            .filter(|key| !key.is_empty())
            .is_some_and(|key| {
                bool::from(
                    signature(&target, key)
                        .as_bytes()
                        .ct_eq(supplied.as_bytes()),
                )
            })
    });
    if !valid {
        return Err(InvalidSignature::Incorrect);
    }
    let now = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    match expires.map(|expires| expires.parse::<u64>()) {
        None => Ok(()),
        Some(Ok(expires)) if now <= expires => Ok(()),
        Some(Ok(_)) => Err(InvalidSignature::Expired),
        Some(Err(_)) => Err(InvalidSignature::Incorrect),
    }
}

pub(super) fn payload(origin: &str, path: &str, query: Option<&str>) -> String {
    let origin = origin.to_ascii_lowercase();
    let origin = if origin.starts_with("http://") {
        origin.strip_suffix(":80").unwrap_or(&origin)
    } else if origin.starts_with("https://") {
        origin.strip_suffix(":443").unwrap_or(&origin)
    } else {
        &origin
    };
    let mut target = format!("{origin}{}", path.trim_end_matches('/'));
    if let Some(query) = query.filter(|query| !query.is_empty()) {
        target.push('?');
        target.push_str(query);
    }
    target
}
