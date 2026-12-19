use std::time::{Duration, SystemTime};

use aws_sdk_s3::{
    Client,
    config::{
        BehaviorVersion, Credentials, Region, RequestChecksumCalculation,
        StalledStreamProtectionConfig,
        endpoint::{DefaultResolver, Params, ResolveEndpoint as _},
        timeout::TimeoutConfig,
    },
    error::{ProvideErrorMetadata, SdkError},
    operation::{
        get_object::builders::GetObjectFluentBuilder, put_object::builders::PutObjectFluentBuilder,
    },
    presigning::{PresignedRequest, PresigningConfig},
    primitives::ByteStream,
    types::{
        CompletedMultipartUpload, CompletedPart, Grant, ObjectCannedAcl, ObjectOwnership, Owner,
    },
};
use futures_util::{FutureExt as _, StreamExt as _, stream::BoxStream};
use serde::Deserialize;
use tokio::{
    io::{AsyncRead, AsyncReadExt as _},
    sync::OnceCell,
};
use url::Url;

use super::{
    FilesystemError, FilesystemResult, TemporaryDownloadUrl, TemporaryUploadUrl,
    TemporaryUploadUrlOptions, TemporaryUrlOptions, Visibility, download::OpenedFile,
};

const PART_SIZE: usize = 8 * 1024 * 1024;
const MAX_PARTS: i32 = 10_000;

/// Configuration for an on-demand S3 disk.
#[derive(Clone, Deserialize)]
pub struct S3DiskConfig {
    pub bucket: String,
    pub region: String,
    pub key: Option<String>,
    pub secret: Option<String>,
    pub token: Option<String>,
    pub endpoint: Option<String>,
    pub temporary_url: Option<String>,
    #[serde(default)]
    pub root: String,
    #[serde(default)]
    pub use_path_style_endpoint: bool,
    pub visibility: Option<Visibility>,
    #[serde(default)]
    pub throw: bool,
    #[serde(default)]
    pub report: bool,
}

/// Provides Amazon S3 and S3-compatible filesystem operations.
pub struct AwsS3V3Adapter {
    require_public_base: bool,
    config: S3DiskConfig,
    client: OnceCell<Client>,
    temporary_origin: Option<::http::Uri>,
}

impl AwsS3V3Adapter {
    pub(super) fn new(mut config: S3DiskConfig) -> FilesystemResult<Self> {
        let endpoint = config
            .endpoint
            .as_deref()
            .map(Url::parse)
            .transpose()
            .map_err(|_| FilesystemError::InvalidConfiguration)?;
        if config.bucket.trim().is_empty()
            || config.region.trim().is_empty()
            || config.key.is_some() != config.secret.is_some()
            || config.token.is_some() && config.key.is_none()
            || [&config.key, &config.secret, &config.token]
                .into_iter()
                .flatten()
                .any(|value| value.trim().is_empty())
            || endpoint.as_ref().is_some_and(|url| {
                !matches!(url.scheme(), "http" | "https")
                    || url.host_str().is_none()
                    || !url.username().is_empty()
                    || url.password().is_some()
                    || url.query().is_some()
                    || url.fragment().is_some()
            })
        {
            return Err(FilesystemError::InvalidConfiguration);
        }

        let temporary_origin = config
            .temporary_url
            .as_deref()
            .map(|value| {
                let url = Url::parse(value).map_err(|_| FilesystemError::InvalidConfiguration)?;
                if !matches!(url.scheme(), "http" | "https")
                    || url.host_str().is_none()
                    || !url.username().is_empty()
                    || url.password().is_some()
                {
                    return Err(FilesystemError::InvalidConfiguration);
                }
                let origin = &url[..url::Position::BeforePath];
                origin
                    .parse()
                    .map_err(|_| FilesystemError::InvalidConfiguration)
            })
            .transpose()?;

        config.root = config.root.trim_matches('/').to_owned();
        if !config.root.is_empty() {
            super::filesystem_adapter::validate_path(&config.root)
                .map_err(|_| FilesystemError::InvalidConfiguration)?;
        }
        Ok(Self {
            require_public_base: false,
            config,
            client: OnceCell::new(),
            temporary_origin,
        })
    }

    async fn client(&self) -> &Client {
        self.client
            .get_or_init(|| async {
                let region = Region::new(self.config.region.clone());
                let version = BehaviorVersion::latest();
                let mut builder = match (&self.config.key, &self.config.secret) {
                    (Some(key), Some(secret)) => aws_sdk_s3::config::Builder::new()
                        .behavior_version(version)
                        .region(region)
                        .credentials_provider(Credentials::new(
                            key,
                            secret,
                            self.config.token.clone(),
                            None,
                            "filesystem",
                        )),
                    _ => {
                        let shared = aws_config::defaults(version).region(region).load().await;
                        aws_sdk_s3::config::Builder::from(&shared)
                    }
                };
                if let Some(endpoint) = &self.config.endpoint {
                    builder = builder.endpoint_url(endpoint.as_str());
                }
                Client::from_conf(
                    builder
                        .force_path_style(self.config.use_path_style_endpoint)
                        .request_checksum_calculation(RequestChecksumCalculation::WhenRequired)
                        .stalled_stream_protection(StalledStreamProtectionConfig::enabled().build())
                        .timeout_config(
                            TimeoutConfig::builder()
                                .connect_timeout(Duration::from_secs(5))
                                .operation_attempt_timeout(Duration::from_secs(45))
                                .operation_timeout(Duration::from_secs(90))
                                .build(),
                        )
                        .build(),
                )
            })
            .await
    }

    pub(super) fn key(&self, path: &str) -> String {
        if self.config.root.is_empty() {
            path.to_owned()
        } else {
            format!("{}/{path}", self.config.root)
        }
    }

    pub(super) fn entries(
        &self,
        directory: &str,
        recursive: bool,
        directories: bool,
    ) -> BoxStream<'_, FilesystemResult<String>> {
        let root = self.key("");
        let prefix = if directory.is_empty() {
            root.clone()
        } else {
            format!("{root}{directory}/")
        };
        Box::pin(async_stream::try_stream! {
            let mut pages = self.client().await.list_objects_v2()
                .bucket(&self.config.bucket)
                .prefix(&prefix)
                .set_delimiter((!recursive || directories).then(|| "/".to_owned()))
                .into_paginator()
                .send();
            while let Some(page) = pages.next().await {
                let page = page.map_err(|error| classify_error(&error))?;
                if directories {
                    for key in page.common_prefixes().iter().filter_map(|item| item.prefix()) {
                        if !key.starts_with(&prefix) || key.len() <= prefix.len() {
                            continue;
                        }
                        let Some(path) = key.strip_prefix(&root).and_then(|s| s.strip_suffix('/')) else {
                            continue;
                        };
                        super::filesystem_adapter::validate_path(path)?;
                        yield path.to_owned();
                        if recursive {
                            let mut children = self.entries(path, true, true);
                            while let Some(child) = children.next().await {
                                yield child?;
                            }
                        }
                    }
                } else {
                    for key in page.contents().iter().filter_map(|object| object.key()) {
                        if key.starts_with(&prefix) && !key.ends_with('/')
                            && let Some(path) = key.strip_prefix(&root)
                        {
                            yield path.to_owned();
                        }
                    }
                }
            }
        })
    }

    pub(super) async fn make_directory(&self, path: &str) -> FilesystemResult<()> {
        self.write(&format!("{path}/"), &mut tokio::io::empty(), None)
            .await
    }

    pub(super) async fn delete_directory(&self, directory: &str) -> FilesystemResult<()> {
        super::filesystem_adapter::validate_path(directory)?;
        let root = self.key("");
        let prefix = format!("{root}{directory}/");
        let mut pages = self
            .client()
            .await
            .list_objects_v2()
            .bucket(&self.config.bucket)
            .prefix(&prefix)
            .into_paginator()
            .send();
        while let Some(page) = pages.next().await {
            let page = page.map_err(|error| classify_error(&error))?;
            for key in page.contents().iter().filter_map(|object| object.key()) {
                // 目录标记也需要删除，同名普通文件不在此前缀内。
                if key.starts_with(&prefix)
                    && let Some(path) = key.strip_prefix(&root)
                {
                    self.delete(path).await?;
                }
            }
        }
        Ok(())
    }

    pub(super) async fn open(&self, path: &str) -> FilesystemResult<OpenedFile> {
        self.open_range(path, None).await
    }

    pub(super) async fn open_range(
        &self,
        path: &str,
        range: Option<&str>,
    ) -> FilesystemResult<OpenedFile> {
        let mut request = self
            .client()
            .await
            .get_object()
            .bucket(&self.config.bucket)
            .key(self.key(path));
        let mut selected = None;
        if let Some(value) = range {
            let (metadata, etag) = self.head(path).await?;
            let size = metadata.size;
            match crate::storage::single_range(value, size) {
                Some(Some(bytes)) => {
                    let etag = etag.filter(|tag| !tag.is_empty()).ok_or_else(|| {
                        std::io::Error::new(std::io::ErrorKind::InvalidData, "S3 未返回对象 ETag")
                    })?;
                    let interval = format!("{}-{}", bytes.start, bytes.end - 1);
                    request = request.range(format!("bytes={interval}")).if_match(etag);
                    selected = Some((
                        size,
                        bytes.end - bytes.start,
                        format!("bytes {interval}/{size}"),
                    ));
                }
                Some(None) => {
                    return Ok(OpenedFile {
                        length: Some(size),
                        content_type: metadata.content_type,
                        last_modified: metadata.last_modified,
                        reader: Box::new(tokio::io::empty()),
                    });
                }
                None => {}
            }
        }
        let result = request
            .send()
            .await
            .map_err(|error| classify_error(&error))?;
        let mut length = result
            .content_length
            .and_then(|size| u64::try_from(size).ok());
        if let Some((size, count, expected)) = selected {
            if result.content_range.as_deref() != Some(expected.as_str()) || length != Some(count) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "S3 返回的字节范围或长度与请求不符",
                )
                .into());
            }
            // HTTP 层用完整对象长度生成 Content-Range，正文已经定位到所选区间。
            length = Some(size);
        }
        Ok(OpenedFile {
            last_modified: result
                .last_modified
                .and_then(|time| SystemTime::try_from(time).ok()),
            length,
            content_type: result.content_type,
            reader: Box::new(result.body.into_async_read()),
        })
    }

    pub(super) fn require_public_base(&mut self) {
        self.require_public_base = true;
    }

    pub(super) fn url(&self, path: &str, base: Option<&str>) -> FilesystemResult<String> {
        use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

        const ENCODE: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC
            .remove(b'-')
            .remove(b'_')
            .remove(b'.')
            .remove(b'~')
            .remove(b'/');
        let key = self.key(path);
        let key = utf8_percent_encode(&key, ENCODE);
        if let Some(base) = base {
            return Ok(format!("{}/{key}", base.trim_end_matches('/')));
        }
        if self.require_public_base {
            return Err(FilesystemError::UnsupportedOperation);
        }
        let params = Params::builder()
            .bucket(&self.config.bucket)
            .region(&self.config.region)
            .force_path_style(self.config.use_path_style_endpoint)
            .set_endpoint(self.config.endpoint.clone())
            .build()
            .map_err(|_| FilesystemError::InvalidConfiguration)?;
        let endpoint = DefaultResolver::new()
            .resolve_endpoint(&params)
            .now_or_never()
            .ok_or(FilesystemError::InvalidConfiguration)?
            .map_err(|source| FilesystemError::Backend { source })?;
        Ok(format!("{}/{key}", endpoint.url().trim_end_matches('/')))
    }

    pub(super) async fn temporary_url(
        &self,
        path: &str,
        expiration: SystemTime,
        options: TemporaryUrlOptions,
    ) -> FilesystemResult<String> {
        let signed = self
            .presign_get(path, expiration, |request| {
                request
                    .set_version_id(options.version_id)
                    .set_response_cache_control(options.response_cache_control)
                    .set_response_content_disposition(options.response_content_disposition)
                    .set_response_content_encoding(options.response_content_encoding)
                    .set_response_content_language(options.response_content_language)
                    .set_response_content_type(options.response_content_type)
                    .set_response_expires(
                        options
                            .response_expires
                            .map(aws_sdk_s3::primitives::DateTime::from),
                    )
            })
            .await?;
        self.temporary_request_url(signed.uri())
    }

    pub(super) async fn temporary_upload_url(
        &self,
        path: &str,
        expiration: SystemTime,
        options: TemporaryUploadUrlOptions,
    ) -> FilesystemResult<TemporaryUploadUrl> {
        self.temporary_upload_request(path, expiration, |request| {
            request
                .set_content_type(options.content_type)
                .set_content_disposition(options.content_disposition)
                .set_cache_control(options.cache_control)
                .set_metadata(options.metadata)
        })
        .await
    }

    pub(super) async fn temporary_download_request(
        &self,
        path: &str,
        expiration: SystemTime,
        configure: impl FnOnce(GetObjectFluentBuilder) -> GetObjectFluentBuilder + Send,
    ) -> FilesystemResult<TemporaryDownloadUrl> {
        let signed = self.presign_get(path, expiration, configure).await?;
        Ok(TemporaryDownloadUrl {
            url: self.temporary_request_url(signed.uri())?,
            headers: signed_headers(&signed)?,
        })
    }

    async fn presign_get(
        &self,
        path: &str,
        expiration: SystemTime,
        configure: impl FnOnce(GetObjectFluentBuilder) -> GetObjectFluentBuilder + Send,
    ) -> FilesystemResult<PresignedRequest> {
        let signing = presigning(expiration)?;
        configure(self.client().await.get_object())
            .bucket(&self.config.bucket)
            .key(self.key(path))
            .presigned(signing)
            .await
            .map_err(|error| classify_error(&error))
    }

    pub(super) async fn temporary_upload_request(
        &self,
        path: &str,
        expiration: SystemTime,
        configure: impl FnOnce(PutObjectFluentBuilder) -> PutObjectFluentBuilder + Send,
    ) -> FilesystemResult<TemporaryUploadUrl> {
        let signing = presigning(expiration)?;
        let signed = configure(self.client().await.put_object())
            .bucket(&self.config.bucket)
            .key(self.key(path))
            .presigned(signing)
            .await
            .map_err(|error| classify_error(&error))?;
        Ok(TemporaryUploadUrl {
            url: self.temporary_request_url(signed.uri())?,
            headers: signed_headers(&signed)?,
        })
    }

    fn temporary_request_url(&self, signed: &str) -> FilesystemResult<String> {
        let Some(origin) = &self.temporary_origin else {
            return Ok(signed.to_owned());
        };
        let mut parts = signed
            .parse::<::http::Uri>()
            .map_err(|_| FilesystemError::InvalidConfiguration)?
            .into_parts();
        parts.scheme = origin.scheme().cloned();
        parts.authority = origin.authority().cloned();
        ::http::Uri::from_parts(parts)
            .map(|url| url.to_string())
            .map_err(|_| FilesystemError::InvalidConfiguration)
    }

    pub(super) async fn metadata(&self, path: &str) -> FilesystemResult<crate::storage::Metadata> {
        Ok(self.head(path).await?.0)
    }

    async fn head(
        &self,
        path: &str,
    ) -> FilesystemResult<(crate::storage::Metadata, Option<String>)> {
        let result = self
            .client()
            .await
            .head_object()
            .bucket(&self.config.bucket)
            .key(self.key(path))
            .send()
            .await
            .map_err(|error| classify_error(&error))?;
        Ok((
            crate::storage::Metadata {
                size: result
                    .content_length
                    .and_then(|size| u64::try_from(size).ok())
                    .ok_or(FilesystemError::UnsupportedOperation)?,
                content_type: result.content_type,
                last_modified: result
                    .last_modified
                    .and_then(|time| SystemTime::try_from(time).ok()),
            },
            result.e_tag,
        ))
    }

    pub(super) async fn file_exists(&self, path: &str) -> FilesystemResult<bool> {
        match self
            .client()
            .await
            .head_object()
            .bucket(&self.config.bucket)
            .key(self.key(path))
            .send()
            .await
        {
            Ok(_) => Ok(true),
            Err(error) => match classify_error(&error) {
                FilesystemError::NotFound => Ok(false),
                error => Err(error),
            },
        }
    }

    pub(super) async fn directory_exists(&self, path: &str) -> FilesystemResult<bool> {
        let prefix = format!("{}/", self.key(path));
        let result = self
            .client()
            .await
            .list_objects_v2()
            .bucket(&self.config.bucket)
            .prefix(&prefix)
            .max_keys(1)
            .send()
            .await
            .map_err(|error| classify_error(&error))?;
        Ok(!result.contents().is_empty())
    }

    pub(super) fn same_object(&self, path: &str, other: &Self, destination: &str) -> bool {
        self.config.bucket == other.config.bucket && self.key(path) == other.key(destination)
    }

    pub(super) async fn copy_from(
        &self,
        source: &Self,
        path: &str,
        destination: &str,
    ) -> FilesystemResult<bool> {
        if self.config.endpoint != source.config.endpoint
            || self.config.region != source.config.region
            || source.metadata(path).await?.size > 5 * 1024 * 1024 * 1024
        {
            return Ok(false);
        }
        let key = source
            .key(path)
            .split('/')
            .map(|part| {
                percent_encoding::utf8_percent_encode(part, percent_encoding::NON_ALPHANUMERIC)
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join("/");
        let client = self.client().await;
        if self.config.visibility.is_some() {
            self.ensure_acl_writable(client).await?;
        }
        let result = client
            .copy_object()
            .bucket(&self.config.bucket)
            .key(self.key(destination))
            .copy_source(format!("{}/{key}", source.config.bucket))
            .set_acl(self.config.visibility.map(canned_acl))
            .send()
            .await;
        match result {
            Ok(_) => Ok(true),
            Err(error)
                if error.as_service_error().is_some_and(|error| {
                    matches!(error.code(), Some("AccessDenied" | "NotImplemented"))
                }) =>
            {
                Ok(false)
            }
            Err(error) => Err(classify_error(&error)),
        }
    }

    pub(super) async fn copy(&self, from: &str, to: &str) -> FilesystemResult<()> {
        let visibility = self.get_visibility(from).await?;
        let source = format!("{}/{}", self.config.bucket, self.key(from));
        let source =
            percent_encoding::utf8_percent_encode(&source, percent_encoding::NON_ALPHANUMERIC)
                .to_string();
        self.client()
            .await
            .copy_object()
            .bucket(&self.config.bucket)
            .key(self.key(to))
            .copy_source(source)
            .acl(match visibility {
                Visibility::Public => ObjectCannedAcl::PublicRead,
                Visibility::Private => ObjectCannedAcl::Private,
            })
            .send()
            .await
            .map_err(|error| classify_error(&error))?;
        Ok(())
    }

    pub(super) async fn delete(&self, path: &str) -> FilesystemResult<()> {
        self.client()
            .await
            .delete_object()
            .bucket(&self.config.bucket)
            .key(self.key(path))
            .send()
            .await
            .map_err(|error| classify_error(&error))?;
        Ok(())
    }

    pub(super) async fn get_visibility(&self, path: &str) -> FilesystemResult<Visibility> {
        let result = self
            .client()
            .await
            .get_object_acl()
            .bucket(&self.config.bucket)
            .key(self.key(path))
            .send()
            .await
            .map_err(|error| classify_error(&error))?;
        classify_acl(result.owner(), result.grants())
    }

    async fn ensure_acl_writable(&self, client: &Client) -> FilesystemResult<()> {
        if self.owner_enforced(client).await? {
            return Err(FilesystemError::UnsupportedOperation);
        }
        Ok(())
    }

    async fn owner_enforced(&self, client: &Client) -> FilesystemResult<bool> {
        // Some compatible servers return success for PutObjectAcl on enforced buckets.
        // Use the ownership policy when available, while allowing least-privilege clients
        // that can write an object ACL but cannot read the bucket's ownership controls.
        match client
            .get_bucket_ownership_controls()
            .bucket(&self.config.bucket)
            .send()
            .await
        {
            Ok(response)
                if response.ownership_controls().is_some_and(|controls| {
                    controls.rules().iter().any(|rule| {
                        rule.object_ownership() == &ObjectOwnership::BucketOwnerEnforced
                    })
                }) =>
            {
                Ok(true)
            }
            Ok(_) => Ok(false),
            Err(error) => match classify_error(&error) {
                FilesystemError::NotFound | FilesystemError::UnsupportedOperation => Ok(false),
                _ if error
                    .raw_response()
                    .is_some_and(|response| response.status().as_u16() == 403) =>
                {
                    Ok(false)
                }
                error => Err(error),
            },
        }
    }

    // 禁用 ACL 不代表桶是私有的。仅在四项公共访问阻止均已确认时省略私有 ACL。
    async fn check_private_bucket(&self, client: &Client) -> FilesystemResult<()> {
        let result = client
            .get_public_access_block()
            .bucket(&self.config.bucket)
            .send()
            .await
            .map_err(|error| classify_error(&error))?;
        if result
            .public_access_block_configuration()
            .is_some_and(|block| {
                block.block_public_acls() == Some(true)
                    && block.ignore_public_acls() == Some(true)
                    && block.block_public_policy() == Some(true)
                    && block.restrict_public_buckets() == Some(true)
            })
        {
            Ok(())
        } else {
            Err(FilesystemError::UnsupportedOperation)
        }
    }

    pub(super) async fn set_visibility(
        &self,
        path: &str,
        visibility: Visibility,
    ) -> FilesystemResult<()> {
        let client = self.client().await;
        self.ensure_acl_writable(client).await?;
        client
            .put_object_acl()
            .bucket(&self.config.bucket)
            .key(self.key(path))
            .acl(canned_acl(visibility))
            .send()
            .await
            .map_err(|error| classify_error(&error))?;
        if self.get_visibility(path).await? != visibility {
            return Err(FilesystemError::UnsupportedOperation);
        }
        Ok(())
    }

    pub(super) async fn write(
        &self,
        path: &str,
        reader: &mut (impl AsyncRead + Unpin),
        visibility: Option<Visibility>,
    ) -> FilesystemResult<()> {
        let visibility = visibility.or(self.config.visibility);
        let key = self.key(path);
        let client = self.client().await;
        let acl = if visibility.is_some() && self.owner_enforced(client).await? {
            if visibility != Some(Visibility::Private) {
                return Err(FilesystemError::UnsupportedOperation);
            }
            self.check_private_bucket(client).await?;
            None
        } else {
            visibility.map(canned_acl)
        };
        let bucket_private = visibility.is_some() && acl.is_none();
        let first = read_part(reader).await?;
        if first.len() < PART_SIZE {
            client
                .put_object()
                .bucket(&self.config.bucket)
                .key(&key)
                .set_acl(acl)
                .body(ByteStream::from(first))
                .send()
                .await
                .map_err(|error| publish_error(&error))?;
        } else {
            let upload = client
                .create_multipart_upload()
                .bucket(&self.config.bucket)
                .key(&key)
                .set_acl(acl)
                .send()
                .await
                .map_err(|error| classify_error(&error))?;
            let id = upload
                .upload_id()
                .filter(|id| !id.is_empty())
                .ok_or_else(invalid_response)?;
            let mut upload = Multipart::new(
                client.clone(),
                self.config.bucket.clone(),
                key,
                id.to_owned(),
            );
            if let Err(error) = upload.write(first, reader).await {
                upload.abort().await;
                return Err(error);
            }
            upload.id = None;
        }

        if let Some(expected) = visibility {
            // Some compatible servers accept canned ACL headers without applying them.
            if !matches!(self.get_visibility(path).await, Ok(actual) if actual == expected)
                || (bucket_private && self.check_private_bucket(client).await.is_err())
            {
                return Err(FilesystemError::PublishOutcomeUnknown);
            }
        }
        Ok(())
    }
}

async fn read_part(reader: &mut (impl AsyncRead + Unpin)) -> FilesystemResult<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(PART_SIZE as u64)
        .read_to_end(&mut bytes)
        .await?;
    Ok(bytes)
}

struct Multipart {
    client: Client,
    bucket: String,
    key: String,
    id: Option<String>,
}

impl Multipart {
    fn new(client: Client, bucket: String, key: String, id: String) -> Self {
        Self {
            client,
            bucket,
            key,
            id: Some(id),
        }
    }

    async fn write(
        &self,
        mut part: Vec<u8>,
        reader: &mut (impl AsyncRead + Unpin),
    ) -> FilesystemResult<()> {
        let id = self.id.as_deref().expect("active upload");
        let mut completed = Vec::new();
        for part_number in 1..=MAX_PARTS {
            if part.is_empty() {
                break;
            }
            let uploaded = self
                .client
                .upload_part()
                .bucket(&self.bucket)
                .key(&self.key)
                .upload_id(id)
                .part_number(part_number)
                .body(ByteStream::from(part))
                .send()
                .await
                .map_err(|error| classify_error(&error))?;
            let etag = uploaded
                .e_tag()
                .filter(|etag| !etag.is_empty())
                .ok_or_else(invalid_response)?;
            completed.push(
                CompletedPart::builder()
                    .part_number(part_number)
                    .e_tag(etag)
                    .build(),
            );
            part = read_part(reader).await?;
        }
        if !part.is_empty() {
            return Err(FilesystemError::UnsupportedOperation);
        }
        let parts = CompletedMultipartUpload::builder()
            .set_parts(Some(completed))
            .build();
        self.client
            .complete_multipart_upload()
            .bucket(&self.bucket)
            .key(&self.key)
            .upload_id(id)
            .multipart_upload(parts)
            .send()
            .await
            .map_err(|error| publish_error(&error))?;
        Ok(())
    }

    async fn abort(&mut self) {
        if let Some(id) = &self.id {
            abort_request(
                self.client.clone(),
                self.bucket.clone(),
                self.key.clone(),
                id.clone(),
            )
            .await;
            self.id = None;
        }
    }
}

impl Drop for Multipart {
    fn drop(&mut self) {
        if let Some(id) = self.id.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            runtime.spawn(abort_request(
                self.client.clone(),
                self.bucket.clone(),
                self.key.clone(),
                id,
            ));
        }
    }
}

async fn abort_request(client: Client, bucket: String, key: String, id: String) {
    let result = client
        .abort_multipart_upload()
        .bucket(bucket)
        .key(key)
        .upload_id(id)
        .send()
        .await;
    if let Err(error) = result
        && !matches!(classify_error(&error), FilesystemError::NotFound)
    {
        let _ = crate::log::Log::warning("S3 multipart upload cleanup failed", &Default::default());
    }
}

fn canned_acl(visibility: Visibility) -> ObjectCannedAcl {
    match visibility {
        Visibility::Public => ObjectCannedAcl::PublicRead,
        Visibility::Private => ObjectCannedAcl::Private,
    }
}

fn classify_acl(owner: Option<&Owner>, grants: &[Grant]) -> FilesystemResult<Visibility> {
    if owner.and_then(Owner::id).is_none_or(str::is_empty) || grants.is_empty() {
        return Err(invalid_response());
    }
    let mut public = false;
    for grant in grants {
        let grantee = grant.grantee().ok_or_else(invalid_response)?;
        let permission = grant.permission().ok_or_else(invalid_response)?.as_str();
        if !matches!(
            permission,
            "READ" | "WRITE" | "READ_ACP" | "WRITE_ACP" | "FULL_CONTROL"
        ) {
            return Err(invalid_response());
        }
        match grantee.r#type().as_str() {
            "Group" => match grantee.uri() {
                Some("http://acs.amazonaws.com/groups/global/AllUsers") => {
                    public |= matches!(permission, "READ" | "FULL_CONTROL");
                }
                Some(
                    "http://acs.amazonaws.com/groups/global/AuthenticatedUsers"
                    | "http://acs.amazonaws.com/groups/s3/LogDelivery",
                ) => {}
                _ => return Err(invalid_response()),
            },
            "CanonicalUser" if grantee.id().is_some_and(|id| !id.is_empty()) => {}
            "AmazonCustomerByEmail"
                if grantee
                    .email_address()
                    .is_some_and(|email| !email.is_empty()) => {}
            _ => return Err(invalid_response()),
        }
    }
    Ok(if public {
        Visibility::Public
    } else {
        Visibility::Private
    })
}

fn classify_error<E: ProvideErrorMetadata>(error: &SdkError<E>) -> FilesystemError {
    let code = error
        .as_service_error()
        .and_then(ProvideErrorMetadata::code);
    match code {
        Some("NoSuchKey" | "NotFound" | "NoSuchUpload") => FilesystemError::NotFound,
        Some("AccessControlListNotSupported" | "NotImplemented" | "MethodNotAllowed") => {
            FilesystemError::UnsupportedOperation
        }
        Some("NoSuchBucket") => FilesystemError::InvalidConfiguration,
        _ if error
            .raw_response()
            .is_some_and(|response| response.status().as_u16() == 404) =>
        {
            FilesystemError::NotFound
        }
        _ => {
            let status = error
                .raw_response()
                .map(|response| response.status().as_u16());
            let message = status.map_or_else(
                || "S3 request failed before a response was available".to_owned(),
                |status| format!("S3 request returned HTTP {status}"),
            );
            FilesystemError::Backend {
                source: Box::new(std::io::Error::other(message)),
            }
        }
    }
}

fn publish_error<E: ProvideErrorMetadata>(error: &SdkError<E>) -> FilesystemError {
    if matches!(
        error,
        SdkError::TimeoutError(_) | SdkError::DispatchFailure(_) | SdkError::ResponseError(_)
    ) || error
        .raw_response()
        .is_some_and(|response| response.status().as_u16() >= 500)
        || error
            .as_service_error()
            .and_then(ProvideErrorMetadata::code)
            == Some("NoSuchUpload")
    {
        FilesystemError::PublishOutcomeUnknown
    } else {
        classify_error(error)
    }
}

fn invalid_response() -> FilesystemError {
    FilesystemError::Backend {
        source: Box::new(std::io::Error::other("invalid S3 response")),
    }
}

fn signed_headers(request: &PresignedRequest) -> FilesystemResult<crate::http::HeaderMap> {
    let mut headers = crate::http::HeaderMap::new();
    for (name, value) in request.headers() {
        let name = ::http::HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| FilesystemError::InvalidConfiguration)?;
        let value = ::http::HeaderValue::from_str(value)
            .map_err(|_| FilesystemError::InvalidConfiguration)?;
        headers.append(name, value);
    }
    Ok(headers)
}

fn presigning(expiration: SystemTime) -> FilesystemResult<PresigningConfig> {
    let now = SystemTime::now();
    let duration = expiration
        .duration_since(now)
        .map_err(|_| FilesystemError::InvalidConfiguration)?;
    PresigningConfig::builder()
        .start_time(now)
        .expires_in(duration)
        .build()
        .map_err(|_| FilesystemError::InvalidConfiguration)
}
