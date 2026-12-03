use axum::body::Bytes;
use http::{Extensions, Request as NativeRequest, Uri, Version};

use crate::http::{Body, FromRequest, HttpError, Request};

impl From<NativeRequest<Body>> for Request {
    fn from(request: NativeRequest<Body>) -> Self {
        let (parts, body) = request.into_parts();
        Self::from_parts(parts, body)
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
        // 中间件在处理器返回后仍使用原请求。保留路由和会话作用域，并让按值参数拥有传输数据。
        Ok(Self {
            parts: request.parts.clone(),
            proxy: request.proxy.clone(),
            real_method: request.real_method.clone(),
            body: body.into(),
            received_at: request.received_at,
            query_cache: request.query_cache.clone(),
            query_input: request.query_input.clone(),
            acceptable_content_types: request.acceptable_content_types.clone(),
            languages: request.languages.clone(),
            cookie_cache: request.cookie_cache.clone(),
            decrypted_cookies: request.decrypted_cookies.clone(),
            cookie_encryption: request.cookie_encryption.clone(),
            session: request.session.lend()?,
            raw_input,
            body_limit: request.body_limit,
            field_limit: request.field_limit,
            multipart_text_limit: request.multipart_text_limit,
            streaming_body_limit: request.streaming_body_limit,
            payload_input: request.payload_input.clone(),
            form_input: request.form_input.clone(),
            json_input: request.json_input.clone(),
            validation_secrets: request
                .validation_secrets
                .get_or_init(Default::default)
                .clone()
                .into(),
            attributes: request.attributes.clone(),
            route_parameters: request.route_parameters.clone(),
            route_models: request.route_models.clone(),
            binding_plan: request.binding_plan.clone(),
            exceptions: request.exceptions.clone(),
            api_prefix: request.api_prefix.clone(),
            api_route: request.api_route,
            matched_route: request.matched_route,
            route_name: request.route_name.clone(),
            session_block: request.session_block,
            route_terminators: Vec::new(),
        })
    }
}

impl Request {
    /// Returns the transport protocol version.
    pub fn version(&self) -> Version {
        self.parts.version
    }

    /// Returns the native request extensions.
    pub fn extensions(&self) -> &Extensions {
        &self.parts.extensions
    }

    /// Returns the transport URI before trusted-proxy rewriting.
    pub fn original_uri(&self) -> &Uri {
        &self.parts.uri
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
