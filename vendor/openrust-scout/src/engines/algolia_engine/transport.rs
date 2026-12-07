use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use openrust::{
    http::{
        HeaderMap, Method, StatusCode, Uri,
        client::{Error as HttpError, Http, Response, RetryAfter},
    },
    support::Arr,
};
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};

use crate::{Error, Result};

const HOST_TTL: Duration = Duration::from_secs(300);

#[derive(Default, Deserialize)]
pub(super) struct Settings {
    pub id: Option<String>,
    pub secret: Option<String>,
    pub base_url: Option<String>,
    pub fallback_urls: Option<Vec<String>>,
    pub connect_timeout: Option<u64>,
    pub read_timeout: Option<u64>,
    pub write_timeout: Option<u64>,
    pub max_rate_limit_retries: Option<u64>,
    pub batch_size: Option<usize>,
}

#[derive(Clone, Copy)]
pub(super) enum Operation {
    Read,
    Write,
}

#[derive(Default)]
struct HostState {
    down_since: Option<Instant>,
    timeouts: u32,
}

struct Host {
    url: String,
    state: Mutex<HostState>,
}

impl Host {
    fn new(url: String) -> Self {
        Self {
            url,
            state: Mutex::default(),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, HostState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn available(&self) -> bool {
        let mut state = self.state();
        if state
            .down_since
            .is_some_and(|since| since.elapsed() >= HOST_TTL)
        {
            *state = HostState::default();
        }
        state.down_since.is_none()
    }
}

pub(super) struct Transport {
    headers: HeaderMap,
    hosts: Vec<Host>,
    custom_endpoint: bool,
    connect_timeout: Duration,
    read_timeout: Duration,
    write_timeout: Duration,
    max_rate_limit_retries: u64,
}

impl Transport {
    pub(super) fn configured(settings: Settings) -> Result<Self> {
        let id = settings
            .id
            .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric()))
            .ok_or_else(|| {
                Error::InvalidConfiguration("Algolia 需要有效的 ALGOLIA_APP_ID".into())
            })?;
        let secret = settings
            .secret
            .filter(|secret| !secret.trim().is_empty())
            .ok_or_else(|| Error::InvalidConfiguration("Algolia 需要 ALGOLIA_SECRET".into()))?;
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-algolia-application-id",
            id.parse().map_err(|_| invalid_header())?,
        );
        headers
            .entry("x-algolia-api-key")
            .or_insert(secret.parse().map_err(|_| invalid_header())?)
            .set_sensitive(true);

        let custom_endpoint = settings.base_url.is_some();
        let mut urls = match settings.base_url {
            Some(base) => vec![checked_url(&base)?],
            None => vec![
                format!("https://{id}-dsn.algolia.net"),
                format!("https://{id}.algolia.net"),
            ],
        };
        let fallbacks = match settings.fallback_urls {
            Some(configured) => configured
                .iter()
                .map(|url| checked_url(url))
                .collect::<Result<_>>()?,
            None if custom_endpoint => Vec::new(),
            None => {
                let candidates = json!(
                    (1..=3)
                        .map(|n| format!("https://{id}-{n}.algolianet.com"))
                        .collect::<Vec<_>>()
                );
                Arr::shuffle(&candidates)
                    .map_err(|_| {
                        Error::InvalidConfiguration("Algolia 备用主机随机排序失败".into())
                    })?
                    .into_iter()
                    .map(|url| url.as_str().expect("备用主机使用字符串构造").to_owned())
                    .collect()
            }
        };
        for url in fallbacks {
            if !urls.contains(&url) {
                urls.push(url);
            }
        }
        Ok(Self {
            headers,
            hosts: urls.into_iter().map(Host::new).collect(),
            custom_endpoint,
            connect_timeout: timeout("connect_timeout", settings.connect_timeout, 2)?,
            read_timeout: timeout("read_timeout", settings.read_timeout, 5)?,
            write_timeout: timeout("write_timeout", settings.write_timeout, 30)?,
            max_rate_limit_retries: settings.max_rate_limit_retries.unwrap_or(3),
        })
    }

    fn hosts_for(&self, operation: Operation) -> Vec<&Host> {
        let primary = usize::from(!self.custom_endpoint && matches!(operation, Operation::Write));
        let fallback_start = if self.custom_endpoint { 1 } else { 2 };
        let hosts = std::iter::once(&self.hosts[primary]).chain(&self.hosts[fallback_start..]);
        let available = hosts
            .clone()
            .filter(|host| host.available())
            .collect::<Vec<_>>();
        if !available.is_empty() {
            return available;
        }
        hosts
            .inspect(|host| *host.state() = HostState::default())
            .collect()
    }

    pub(super) async fn request(
        &self,
        operation: Operation,
        name: &str,
        suffix: &str,
        method: Method,
        body: &Json,
    ) -> Result<Option<Response>> {
        if name.is_empty() || matches!(name, "." | "..") {
            return Err(Error::InvalidConfiguration("Algolia 索引名称无效".into()));
        }
        let timeout = match operation {
            Operation::Read => self.read_timeout,
            Operation::Write => self.write_timeout,
        };
        let hosts = self.hosts_for(operation);
        let mut remaining = self.max_rate_limit_retries;
        let mut last_error = None;
        for host in hosts {
            let connect_timeout = self
                .connect_timeout
                .saturating_mul(host.state().timeouts.saturating_add(1));
            let url = format!("{}/1/indexes/{{index}}{suffix}", host.url);
            let attempt = loop {
                let request = Http::accept_json()
                    .map_err(openrust::Error::from)?
                    .without_redirecting()
                    .with_headers(self.headers.clone())
                    .connect_timeout(connect_timeout)
                    .timeout(timeout)
                    .with_url_parameters(Map::from_iter([("index".into(), json!(name))]));
                let result = match method {
                    Method::POST if !body.is_null() => request.post(&url, body).await,
                    Method::PUT => request.put(&url, body).await,
                    _ => request.send(method.clone(), &url).await,
                };
                match result {
                    Ok(response)
                        if response.status() == StatusCode::TOO_MANY_REQUESTS && remaining > 0 =>
                    {
                        remaining -= 1;
                        let wait = match response
                            .header("retry-after")
                            .and_then(RetryAfter::from_header)
                        {
                            Some(RetryAfter::Seconds(seconds)) if seconds > 0 => {
                                seconds.min(u64::from(u32::MAX))
                            }
                            _ => 1,
                        };
                        tokio::time::sleep(Duration::from_secs(wait)).await;
                    }
                    result => break result,
                }
            };
            let error = match attempt {
                Ok(response)
                    if response.status().is_informational()
                        || response.status().is_server_error() =>
                {
                    host.state().down_since = Some(Instant::now());
                    HttpError::RequestFailed(Box::new(response))
                }
                Ok(response) if response.status() == StatusCode::NOT_FOUND => {
                    return Ok(None);
                }
                Ok(response) if response.successful() => {
                    *host.state() = HostState::default();
                    return Ok(Some(response));
                }
                Ok(response) => {
                    return Err(openrust::Error::from(HttpError::RequestFailed(Box::new(
                        response,
                    )))
                    .into());
                }
                Err(error @ HttpError::Timeout) => {
                    let mut state = host.state();
                    state.timeouts = state.timeouts.saturating_add(1);
                    error
                }
                Err(
                    error @ (HttpError::Connection
                    | HttpError::ConnectionNotEstablished
                    | HttpError::ResponseBody(_)),
                ) => {
                    host.state().down_since = Some(Instant::now());
                    error
                }
                Err(error) => return Err(openrust::Error::from(error).into()),
            };
            last_error = Some(error);
        }
        Err(openrust::Error::from(last_error.expect("Algolia 始终至少配置一个主机")).into())
    }
}

fn invalid_header() -> Error {
    Error::InvalidConfiguration("Algolia 凭据包含无效的 HTTP 标头字符".into())
}

fn checked_url(url: &str) -> Result<String> {
    let invalid = || Error::InvalidConfiguration("Algolia 服务地址无效".into());
    let uri: Uri = url.parse().map_err(|_| invalid())?;
    if !matches!(uri.scheme_str(), Some("http" | "https"))
        || uri.host().is_none()
        || uri
            .authority()
            .is_some_and(|value| value.as_str().contains('@'))
        || uri.query().is_some()
        || url.contains(['#', '{', '}'])
    {
        return Err(invalid());
    }
    Ok(url.trim_end_matches('/').to_owned())
}

fn timeout(name: &str, seconds: Option<u64>, default: u64) -> Result<Duration> {
    match seconds {
        Some(0) => Err(Error::InvalidConfiguration(format!(
            "Algolia {name} 须大于零"
        ))),
        seconds => Ok(Duration::from_secs(seconds.unwrap_or(default))),
    }
}
