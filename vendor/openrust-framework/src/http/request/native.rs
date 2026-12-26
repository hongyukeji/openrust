use std::sync::OnceLock;

use axum::{body::Bytes, extract::OriginalUri};
use http::{Extensions, Method, Request as NativeRequest, Uri, Version};
use serde_json::Value;

use crate::http::{Body, FromRequest, HttpError, Request, body::StreamedForm};

use super::input::{FormLimits, InputFailure, JsonDocument, LoadedBodyInput, Payload, RawBody};

#[derive(Clone)]
struct TransportInput {
    raw_input: RawBody,
    loaded_body_input: Option<LoadedBodyInput>,
    query_cache: OnceLock<Result<Value, InputFailure>>,
    query_input: Option<Value>,
    payload_input: Option<Result<Payload, InputFailure>>,
    form_input: Option<Value>,
    json_input: Option<Result<JsonDocument, InputFailure>>,
    body_limit: Option<usize>,
    global_body_limits: crate::http::middleware::BodyLimits,
    route_body_limits: crate::http::middleware::BodyLimits,
    storage_upload: bool,
    form_limits: FormLimits,
    streaming_body_limit: Option<usize>,
    real_method: Option<Method>,
}

impl From<NativeRequest<Body>> for Request {
    fn from(request: NativeRequest<Body>) -> Self {
        Self::from_http(request)
    }
}

impl From<Request> for NativeRequest<Body> {
    fn from(request: Request) -> Self {
        let (parts, body) = request.into_parts();
        Self::from_parts(parts, body)
    }
}

impl FromRequest for Request {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        let (body, raw_input) = request.body_for_owned_handler().await?;
        let session = request.session.lend()?;
        // 中间件在处理器返回后仍使用原请求。保留路由和会话作用域，并让按值参数拥有传输数据。
        let mut owned = request.copy_metadata(body, raw_input, session);
        owned.route_terminators.clear();
        Ok(owned)
    }
}

impl Request {
    fn copy_metadata(
        &self,
        body: Body,
        raw_input: RawBody,
        session: super::session_lease::SessionLease,
    ) -> Self {
        Self {
            parts: self.parts.clone(),
            proxy: self.proxy.clone(),
            real_method: self.real_method.clone(),
            body: body.into(),
            received_at: self.received_at,
            query_cache: self.query_cache.clone(),
            query_input: self.query_input.clone(),
            acceptable_content_types: self.acceptable_content_types.clone(),
            languages: self.languages.clone(),
            cookie_cache: self.cookie_cache.clone(),
            decrypted_cookies: self.decrypted_cookies.clone(),
            cookie_encryption: self.cookie_encryption.clone(),
            session,
            raw_input,
            loaded_body_input: self.loaded_body_input,
            body_limit: self.body_limit,
            global_body_limits: self.global_body_limits,
            route_body_limits: self.route_body_limits,
            storage_upload: self.storage_upload,
            form_limits: self.form_limits,
            streaming_body_limit: self.streaming_body_limit,
            payload_input: self.payload_input.clone(),
            form_input: self.form_input.clone(),
            json_input: self.json_input.clone(),
            validation_secrets: self
                .validation_secrets
                .get_or_init(Default::default)
                .clone()
                .into(),
            attributes: self.attributes.clone(),
            route_parameters: self.route_parameters.clone(),
            route_models: self.route_models.clone(),
            binding_plan: self.binding_plan.clone(),
            exceptions: self.exceptions.clone(),
            api_prefix: self.api_prefix.clone(),
            api_route: self.api_route,
            matched_route: self.matched_route,
            route_name: self.route_name.clone(),
            session_block: self.session_block,
            route_terminators: self.route_terminators.clone(),
        }
    }

    pub(in crate::http) fn snapshot_for_tower_layer(&self, fork_session: bool) -> Self {
        let mut session = super::session_lease::SessionLease::default();
        if fork_session && let Some(store) = self.session.as_ref() {
            session.set(store.fork());
        }
        self.copy_metadata(Body::empty(), self.raw_input.clone(), session)
    }

    pub(in crate::http) fn restore_for_tower_layer(&mut self, snapshot: &Self) {
        *self = snapshot.copy_metadata(
            Body::empty(),
            snapshot.raw_input.clone(),
            std::mem::take(&mut self.session),
        );
    }

    pub(in crate::http) fn fork_for_tower_layer(
        &self,
        transport: NativeRequest<Body>,
        prior: Option<&Self>,
    ) -> Self {
        let previous = prior.unwrap_or(self);
        let mut request = self.snapshot_for_tower_layer(false);
        if self.has_session()
            && let Some(store) = previous.session.as_ref()
        {
            request.session.set(store.fork());
        }
        request.resume_after_tower_layer(transport);
        request.attributes = previous.attributes.fork();
        if request
            .extensions()
            .get::<crate::auth::AuthCache>()
            .is_some()
        {
            request
                .extensions_mut()
                .insert(crate::auth::AuthCache::default());
        }
        request.validation_secrets = previous
            .validation_secrets
            .get()
            .map(crate::validation::secret_paths::SecretStore::snapshot)
            .map(OnceLock::from)
            .unwrap_or_default();
        request
    }

    pub(in crate::http) async fn accept_tower_branch(
        &mut self,
        mut branch: Self,
        commit_new_session: bool,
    ) -> Result<(), HttpError> {
        if let Some(mut store) = branch.session.take() {
            if let Some(session) = self.session.as_mut() {
                session.accept_fork(store).await?;
            } else {
                if commit_new_session {
                    store.commit_branch().await?;
                }
                self.session.set(store);
            }
        }
        branch.session = std::mem::take(&mut self.session);
        self.attributes.accept_fork(&branch.attributes);
        branch.attributes = self.attributes.clone();
        if let Some(cache) = self.extension::<crate::auth::AuthCache>().cloned() {
            branch.extensions_mut().insert(cache);
        }
        *self = branch;
        Ok(())
    }

    pub(in crate::http) fn lend_to_middleware(&mut self) -> Result<Self, HttpError> {
        let session = self.session.lend()?;
        let body = self.take_raw_body();
        Ok(self.copy_metadata(body, self.raw_input.clone(), session))
    }

    pub(in crate::http) fn resume_middleware(&mut self, mut owned: Self) -> Result<(), HttpError> {
        // 保留外层会话的归还链；内层租约先归还再由当前请求接管。
        if self.session.is_lent() {
            drop(std::mem::take(&mut owned.session));
            self.restore_handler_session()?;
            owned.session = std::mem::take(&mut self.session);
        }
        *self = owned;
        Ok(())
    }

    pub(in crate::http) fn for_axum_router(&mut self) -> NativeRequest<Body> {
        let body = self.take_raw_body();
        let request = self
            .copy_metadata(body, self.raw_input.clone(), Default::default())
            .into_http();
        self.limit_native_body(request)
    }

    pub(in crate::http) fn for_tower_layer(&mut self) -> NativeRequest<Body> {
        let body = match &self.raw_input {
            RawBody::Ready(bytes) | RawBody::Multipart(bytes) => Body::from(bytes.clone()),
            _ => self.take_raw_body(),
        };
        self.limit_native_body(NativeRequest::from_parts(self.parts.clone(), body))
    }

    pub(in crate::http) fn for_transport_handler(
        &mut self,
    ) -> Result<NativeRequest<Body>, HttpError> {
        if self.declared_body_exceeds_limit() {
            return Err(HttpError::PayloadTooLarge);
        }
        match &self.raw_input {
            RawBody::Failed(error) => return Err(error.clone().into()),
            RawBody::StreamedMultipart(_) => return Err(HttpError::PayloadTooLarge),
            RawBody::Ready(_) | RawBody::Multipart(_) | RawBody::Unread => {}
        }
        let mut transport = self.for_tower_layer();
        if matches!(&self.raw_input, RawBody::Unread) {
            self.raw_input = RawBody::Failed(InputFailure::Invalid);
        }
        if let Some(secrets) = self.validation_secrets.get() {
            transport.extensions_mut().insert(secrets.snapshot());
        }
        Ok(transport)
    }

    fn limit_native_body(&self, mut request: NativeRequest<Body>) -> NativeRequest<Body> {
        use http_body::Body as _;

        let Some(limit) = self
            .streaming_limit()
            .or_else(|| self.effective_body_limit())
        else {
            return request;
        };
        if request.body().is_end_stream() {
            return request;
        }
        if self.streaming_limit().is_none() && self.is_multipart_body() {
            let form = request
                .extensions_mut()
                .get_or_insert_default::<StreamedForm>()
                .clone();
            return request.map(|body| form.wrap(body, limit));
        }
        request.map(|body| Body::new(http_body_util::Limited::new(body, limit)))
    }

    pub(in crate::http) fn resume_after_tower_layer(&mut self, request: NativeRequest<Body>) {
        use http_body::Body as _;

        let (parts, body) = request.into_parts();
        if self.parts.uri.query() != parts.uri.query() {
            self.query_cache.take();
            self.query_input = None;
        }
        if self.parts.headers != parts.headers {
            self.invalidate_header_caches();
        }
        let multipart_parsed = self.has_parsed_multipart()
            && self.parts.headers.get(http::header::CONTENT_TYPE)
                == parts.headers.get(http::header::CONTENT_TYPE);
        if !multipart_parsed || !body.is_end_stream() {
            self.raw_input = RawBody::Unread;
            self.loaded_body_input = None;
            self.payload_input = None;
            self.form_input = None;
            self.json_input = None;
        }
        self.parts = parts;
        *self.body_mut() = body;
    }

    /// 包装原生请求，恢复同一请求经 `into_http` 转交的输入缓存。
    pub fn from_http(request: NativeRequest<Body>) -> Self {
        let (mut parts, body) = request.into_parts();
        let input = parts.extensions.remove::<TransportInput>();
        let mut request = Self::from_parts(parts, body);
        if let Some(input) = input {
            request.raw_input = input.raw_input;
            request.loaded_body_input = input.loaded_body_input;
            request.query_cache = input.query_cache;
            request.query_input = input.query_input;
            request.payload_input = input.payload_input;
            request.form_input = input.form_input;
            request.json_input = input.json_input;
            request.body_limit = input.body_limit;
            request.global_body_limits = input.global_body_limits;
            request.route_body_limits = input.route_body_limits;
            request.storage_upload = input.storage_upload;
            request.form_limits = input.form_limits;
            request.streaming_body_limit = input.streaming_body_limit;
            request.real_method = input.real_method;
        }
        request
    }

    /// 移交原生请求及其输入缓存。已解析的 multipart 文件随扩展转交。
    pub fn into_http(mut self) -> NativeRequest<Body> {
        if self.has_parsed_multipart() {
            *self.body_mut() = Body::empty();
        } else if let RawBody::Ready(bytes) | RawBody::Multipart(bytes) = &self.raw_input {
            let body = Body::from(bytes.clone());
            *self.body_mut() = body;
        }
        let input = TransportInput {
            raw_input: std::mem::take(&mut self.raw_input),
            loaded_body_input: self.loaded_body_input,
            query_cache: std::mem::take(&mut self.query_cache),
            query_input: self.query_input.take(),
            payload_input: self.payload_input.take(),
            form_input: self.form_input.take(),
            json_input: self.json_input.take(),
            body_limit: self.body_limit,
            global_body_limits: self.global_body_limits,
            route_body_limits: self.route_body_limits,
            storage_upload: self.storage_upload,
            form_limits: self.form_limits,
            streaming_body_limit: self.streaming_body_limit,
            real_method: self.real_method.take(),
        };
        self.extensions_mut().insert(input);
        // 交给接收方重新按其应用与路由配置限额。未读取的流不提前限截。
        let (parts, body) = self.into_parts();
        NativeRequest::from_parts(parts, body)
    }

    /// 读取指定类型的请求扩展。
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.extensions().get()
    }

    /// 返回已经读取的原始正文。尚未读取或 multipart 请求返回 `None`。
    pub const fn content(&self) -> Option<&Bytes> {
        match &self.raw_input {
            RawBody::Ready(bytes) => Some(bytes),
            _ => None,
        }
    }

    fn has_parsed_multipart(&self) -> bool {
        self.payload_input
            .as_ref()
            .and_then(|payload| payload.as_ref().ok())
            .is_some_and(|payload| payload.multipart)
    }

    /// Returns the transport protocol version.
    pub fn version(&self) -> Version {
        self.parts.version
    }

    /// Returns the native request extensions.
    pub fn extensions(&self) -> &Extensions {
        &self.parts.extensions
    }

    /// 返回进入 Axum 时的 URI，保留路由器嵌套前的路径和查询串。
    pub fn original_uri(&self) -> &Uri {
        self.extension::<OriginalUri>()
            .map_or(&self.parts.uri, |original| &original.0)
    }

    /// Builds an independent native request with the transport URI and effective method.
    /// The bounded body cache remains available to the framework request.
    pub async fn to_http_request(&mut self) -> Result<NativeRequest<Bytes>, HttpError> {
        let body = self.body_bytes().await?;
        let mut parts = self.parts.clone();
        if let Some(secrets) = self.validation_secrets.get() {
            parts.extensions.insert(secrets.snapshot());
        }
        Ok(NativeRequest::from_parts(parts, body))
    }
}
