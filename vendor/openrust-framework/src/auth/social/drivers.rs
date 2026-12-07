use std::{
    collections::{BTreeMap, HashMap},
    fmt,
    future::Future,
    sync::{Arc, RwLock},
};

use ::http::HeaderValue;
use serde::Deserialize;
use serde_json::Value;

use crate::{
    config::social::Social,
    container::Container,
    contracts::{config::Repository, container::Container as _},
    http::{
        HttpFuture,
        client::{Factory, PendingRequest},
    },
    support::ProviderResult,
};

use super::{Email, Error, Provider, flow::TokenResponse};

/// 供应商的授权地址、交换地址及用户资料读取规则。
pub trait Driver: Send + Sync + 'static {
    fn authorize_url(&self) -> String;
    fn token_url(&self) -> String;
    fn scopes(&self) -> &[&str];
    fn user(&self, tokens: &Tokens<'_>) -> impl Future<Output = Result<Profile, Error>> + Send;
}

pub(super) trait ErasedDriver: Send + Sync {
    fn authorize_url(&self) -> String;
    fn token_url(&self) -> String;
    fn scopes(&self) -> &[&str];
    fn user<'a>(&'a self, tokens: &'a Tokens<'_>) -> HttpFuture<'a, Result<Profile, Error>>;
}

impl<D: Driver> ErasedDriver for D {
    fn authorize_url(&self) -> String {
        Driver::authorize_url(self)
    }
    fn token_url(&self) -> String {
        Driver::token_url(self)
    }
    fn scopes(&self) -> &[&str] {
        Driver::scopes(self)
    }
    fn user<'a>(&'a self, tokens: &'a Tokens<'_>) -> HttpFuture<'a, Result<Profile, Error>> {
        Box::pin(Driver::user(self, tokens))
    }
}

type DriverFactory = Box<dyn FnOnce(&dyn Repository) -> Arc<dyn ErasedDriver> + Send + Sync>;

/// 应用启动时按最终配置构造驱动。后登记的同名工厂优先。
#[derive(Default)]
pub struct Drivers(BTreeMap<Provider, DriverFactory>);

impl fmt::Debug for Drivers {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Drivers")
            .field("providers", &self.0.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl Drivers {
    pub fn extend<D, F>(&mut self, name: impl Into<Provider>, factory: F) -> &mut Self
    where
        D: Driver,
        F: FnOnce(&dyn Repository) -> D + Send + Sync + 'static,
    {
        self.0.insert(
            name.into(),
            Box::new(move |config| Arc::new(factory(config))),
        );
        self
    }

    pub(crate) fn install(self, container: &Container) -> ProviderResult {
        let registered = container.make::<Registered>()?;
        let config = container.config()?;
        let drivers: Vec<_> = self
            .0
            .into_iter()
            .map(|(name, factory)| (name, factory(config.as_ref())))
            .collect();
        registered
            .0
            .write()
            .expect("第三方登录驱动锁已损坏")
            .extend(drivers);
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct Registered(RwLock<HashMap<Provider, Arc<dyn ErasedDriver>>>);

impl Registered {
    pub(super) fn get(&self, provider: &Provider) -> Option<Arc<dyn ErasedDriver>> {
        self.0
            .read()
            .expect("第三方登录驱动锁已损坏")
            .get(provider)
            .cloned()
    }
}

pub(crate) fn register(container: &Container) -> ProviderResult {
    container.singleton::<Registered, _>(|_| Ok(Arc::default()))?;
    Ok(())
}

/// 用户资料载荷，`id` 由供应商提供且必须存在。
#[derive(Debug, Clone, Default)]
pub struct Profile {
    pub id: String,
    pub name: Option<String>,
    pub nickname: Option<String>,
    pub email: Option<Email>,
    pub avatar: Option<String>,
    pub raw: Value,
}

/// 驱动读取用户资料时可借用本次交换得到的访问令牌。
pub struct Tokens<'a> {
    pub(super) response: &'a TokenResponse,
    pub(super) http: &'a Factory,
    pub(super) client_id: &'a str,
}

impl fmt::Debug for Tokens<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Tokens").finish_non_exhaustive()
    }
}

impl Tokens<'_> {
    #[must_use]
    pub fn access_token(&self) -> &str {
        &self.response.access_token
    }

    /// 读取经直接 HTTPS 令牌交换取得的 ID Token，并核对应用的 audience。
    /// 自定义驱动须按供应商契约校验 issuer。
    pub fn id_token(&self) -> Result<Value, Error> {
        use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};

        let token = self.response.id_token()?;
        let mut parts = token.split('.');
        let claims = parts.nth(1).ok_or_else(super::oidc::invalid_token)?;
        if parts.next().is_none() || parts.next().is_some() {
            return Err(super::oidc::invalid_token());
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(claims)
            .map_err(|_| super::oidc::invalid_token())?;
        let claims: Value =
            serde_json::from_slice(&bytes).map_err(|_| super::oidc::invalid_token())?;
        let audience_matches = match claims.get("aud") {
            Some(Value::String(audience)) => audience == self.client_id,
            Some(Value::Array(audiences)) => audiences
                .iter()
                .any(|audience| audience.as_str() == Some(self.client_id)),
            _ => false,
        };
        if !audience_matches {
            return Err(super::oidc::invalid_token());
        }
        Ok(claims)
    }

    pub async fn user_info(&self, url: impl Into<String>) -> Result<Profile, Error> {
        let url = url.into();
        let claims: Value = json(self.request(), &url).await?;
        if !claims.is_object() {
            return Err(Error::Provider("用户资料必须为 JSON 对象".into()));
        }
        Ok(Profile {
            id: identifier(&claims, "sub").unwrap_or_default(),
            name: string(&claims, "name"),
            nickname: string(&claims, "preferred_username"),
            email: string(&claims, "email").map(|address| Email {
                address,
                verified: claims.get("email_verified").and_then(Value::as_bool) == Some(true),
            }),
            avatar: string(&claims, "picture"),
            raw: claims,
        })
    }

    fn request(&self) -> PendingRequest {
        self.http
            .pending_request()
            .with_token(self.access_token())
            .accept_json()
            .without_redirecting()
            .redact_payload()
    }
}

pub(super) struct GitHub {
    web: String,
    api: String,
    user_agent: String,
}

impl GitHub {
    pub(super) fn configured(config: &dyn Repository, social: &Social) -> Self {
        let web = social.github_url.trim_end_matches('/').to_owned();
        let api = if web == "https://github.com" {
            "https://api.github.com".to_owned()
        } else {
            format!("{web}/api/v3")
        };
        let user_agent = config
            .get("app.name")
            .and_then(|value| {
                value
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "OpenRust".into());
        Self {
            web,
            api,
            user_agent,
        }
    }
}

impl Driver for GitHub {
    fn authorize_url(&self) -> String {
        format!("{}/login/oauth/authorize", self.web)
    }
    fn token_url(&self) -> String {
        format!("{}/login/oauth/access_token", self.web)
    }
    fn scopes(&self) -> &[&str] {
        &["read:user", "user:email"]
    }

    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, Error> {
        #[derive(Deserialize)]
        struct Address {
            email: String,
            primary: bool,
            verified: bool,
        }

        let request = || {
            tokens
                .request()
                .accept(HeaderValue::from_static("application/vnd.github+json"))
                .with_user_agent(&self.user_agent)
        };
        let raw: Value = json(request(), &format!("{}/user", self.api)).await?;
        let id = identifier(&raw, "id")
            .ok_or_else(|| Error::Provider("GitHub 用户资料缺少 ID".into()))?;
        let emails: Vec<Address> = json(request(), &format!("{}/user/emails", self.api))
            .await
            .unwrap_or_default();
        let email = emails
            .into_iter()
            .find(|email| email.primary)
            .map(|email| Email {
                address: email.email,
                verified: email.verified,
            })
            .or_else(|| {
                string(&raw, "email").map(|address| Email {
                    address,
                    verified: false,
                })
            });
        Ok(Profile {
            id,
            name: string(&raw, "name"),
            nickname: string(&raw, "login"),
            email,
            avatar: string(&raw, "avatar_url"),
            raw,
        })
    }
}

async fn json<T: serde::de::DeserializeOwned>(
    request: PendingRequest,
    url: &str,
) -> Result<T, Error> {
    super::flow::endpoint(url)?;
    let response = request
        .get(url)
        .await
        .map_err(|_| Error::Provider("无法读取供应商用户资料".into()))?;
    if !response.successful() {
        return Err(Error::Provider(format!(
            "用户资料请求返回 HTTP {}",
            response.status().as_u16()
        )));
    }
    response
        .json()
        .map_err(|_| Error::Provider("供应商用户资料无法解析".into()))
}

fn identifier(value: &Value, name: &str) -> Option<String> {
    match value.get(name)? {
        Value::String(id) => Some(id.clone()),
        Value::Number(id) => Some(id.to_string()),
        _ => None,
    }
}

pub(super) fn string(value: &Value, name: &str) -> Option<String> {
    value.get(name)?.as_str().map(str::to_owned)
}
