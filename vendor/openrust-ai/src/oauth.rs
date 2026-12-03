use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime},
};

use http::{HeaderValue, StatusCode, header};
use openrust::{
    cache::{Cache, Repository, Ttl, Value as CacheValue},
    config::Environment,
    contracts::cache::{Lock, LockProvider as _, Repository as _},
    encryption::{Crypt, Encrypter},
    filesystem::File,
    http::client::{self, Factory, PendingRequest},
    support::facades::Facade,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{AiError, AiResult};

const FIELD: &str = "providers.<name>.oauth";

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ClientCredentialsConfig {
    token_url: String,
    client_id: String,
    client_secret_env: String,
    scope: Option<String>,
    cache_store: Option<String>,
    refresh: Option<RefreshConfig>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RefreshConfig {
    initial_token_env: String,
    state_directory: PathBuf,
    revoke_url: Option<String>,
}

pub(crate) struct ClientCredentials {
    config: ClientCredentialsConfig,
    environment: Arc<Environment>,
    http: Arc<Factory>,
    connection: (String, String),
}

struct AccessCache {
    repository: Arc<Repository>,
    cipher: Arc<Encrypter>,
    key: String,
}

impl AccessCache {
    async fn lock(&self) -> client::Result<Box<dyn Lock>> {
        let mut lock = self
            .repository
            .lock(
                &format!("{}:lock", self.key),
                Some(Duration::from_secs(120)),
                None,
            )
            .map_err(|_| client::Error::Configuration)?;
        lock.block(Duration::from_secs(30))
            .await
            .map_err(|_| client::Error::ConnectionNotEstablished)?;
        Ok(lock)
    }

    async fn get(&self) -> client::Result<Option<HeaderValue>> {
        let value = self
            .repository
            .get(&self.key)
            .await
            .map_err(|_| client::Error::ConnectionNotEstablished)?;
        let Some(CacheValue::Json(serde_json::Value::String(sealed))) = value else {
            return Ok(None);
        };
        let Ok(bytes) = self.cipher.decrypt_string(&sealed) else {
            return Ok(None);
        };
        let Ok((expires_at, token)) = serde_json::from_slice::<(SystemTime, Vec<u8>)>(&bytes)
        else {
            return Ok(None);
        };
        if expires_at <= SystemTime::now() {
            return Ok(None);
        }
        let mut header =
            HeaderValue::from_bytes(&token).map_err(|_| client::Error::Configuration)?;
        header.set_sensitive(true);
        Ok(Some(header))
    }

    async fn put(&self, token: &HeaderValue, expires_at: SystemTime) -> client::Result<()> {
        let entry = serde_json::to_vec(&(expires_at, token.as_bytes()))
            .map_err(|_| client::Error::Configuration)?;
        let sealed = self
            .cipher
            .encrypt_string(&entry)
            .map_err(|_| client::Error::Configuration)?;
        let written = self
            .repository
            .put(
                &self.key,
                &CacheValue::from(serde_json::Value::String(sealed)),
                Some(Ttl::Until(expires_at)),
            )
            .await
            .map_err(|_| client::Error::ConnectionNotEstablished)?;
        if !written {
            return Err(client::Error::ConnectionNotEstablished);
        }
        Ok(())
    }

    async fn forget(&self) -> client::Result<()> {
        self.repository
            .forget(&self.key)
            .await
            .map_err(|_| client::Error::ConnectionNotEstablished)?;
        Ok(())
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    token_type: String,
    expires_in: u64,
    refresh_token: Option<String>,
}

#[derive(serde::Serialize, Deserialize)]
struct RefreshState {
    identity: String,
    token: Option<String>,
}

struct RefreshFile {
    identity: String,
    path: PathBuf,
    cipher: Arc<Encrypter>,
    _lock: std::fs::File,
}

impl ClientCredentialsConfig {
    pub(crate) fn build(
        &self,
        name: &str,
        upstream_url: &str,
        refresh_grant: bool,
        environment: Arc<Environment>,
        http: Arc<Factory>,
    ) -> AiResult<ClientCredentials> {
        validate_url(&self.token_url)?;
        validate_url(upstream_url)?;
        if self.client_id.trim().is_empty()
            || self.client_secret_env.trim().is_empty()
            || self
                .cache_store
                .as_ref()
                .is_some_and(|store| store.trim().is_empty())
        {
            return Err(AiError::InvalidConfiguration(FIELD));
        }
        if refresh_grant != self.refresh.is_some()
            || self.refresh.as_ref().is_some_and(|refresh| {
                refresh.initial_token_env.trim().is_empty()
                    || !refresh.state_directory.is_absolute()
            })
        {
            return Err(AiError::InvalidConfiguration(FIELD));
        }
        if let Some(url) = self
            .refresh
            .as_ref()
            .and_then(|refresh| refresh.revoke_url.as_deref())
        {
            validate_url(url)?;
        }
        Ok(ClientCredentials {
            config: self.clone(),
            environment,
            http,
            connection: (name.into(), upstream_url.into()),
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
        let identity = format!("{:x}", Sha256::digest(identity));
        match &self.config.refresh {
            Some(refresh) => self.refresh_identity(refresh, &identity),
            None => Ok(identity),
        }
    }

    fn initial_refresh_token<'a>(&'a self, refresh: &RefreshConfig) -> AiResult<&'a str> {
        self.environment
            .get_utf8(&refresh.initial_token_env)
            .map_err(|_| AiError::InvalidConfiguration(FIELD))?
            .filter(|token| !token.trim().is_empty())
            .ok_or(AiError::MissingCredential)
    }

    fn refresh_identity(&self, refresh: &RefreshConfig, client: &str) -> AiResult<String> {
        let identity = serde_json::to_vec(&(
            "oauth-refresh-token",
            &self.connection,
            client,
            format!("{:x}", Sha256::digest(self.initial_refresh_token(refresh)?)),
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
                    credentials.invalidate(&authorization).await?;
                }
                Ok(response)
            })
        })
    }

    fn access_cache(&self) -> client::Result<Option<AccessCache>> {
        let cipher = match Crypt::get_facade_root() {
            Ok(cipher) => cipher,
            Err(_) if self.config.cache_store.is_none() => return Ok(None),
            Err(_) => return Err(client::Error::Configuration),
        };
        let repository = Cache::store(self.config.cache_store.as_deref())
            .map_err(|_| client::Error::Configuration)?;
        let namespace = self.namespace().map_err(|_| client::Error::Configuration)?;
        let scope = serde_json::to_vec(&(&self.connection, namespace))
            .map_err(|_| client::Error::Configuration)?;
        Ok(Some(AccessCache {
            repository,
            cipher,
            key: format!("ai:oauth:access:{:x}", Sha256::digest(scope)),
        }))
    }

    async fn invalidate(&self, authorization: &HeaderValue) -> client::Result<()> {
        let Some(cache) = self.access_cache()? else {
            return Ok(());
        };
        let mut lock = cache.lock().await?;
        let result = async {
            if cache.get().await?.as_ref() == Some(authorization) {
                cache.forget().await?;
            }
            Ok(())
        }
        .await;
        let _ = lock.release().await;
        result
    }

    async fn get(&self) -> client::Result<HeaderValue> {
        let Some(cache) = self.access_cache()? else {
            return self.issue().await.map(|(token, _)| token);
        };
        let mut lock = cache.lock().await?;
        let result = async {
            if let Some(token) = cache.get().await? {
                if let Some(config) = &self.config.refresh {
                    let file = self.refresh_file(config).await?;
                    let initial = self
                        .initial_refresh_token(config)
                        .map_err(|_| client::Error::Configuration)?;
                    if file.read(initial).await?.is_none() {
                        return Err(client::Error::ConnectionNotEstablished);
                    }
                }
                return Ok(token);
            }
            let (token, expires_at) = self.issue().await?;
            cache.put(&token, expires_at).await?;
            Ok(token)
        }
        .await;
        let _ = lock.release().await;
        result
    }

    async fn issue(&self) -> client::Result<(HeaderValue, SystemTime)> {
        let now = SystemTime::now();
        let refreshed = match &self.config.refresh {
            Some(config) => Some(self.refresh(config).await?),
            None => None,
        };
        let token = match refreshed {
            Some(token) => token,
            None => {
                self.exchange(vec![("grant_type", "client_credentials")])
                    .await?
            }
        };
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
        if expires_at <= SystemTime::now() {
            return Err(client::Error::ConnectionNotEstablished);
        }
        Ok((authorization, expires_at))
    }

    async fn exchange(&self, form: Vec<(&str, &str)>) -> client::Result<TokenResponse> {
        let response = self.token_request(form).await?;
        if !response.successful() {
            return Err(client::Error::ConnectionNotEstablished);
        }
        response.json().map_err(|_| client::Error::InvalidRequest)
    }

    async fn token_request(&self, mut form: Vec<(&str, &str)>) -> client::Result<client::Response> {
        if let Some(scope) = self.config.scope.as_deref() {
            form.push(("scope", scope));
        }
        self.send_form(&self.config.token_url, form).await
    }

    async fn send_form(
        &self,
        url: &str,
        form: Vec<(&str, &str)>,
    ) -> client::Result<client::Response> {
        let secret = self.secret().map_err(|_| client::Error::Configuration)?;
        let encode = |input: &str| {
            url::form_urlencoded::byte_serialize(input.as_bytes()).collect::<String>()
        };
        self.http
            .pending_request()
            .without_redirecting()
            .redact_payload()
            .timeout(Duration::from_secs(15))
            .max_response_bytes(64 * 1024)
            .retry(1, Duration::ZERO)
            .with_basic_auth(&encode(&self.config.client_id), &encode(secret))
            .as_form()
            .post(url, &form)
            .await
    }

    async fn refresh_file(&self, config: &RefreshConfig) -> client::Result<RefreshFile> {
        let identity = self.namespace().map_err(|_| client::Error::Configuration)?;
        let cipher = Crypt::get_facade_root().map_err(|_| client::Error::Configuration)?;
        let path = config.state_directory.join(format!("{identity}.oauth"));
        let lock_path = config.state_directory.join(format!("{identity}.lock"));
        let _lock = tokio::task::spawn_blocking(move || {
            let lock = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(lock_path)?;
            lock.try_lock().map_err(std::io::Error::from)?;
            Ok::<_, std::io::Error>(lock)
        })
        .await
        .map_err(|_| client::Error::Configuration)?
        .map_err(|_| client::Error::Configuration)?;
        Ok(RefreshFile {
            identity,
            path,
            cipher,
            _lock,
        })
    }

    pub(crate) async fn revoke(&self) -> AiResult<()> {
        let config = self
            .config
            .refresh
            .as_ref()
            .ok_or(AiError::EndpointNotSupported)?;
        let url = config
            .revoke_url
            .as_deref()
            .ok_or(AiError::EndpointNotSupported)?;
        let Some(cache) = self.access_cache().map_err(crate::text::transport_error)? else {
            return self.revoke_token(config, url).await;
        };
        let mut lock = cache.lock().await.map_err(crate::text::transport_error)?;
        let result = async {
            self.revoke_token(config, url).await?;
            cache.forget().await.map_err(crate::text::transport_error)
        }
        .await;
        let _ = lock.release().await;
        result
    }

    async fn revoke_token(&self, config: &RefreshConfig, url: &str) -> AiResult<()> {
        let file = self
            .refresh_file(config)
            .await
            .map_err(crate::text::transport_error)?;
        if let Some(current) = file
            .read(self.initial_refresh_token(config)?)
            .await
            .map_err(crate::text::transport_error)?
        {
            let response = self
                .send_form(
                    url,
                    vec![("token", &current), ("token_type_hint", "refresh_token")],
                )
                .await
                .map_err(crate::text::transport_error)?;
            if response.status() != StatusCode::OK {
                return Err(AiError::ProviderStatus(response.status().as_u16()));
            }
            file.save(None).map_err(crate::text::transport_error)?;
        }
        Ok(())
    }

    async fn refresh(&self, config: &RefreshConfig) -> client::Result<TokenResponse> {
        let file = self.refresh_file(config).await?;
        let current = file
            .read(
                self.initial_refresh_token(config)
                    .map_err(|_| client::Error::Configuration)?,
            )
            .await?
            .ok_or(client::Error::ConnectionNotEstablished)?;
        // 刷新可能在网络中断前已经轮换，先阻止旧令牌被再次使用。
        file.save(None)?;
        let response = self
            .token_request(vec![
                ("grant_type", "refresh_token"),
                ("refresh_token", &current),
            ])
            .await?;
        if !response.successful() {
            if matches!(
                response.status(),
                StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED
            ) && response.json::<serde_json::Value>().is_ok_and(|body| {
                matches!(
                    body["error"].as_str(),
                    Some(
                        "invalid_client"
                            | "invalid_scope"
                            | "unauthorized_client"
                            | "unsupported_grant_type"
                            | "invalid_request"
                    )
                )
            }) {
                file.save(Some(current))?;
            }
            return Err(client::Error::ConnectionNotEstablished);
        }
        let token: TokenResponse = response.json().map_err(|_| client::Error::InvalidRequest)?;
        let next = token.refresh_token.clone().unwrap_or(current);
        if next.trim().is_empty() {
            return Err(client::Error::InvalidRequest);
        }
        file.save(Some(next))?;
        Ok(token)
    }
}

impl RefreshFile {
    async fn read(&self, initial: &str) -> client::Result<Option<String>> {
        let encrypted = match tokio::fs::read_to_string(&self.path).await {
            Ok(encrypted) => encrypted,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Some(initial.to_owned()));
            }
            Err(_) => return Err(client::Error::Configuration),
        };
        let decoded = self
            .cipher
            .decrypt_string(&encrypted)
            .map_err(|_| client::Error::Configuration)?;
        let state: RefreshState =
            serde_json::from_slice(&decoded).map_err(|_| client::Error::Configuration)?;
        if state.identity != self.identity {
            return Err(client::Error::Configuration);
        }
        Ok(state.token)
    }

    fn save(&self, token: Option<String>) -> client::Result<()> {
        let state = RefreshState {
            identity: self.identity.clone(),
            token,
        };
        let raw = serde_json::to_vec(&state).map_err(|_| client::Error::Configuration)?;
        let encrypted = self
            .cipher
            .encrypt_string(&raw)
            .map_err(|_| client::Error::Configuration)?;
        File::replace(&self.path, encrypted.as_bytes()).map_err(|_| client::Error::Configuration)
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
