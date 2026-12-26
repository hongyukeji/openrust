use std::collections::HashSet;

use ::http::{
    HeaderValue,
    header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY},
};
use futures_util::TryStreamExt as _;
use serde_json::Value;
use tokio_util::io::StreamReader;

use crate::{
    contracts::{
        config::Repository,
        routing::{Handler, UrlGenerator as _},
    },
    http::{HeaderMap, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{Router, RoutingError, SignatureMode, SignatureQueryFilter, UrlError},
    support::facades::{Storage, Url},
};

use super::{FilesystemError, filesystem_adapter::validate_path};

pub(crate) fn register(router: &mut Router, config: &dyn Repository) -> Result<(), RoutingError> {
    let Some(Value::Object(disks)) = config.get("filesystems.disks") else {
        return Ok(());
    };
    let production = config
        .get("app.env")
        .as_ref()
        .and_then(Value::as_str)
        .unwrap_or("production")
        == "production";
    let mut served = HashSet::new();
    let mut routes = Vec::new();
    for (disk, settings) in disks {
        let mount = settings.get("mount").and_then(Value::as_str);
        if settings.get("driver").and_then(Value::as_str) != Some("local")
            || (mount.is_none() && settings.get("serve").and_then(Value::as_bool) != Some(true))
        {
            continue;
        }
        if let Some(path) = mount
            && (!path.starts_with('/')
                || path.contains(['?', '#', '%', '{', '}', '\\'])
                || path
                    .split('/')
                    .skip(1)
                    .any(|part| matches!(part, "" | "." | "..")))
        {
            return Err(RoutingError::InvalidUri { uri: path.into() });
        }
        let configured_url = mount
            .or_else(|| settings.get("url").and_then(Value::as_str))
            .unwrap_or("/storage");
        let url = configured_url
            .parse::<::http::Uri>()
            .map_err(|_| RoutingError::InvalidUri {
                uri: configured_url.into(),
            })?;
        let prefix = url.path().trim_end_matches('/');
        if !prefix.is_empty() && (!prefix.starts_with('/') || prefix.starts_with("//"))
            || url.query().is_some()
            || configured_url.contains('#')
        {
            return Err(RoutingError::InvalidUri {
                uri: configured_url.into(),
            });
        }
        if !served.insert(prefix.to_owned()) {
            return Err(RoutingError::ConflictingStorageRoute { uri: prefix.into() });
        }
        let public = if mount.is_some() {
            settings.get("public").and_then(Value::as_bool) == Some(true)
        } else {
            settings.get("visibility").and_then(Value::as_str) == Some("public")
        };
        routes.push((prefix.to_owned(), disk, public, mount.is_some()));
    }
    routes.sort_by_key(|(prefix, ..)| std::cmp::Reverse(prefix.len()));
    for (prefix, disk, public, mounted) in routes {
        let uri = format!("{prefix}/{{path}}");
        let name = format!("storage.{disk}");
        let download = SignedFile {
            mounted,
            disk: disk.clone(),
            upload: false,
            public,
            production,
        };
        let upload = SignedFile {
            mounted,
            disk,
            upload: true,
            public: false,
            production,
        };
        router.storage_route(&uri, &name, false, mounted, download)?;
        router.storage_route(&uri, &format!("{name}.upload"), true, mounted, upload)?;
    }
    Ok(())
}

struct SignedFile {
    mounted: bool,
    disk: String,
    upload: bool,
    public: bool,
    production: bool,
}

impl SignedFile {
    fn authorized(&self, request: &Request) -> Result<bool, HttpError> {
        if self.mounted {
            let query = request.effective_uri().query().unwrap_or_default();
            let mut operations = Vec::new();
            let mut expires = None;
            let mut invalid_expiration = false;
            let mut signatures = 0;
            for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
                match key.as_ref() {
                    "operation" => operations.push(value.into_owned()),
                    "expires" => {
                        if expires.is_some() {
                            invalid_expiration = true;
                        }
                        expires = value.parse::<u64>().ok();
                        invalid_expiration |= expires.is_none();
                    }
                    "signature" => signatures += 1,
                    _ => {}
                }
            }
            if self.public && operations.is_empty() {
                return Ok(true);
            }
            let expected = if self.upload { "upload" } else { "download" };
            if operations != [expected] || invalid_expiration || signatures != 1 {
                return Ok(false);
            }
            // 通用签名允许空值或 0 表示永久有效，存储链接必须有明确的到期秒数。
            let now = Url::service()?
                .current_time()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_secs());
            if expires.is_none_or(|deadline| deadline < now) {
                return Ok(false);
            }
            return Self::valid_signature(request, SignatureMode::Absolute);
        }
        let upload = request
            .query(Some("upload"))?
            .is_some_and(|value| match value {
                Value::Bool(value) => value,
                Value::String(value) => matches!(
                    value.to_ascii_lowercase().as_str(),
                    "1" | "true" | "on" | "yes"
                ),
                _ => false,
            });
        if upload != self.upload {
            return Ok(false);
        }
        if self.public {
            return Ok(true);
        }
        Self::valid_signature(request, SignatureMode::Relative)
    }

    fn valid_signature(request: &Request, mode: SignatureMode) -> Result<bool, HttpError> {
        match Url::service()?.has_valid_signature(request, mode, SignatureQueryFilter::Keys(&[])) {
            Err(UrlError::MissingSigningKey) => Ok(false),
            valid => Ok(valid?),
        }
    }
}

impl Handler for SignedFile {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if !self.authorized(request)? {
                return Err(if self.mounted || self.production {
                    HttpError::NotFound
                } else {
                    HttpError::InvalidSignature
                });
            }
            let path = request.route("path").ok_or(HttpError::NotFound)?;
            validate_path(path).map_err(|_| HttpError::NotFound)?;
            let disk = Storage::disk(Some(&self.disk))?;
            if self.mounted {
                disk.check_served_path(path)
                    .map_err(|_| HttpError::NotFound)?;
            }
            if self.upload {
                let path = path.to_owned();
                let mut oversized = false;
                let mut timed_out = false;
                let stream = request.take_body().into_data_stream().map_err(|error| {
                    oversized = crate::http::is_length_limit_error(&error);
                    timed_out = crate::http::is_body_timeout(&error);
                    std::io::Error::other(error)
                });
                let mut body = StreamReader::new(stream);
                let written = disk.write_stream(&path, &mut body).await;
                drop(body);
                if oversized {
                    return Err(HttpError::PayloadTooLarge);
                }
                if timed_out {
                    return Err(HttpError::BodyTimedOut);
                }
                if !written? {
                    return Err(FilesystemError::from(std::io::Error::other(
                        "could not store uploaded file",
                    ))
                    .into());
                }
                Ok(Response::empty(StatusCode::NO_CONTENT))
            } else if self.mounted {
                let mut response = crate::storage::disk(&self.disk)?
                    .response(path)?
                    .serve(request.method(), request.headers())
                    .await?;
                if !self.public {
                    response
                        .parts_mut()
                        .headers
                        .insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
                }
                Ok(response)
            } else {
                let mut headers = HeaderMap::new();
                headers.insert(
                    CACHE_CONTROL,
                    HeaderValue::from_static("no-store, no-cache, must-revalidate, max-age=0"),
                );
                headers.insert(
                    CONTENT_SECURITY_POLICY,
                    HeaderValue::from_static(
                        "default-src 'none'; style-src 'unsafe-inline'; sandbox",
                    ),
                );
                Ok(disk.response(path, None, headers).await?)
            }
        })
    }
}
