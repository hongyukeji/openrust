use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use http::{HeaderValue, StatusCode, header};
use openrust::{
    config::Environment,
    http::client::{self, Factory, PendingRequest},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use crate::{AiError, AiResult};

const FIELD: &str = "providers.<name>.oauth_client_credentials";

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ClientCredentialsConfig {
    token_url: String,
    client_id: String,
    client_secret_env: String,
    scope: Option<String>,
}

pub(crate) struct ClientCredentials {
    config: ClientCredentialsConfig,
    environment: Arc<Environment>,
    http: Arc<Factory>,
    access: Mutex<Option<AccessToken>>,
}

struct AccessToken {
    authorization: HeaderValue,
    expires_at: Instant,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    token_type: String,
    expires_in: u64,
}

impl ClientCredentialsConfig {
    pub(crate) fn build(
        &self,
        upstream_url: &str,
        environment: Arc<Environment>,
        http: Arc<Factory>,
    ) -> AiResult<ClientCredentials> {
        validate_url(&self.token_url)?;
        validate_url(upstream_url)?;
        if self.client_id.trim().is_empty() || self.client_secret_env.trim().is_empty() {
            return Err(AiError::InvalidConfiguration(FIELD));
        }
        Ok(ClientCredentials {
            config: self.clone(),
            environment,
            http,
            access: Mutex::new(None),
        })
    }
}

impl ClientCredentials {
    fn secret(&self) -> AiResult<&str> {
        self.environment
            .get_utf8(&self.config.client_secret_env)
            .map_err(|_| AiError::InvalidConfiguration(FIELD))?
            .filter(|secret| !secret.is_empty())
            .ok_or(AiError::MissingCredential)
    }

    pub(crate) fn namespace(&self) -> AiResult<String> {
        let identity = serde_json::to_vec(&(
            &self.config.token_url,
            &self.config.client_id,
            &self.config.scope,
            format!("{:x}", Sha256::digest(self.secret()?)),
        ))
        .map_err(|_| AiError::InvalidConfiguration(FIELD))?;
        Ok(format!("{:x}", Sha256::digest(identity)))
    }

    pub(crate) fn authorize(self: &Arc<Self>, request: PendingRequest) -> PendingRequest {
        let credentials = self.clone();
        request.with_middleware(move |mut request, next| {
            let credentials = credentials.clone();
            Box::pin(async move {
                let authorization = credentials.get().await?;
                request
                    .headers_mut()
                    .insert(header::AUTHORIZATION, authorization.clone());
                let response = next.run(request).await?;
                if response.status() == StatusCode::UNAUTHORIZED {
                    let mut access = credentials.access.lock().await;
                    if access
                        .as_ref()
                        .is_some_and(|token| token.authorization == authorization)
                    {
                        *access = None;
                    }
                }
                Ok(response)
            })
        })
    }

    async fn get(&self) -> client::Result<HeaderValue> {
        let mut access = self.access.lock().await;
        let now = Instant::now();
        if let Some(token) = access.as_ref().filter(|token| now < token.expires_at) {
            return Ok(token.authorization.clone());
        }
        *access = None;
        let secret = self.secret().map_err(|_| client::Error::Configuration)?;
        let encode = |input: &str| {
            url::form_urlencoded::byte_serialize(input.as_bytes()).collect::<String>()
        };
        let mut form = vec![("grant_type", "client_credentials")];
        if let Some(scope) = self.config.scope.as_deref() {
            form.push(("scope", scope));
        }
        let response = self
            .http
            .pending_request()
            .without_redirecting()
            .redact_payload()
            .timeout(Duration::from_secs(15))
            .max_response_bytes(64 * 1024)
            .retry(1, Duration::ZERO)
            .with_basic_auth(&encode(&self.config.client_id), &encode(secret))
            .as_form()
            .post(&self.config.token_url, &form)
            .await?;
        if !response.successful() {
            return Err(client::Error::ConnectionNotEstablished);
        }
        let token: TokenResponse = response.json().map_err(|_| client::Error::InvalidRequest)?;
        if !token.token_type.eq_ignore_ascii_case("Bearer")
            || token.expires_in == 0
            || token.access_token.is_empty()
        {
            return Err(client::Error::InvalidRequest);
        }
        let mut authorization = HeaderValue::from_str(&format!("Bearer {}", token.access_token))
            .map_err(|_| client::Error::InvalidRequest)?;
        authorization.set_sensitive(true);
        let ttl = Duration::from_secs(token.expires_in.min(86_400));
        let expires_at = now + ttl - (ttl / 10).min(Duration::from_secs(30));
        if expires_at <= Instant::now() {
            return Err(client::Error::ConnectionNotEstablished);
        }
        *access = Some(AccessToken {
            authorization: authorization.clone(),
            expires_at,
        });
        Ok(authorization)
    }
}

fn validate_url(value: &str) -> AiResult<()> {
    crate::connection::validate_base_url(value, FIELD)?;
    let url = url::Url::parse(value).map_err(|_| AiError::InvalidConfiguration(FIELD))?;
    let loopback = match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        _ => false,
    };
    if url.scheme() == "https" || loopback {
        Ok(())
    } else {
        Err(AiError::InvalidConfiguration(FIELD))
    }
}
