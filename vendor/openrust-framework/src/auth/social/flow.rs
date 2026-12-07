use std::{collections::HashMap, fmt, sync::Arc};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use subtle::ConstantTimeEq as _;

use crate::{
    config::{
        Environment,
        social::{Credentials, Social},
    },
    container::Container,
    contracts::{container::Container as _, session::Session as _},
    http::{RedirectResponse, StatusCode, client::Factory},
    support::{
        Date, Str,
        facades::{Redirect, Request, current_container},
    },
};

use super::{
    Provider, Token, Tokens, User,
    drivers::{ErasedDriver, GitHub, Registered},
    fake,
    oidc::Oidc,
};

const RESERVED: [&str; 7] = [
    "client_id",
    "redirect_uri",
    "response_type",
    "scope",
    "state",
    "code_challenge",
    "code_challenge_method",
];

#[derive(Debug)]
pub enum Error {
    NotConfigured(Provider),
    UnknownProvider(Provider),
    Denied,
    InvalidState,
    Provider(String),
    Unavailable,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NotConfigured(_) | Self::UnknownProvider(_) => "未找到",
            Self::Denied => "登录已取消",
            Self::InvalidState => "登录已过期，请重新登录",
            Self::Provider(message) => message,
            Self::Unavailable => "第三方登录需要 Web 会话和有效的应用配置",
        })
    }
}

impl std::error::Error for Error {}

inventory::submit! { crate::errors::__Status { of: |error| {
    Some(match error.downcast_ref::<Error>()? {
        Error::NotConfigured(_) | Error::UnknownProvider(_) => StatusCode::NOT_FOUND,
        Error::Denied | Error::InvalidState => StatusCode::FORBIDDEN,
        Error::Provider(_) => StatusCode::BAD_GATEWAY,
        Error::Unavailable => StatusCode::INTERNAL_SERVER_ERROR,
    })
} } }

/// 使用驱动的默认范围开始授权。
pub fn redirect(name: impl Into<Provider>) -> crate::Result<RedirectResponse> {
    provider(name).redirect()
}

pub fn provider(name: impl Into<Provider>) -> PendingRedirect {
    PendingRedirect {
        provider: name.into(),
        scopes: Vec::new(),
        parameters: Vec::new(),
    }
}

#[derive(Debug, Clone)]
#[must_use = "应返回生成的授权跳转响应"]
pub struct PendingRedirect {
    provider: Provider,
    scopes: Vec<String>,
    parameters: Vec<(String, String)>,
}

impl PendingRedirect {
    pub fn scopes(mut self, scopes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.scopes.extend(scopes.into_iter().map(Into::into));
        self
    }

    /// 添加额外授权参数。覆盖 OAuth 保留参数会触发 panic。
    #[track_caller]
    pub fn with(
        mut self,
        parameters: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
    ) -> Self {
        for (key, value) in parameters {
            let key = key.into();
            assert!(
                !RESERVED.contains(&key.as_str()),
                "第三方登录保留参数 `{key}`"
            );
            self.parameters.push((key, value.into()));
        }
        self
    }

    pub fn redirect(self) -> crate::Result<RedirectResponse> {
        let owner = current_container().ok_or(Error::Unavailable)?;
        let custom = registered_driver(&owner, &self.provider)?;
        if let Some(fake) = fake::active(&owner)? {
            let mut url = endpoint("https://social.fake")?;
            url.path_segments_mut()
                .map_err(|_| Error::Unavailable)?
                .extend([self.provider.as_str(), "authorize"]);
            let response = Redirect::away(url.as_str(), Default::default())?;
            let response = match Request::instance() {
                Ok(request) => request.with(|request| response.for_external_navigation(request))?,
                Err(_) => response,
            };
            fake.record_redirect(self.provider);
            return Ok(response);
        }
        let (driver, credentials) = configured(&owner, &self.provider, custom)?;
        let callback_url = if let Some(callback) = &credentials.redirect {
            endpoint(&crate::url::to(callback))?.into()
        } else {
            let mut callback = endpoint(&crate::url::to("/auth"))?;
            callback
                .path_segments_mut()
                .map_err(|_| Error::Unavailable)?
                .extend([self.provider.as_str(), "callback"]);
            callback.into()
        };
        let login = PendingLogin {
            state: Str::random(40),
            verifier: Str::random(64),
            callback_url,
        };
        let mut scopes = Vec::new();
        for scope in driver
            .scopes()
            .iter()
            .copied()
            .chain(self.scopes.iter().map(String::as_str))
        {
            if !scopes.contains(&scope) {
                scopes.push(scope);
            }
        }
        let challenge = URL_SAFE_NO_PAD.encode(aws_lc_rs::digest::digest(
            &aws_lc_rs::digest::SHA256,
            login.verifier.as_bytes(),
        ));
        let mut authorization = endpoint(&driver.authorize_url())?;
        if authorization
            .query_pairs()
            .any(|(key, _)| RESERVED.contains(&key.as_ref()))
        {
            return Err(Error::Provider("授权端点含有 OAuth 保留参数".into()).into());
        }
        authorization
            .query_pairs_mut()
            .append_pair("client_id", &credentials.client_id)
            .append_pair("redirect_uri", &login.callback_url)
            .append_pair("response_type", "code")
            .append_pair("scope", &scopes.join(" "))
            .append_pair("state", &login.state)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256")
            .extend_pairs(&self.parameters);
        let response = Redirect::away(authorization.as_str(), Default::default())?;
        let value = serde_json::to_value(login)?;
        Request::instance()?
            .with_mut(|request| {
                request
                    .session_mut()
                    .map_err(|_| Error::Unavailable)?
                    .put(&session_key(&self.provider), value)
                    .map_err(|_| Error::Unavailable)?;
                Ok::<_, Error>(response.for_external_navigation(request))
            })?
            .map_err(Into::into)
    }
}

/// 消费回调后的授权状态并从供应商读取身份。
pub async fn user(name: impl Into<Provider>) -> Result<User, Error> {
    let name = name.into();
    let owner = current_container().ok_or(Error::Unavailable)?;
    let custom = registered_driver(&owner, &name)?;
    if let Some(fake) = fake::active(&owner)? {
        return fake.user(&name);
    }
    let (driver, credentials) = configured(&owner, &name, custom)?;
    let (login, code) = callback(&name)?;
    let http = owner.make::<Factory>().map_err(|_| Error::Unavailable)?;
    let response = exchange(driver.as_ref(), &credentials, &login, &code, &http).await?;
    let profile = driver
        .user(&Tokens {
            response: &response,
            http: &http,
            client_id: &credentials.client_id,
        })
        .await?;
    if profile.id.is_empty() {
        return Err(Error::Provider("供应商用户资料缺少 ID".into()));
    }
    Ok(User {
        provider: name,
        id: profile.id,
        name: profile.name,
        nickname: profile.nickname,
        email: profile.email,
        avatar: profile.avatar,
        raw: profile.raw,
        token: response.into_token(),
    })
}

fn registered_driver(
    owner: &Container,
    name: &Provider,
) -> Result<Option<Arc<dyn ErasedDriver>>, Error> {
    let registered = owner.make::<Registered>().map_err(|_| Error::Unavailable)?;
    let driver = registered.get(name);
    if driver.is_none() && !matches!(name.as_str(), "github" | "google" | "microsoft") {
        return Err(Error::UnknownProvider(name.clone()));
    }
    Ok(driver)
}

fn configured(
    owner: &Container,
    name: &Provider,
    driver: Option<Arc<dyn ErasedDriver>>,
) -> Result<(Arc<dyn ErasedDriver>, Credentials), Error> {
    let config = owner.config().map_err(|_| Error::Unavailable)?;
    let social = match config.get("social") {
        Some(value) => serde_json::from_value(value).map_err(|_| Error::Unavailable)?,
        None => Social::from_env(
            owner
                .make::<Environment>()
                .map_err(|_| Error::Unavailable)?
                .as_ref(),
        ),
    };
    let credentials = social
        .client(name.as_str())
        .filter(|client| !client.client_id.is_empty() && !client.client_secret.is_empty())
        .cloned()
        .ok_or_else(|| Error::NotConfigured(name.clone()))?;
    let driver = match (driver, name.as_str()) {
        (Some(driver), _) => driver,
        (None, "github") => Arc::new(GitHub::configured(config.as_ref(), &social)),
        (None, "google") => Arc::new(Oidc::Google),
        (None, "microsoft") => Arc::new(Oidc::microsoft(social.microsoft_tenant)?),
        _ => return Err(Error::UnknownProvider(name.clone())),
    };
    Ok((driver, credentials))
}

#[derive(Serialize, Deserialize)]
struct PendingLogin {
    state: String,
    verifier: String,
    callback_url: String,
}

fn session_key(name: &Provider) -> String {
    format!("social.{}", URL_SAFE_NO_PAD.encode(name.as_str()))
}

fn callback(name: &Provider) -> Result<(PendingLogin, String), Error> {
    let request = Request::instance().map_err(|_| Error::Unavailable)?;
    let (login, query) = request
        .with_mut(|request| {
            let login = request
                .session_mut()
                .map_err(|_| Error::Unavailable)?
                .pull(&session_key(name));
            let query =
                url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes());
            let mut fields = HashMap::new();
            for (key, value) in query {
                if matches!(key.as_ref(), "code" | "state" | "error")
                    && fields
                        .insert(key.into_owned(), value.into_owned())
                        .is_some()
                {
                    return Err(Error::InvalidState);
                }
            }
            Ok::<_, Error>((login, fields))
        })
        .map_err(|_| Error::Unavailable)??;
    match query.get("error").map(String::as_str) {
        Some("access_denied") => return Err(Error::Denied),
        Some(_) => return Err(Error::Provider("供应商拒绝授权".into())),
        None => {}
    }
    let login: PendingLogin = login
        .and_then(|value| serde_json::from_value(value).ok())
        .ok_or(Error::InvalidState)?;
    let state = query.get("state").ok_or(Error::InvalidState)?;
    if !bool::from(login.state.as_bytes().ct_eq(state.as_bytes())) {
        return Err(Error::InvalidState);
    }
    let code = query
        .get("code")
        .filter(|code| !code.is_empty())
        .ok_or(Error::InvalidState)?;
    Ok((login, code.clone()))
}

pub(super) fn endpoint(value: &str) -> Result<url::Url, Error> {
    crate::routing::valid_http_url(value)
        .map_err(|_| Error::Provider("供应商端点或回调地址无效".into()))
}

async fn exchange(
    driver: &dyn ErasedDriver,
    credentials: &Credentials,
    login: &PendingLogin,
    code: &str,
    http: &Factory,
) -> Result<TokenResponse, Error> {
    let url = endpoint(&driver.token_url())?;
    let response = http
        .pending_request()
        .without_redirecting()
        .redact_payload()
        .accept_json()
        .as_form()
        .post(
            url.as_str(),
            &[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", login.callback_url.as_str()),
                ("client_id", credentials.client_id.as_str()),
                ("client_secret", credentials.client_secret.as_str()),
                ("code_verifier", login.verifier.as_str()),
            ],
        )
        .await
        .map_err(|_| Error::Provider("无法访问供应商令牌端点".into()))?;
    let body: Value = response.json().unwrap_or_default();
    if !response.successful() || body.get("error").is_some() {
        return Err(Error::Provider(format!(
            "令牌交换失败，HTTP {}",
            response.status().as_u16()
        )));
    }
    let mut token: TokenResponse = serde_json::from_value(body)
        .map_err(|_| Error::Provider("供应商令牌响应无法解析".into()))?;
    if token.access_token.is_empty() {
        return Err(Error::Provider("供应商未返回有效的访问令牌".into()));
    }
    token.https_exchange = url.scheme() == "https";
    Ok(token)
}

#[derive(Deserialize)]
pub(super) struct TokenResponse {
    pub(super) access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    scope: Option<String>,
    id_token: Option<String>,
    #[serde(skip)]
    https_exchange: bool,
}

impl TokenResponse {
    pub(super) fn id_token(&self) -> Result<&str, Error> {
        if !self.https_exchange {
            return Err(super::oidc::invalid_token());
        }
        self.id_token
            .as_deref()
            .ok_or_else(super::oidc::invalid_token)
    }

    fn into_token(self) -> Token {
        let expires_at = self.expires_in.and_then(|seconds| {
            Date::now(None)
                .ok()?
                .as_date_time()
                .timestamp()
                .checked_add(jiff::SignedDuration::from_secs(seconds))
                .ok()
        });
        let scopes = self
            .scope
            .as_deref()
            .unwrap_or_default()
            .split([' ', ','])
            .filter(|scope| !scope.is_empty())
            .map(str::to_owned)
            .collect();
        Token {
            access: self.access_token,
            refresh: self.refresh_token,
            expires_at,
            scopes,
        }
    }
}
