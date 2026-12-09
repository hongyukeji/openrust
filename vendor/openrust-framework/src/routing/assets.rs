use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap},
    fmt::Write as _,
    path::Path,
    sync::OnceLock,
};

use aws_lc_rs::digest::{SHA256, digest};
use axum::body::Bytes;
use http::{
    HeaderValue,
    header::{CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, ETAG, IF_NONE_MATCH},
};
use percent_encoding::percent_decode_str;

use crate::{
    embed::{Embedded, plain_path},
    http::{Body, Method, Request, Response, StatusCode},
};

use super::{RoutingError, static_mount::StaticMount};

pub(crate) struct PackageAssets {
    namespaces: BTreeMap<String, Namespace>,
    public: StaticMount,
    debug: bool,
}

struct Namespace {
    files: Embedded,
    hashes: OnceLock<HashMap<&'static str, String>>,
}

struct Asset<'a> {
    contents: Cow<'static, [u8]>,
    hash: Cow<'a, str>,
}

impl Namespace {
    fn get(&self, path: &str, debug: bool) -> Option<Asset<'_>> {
        let contents = self.files.read(path, debug)?;
        let hash = match &contents {
            Cow::Borrowed(_) => Cow::Borrowed(
                self.hashes
                    .get_or_init(|| {
                        self.files
                            .files()
                            .map(|(path, bytes)| (path, asset_hash(bytes)))
                            .collect()
                    })
                    .get(path)?
                    .as_str(),
            ),
            Cow::Owned(bytes) => Cow::Owned(asset_hash(bytes)),
        };
        Some(Asset { contents, hash })
    }
}

impl PackageAssets {
    pub(super) fn new(
        entries: Vec<(String, Embedded)>,
        public_path: &Path,
        debug: bool,
    ) -> Result<Self, RoutingError> {
        Ok(Self {
            namespaces: entries
                .into_iter()
                .map(|(name, files)| {
                    (
                        name,
                        Namespace {
                            files,
                            hashes: OnceLock::new(),
                        },
                    )
                })
                .collect(),
            public: StaticMount::new("/vendor", &public_path.join("vendor"))?,
            debug,
        })
    }

    pub(crate) fn hash(&self, namespace: &str, path: &str) -> Option<Cow<'_, str>> {
        self.namespaces
            .get(namespace)?
            .get(path, self.debug)
            .map(|asset| asset.hash)
    }

    pub(super) async fn respond(&self, request: &Request) -> Option<Response> {
        if !matches!(*request.method(), Method::GET | Method::HEAD) {
            return None;
        }
        let (namespace, raw_path) = request
            .effective_uri()
            .path()
            .strip_prefix("/vendor/")?
            .split_once('/')?;
        let files = self.namespaces.get(namespace)?;
        let path = percent_decode_str(raw_path).decode_utf8().ok()?;
        if !plain_path(&path) {
            return None;
        }
        if let Some(response) = self
            .public
            .serve(
                &format!("/vendor/{namespace}/{path}"),
                request.method(),
                request.headers(),
            )
            .await
        {
            return Some(response);
        }
        let asset = files.get(&path, self.debug)?;
        Some(asset.respond(request, &path))
    }
}

impl Asset<'_> {
    fn respond(self, request: &Request, path: &str) -> Response {
        let etag = format!("\"{}\"", self.hash);
        let versioned = request.effective_uri().query().is_some_and(|query| {
            query
                .split('&')
                .any(|pair| pair.strip_prefix("id=") == Some(self.hash.as_ref()))
        });
        let fresh = request
            .headers()
            .get_all(IF_NONE_MATCH)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(','))
            .any(|tag| {
                let tag = tag.trim();
                tag == "*" || tag.trim_start_matches("W/") == etag
            });

        let length = self.contents.len();
        let mut response = if fresh {
            Response::empty(StatusCode::NOT_MODIFIED)
        } else if request.method() == Method::HEAD {
            Response::empty(StatusCode::OK)
        } else {
            let body = match self.contents {
                Cow::Borrowed(bytes) => Body::from(Bytes::from_static(bytes)),
                Cow::Owned(bytes) => Body::from(bytes),
            };
            Response::new((StatusCode::OK, body))
        };
        let headers = &mut response.parts_mut().headers;
        headers.insert(
            ETAG,
            HeaderValue::from_str(&etag).expect("资源散列是有效响应头"),
        );
        headers.insert(
            CACHE_CONTROL,
            HeaderValue::from_static(if versioned {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            }),
        );
        if !fresh {
            let content_type = mime_guess::from_path(path).first_or_octet_stream();
            headers.insert(
                CONTENT_TYPE,
                HeaderValue::from_str(content_type.as_ref()).expect("MIME 类型是有效响应头"),
            );
            headers.insert(CONTENT_LENGTH, HeaderValue::from(length));
        }
        response
    }
}

fn asset_hash(bytes: &[u8]) -> String {
    let digest = digest(&SHA256, bytes);
    let mut hash = String::with_capacity(16);
    for byte in &digest.as_ref()[..8] {
        write!(&mut hash, "{byte:02x}").expect("写入字符串不会失败");
    }
    hash
}
