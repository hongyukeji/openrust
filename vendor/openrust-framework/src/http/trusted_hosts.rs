use std::{future::Future, sync::Arc};

use pcre2::bytes::{Regex, RegexBuilder};

use crate::{config::ConfigError, contracts::config::Repository};

use super::{HttpError, HttpFuture, Request, proxy::parse_authority};

type Resolver = dyn Fn() -> HttpFuture<'static, Result<Vec<String>, ConfigError>> + Send + Sync;

/// 默认信任应用域名及其子域；显式名单不解释为正则表达式。
#[derive(Clone, Debug, Default)]
pub struct TrustHosts {
    names: Option<Vec<String>>,
}

impl TrustHosts {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn only(hosts: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            names: Some(
                hosts
                    .into_iter()
                    .map(|name| name.into().to_ascii_lowercase())
                    .collect(),
            ),
        }
    }

    pub(crate) fn uses_default(&self) -> bool {
        self.names.is_none()
    }

    pub(crate) fn check(&self, request: &Request, app_url: Option<&str>) -> Result<(), HttpError> {
        let host_headers = request.headers().get_all(http::header::HOST);
        let mut headers = host_headers.iter();
        if let Some(value) = headers.next() {
            if headers.next().is_some() {
                return Err(HttpError::InvalidRequest);
            }
            parse_authority(value.to_str().map_err(|_| HttpError::InvalidRequest)?)?;
        }
        let host = request.get_host()?;
        let subdomain = |parent: &str| {
            !parent.is_empty()
                && host
                    .strip_suffix(parent)
                    .and_then(|prefix| prefix.strip_suffix('.'))
                    .is_some_and(|prefix| !prefix.is_empty())
        };
        let allowed = match &self.names {
            Some(names) => names.iter().any(|name| {
                name == "*" || name == &host || name.strip_prefix("*.").is_some_and(subdomain)
            }),
            None => app_url
                .and_then(|url| url::Url::parse(url).ok())
                .is_some_and(|url| {
                    url.host_str()
                        .is_some_and(|parent| host == parent || subdomain(parent))
                }),
        };
        allowed.then_some(()).ok_or(HttpError::InvalidRequest)
    }
}

impl crate::contracts::http::Middleware for TrustHosts {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: super::BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<super::Response, HttpError>> {
        Box::pin(async move {
            use crate::support::facades::Config;
            let env = Config::get("app.env")?;
            if !matches!(
                env.as_ref().and_then(|value| value.as_str()),
                Some("local" | "testing")
            ) {
                let url = Config::get("app.url")?;
                self.check(request, url.as_ref().and_then(|value| value.as_str()))?;
            }
            Ok(next.run(request).await)
        })
    }
}

#[derive(Clone)]
enum Source {
    ApplicationUrl { laravel_cloud: bool },
    Patterns(Arc<[Regex]>),
    Resolver(Arc<Resolver>),
}

#[derive(Clone)]
pub(crate) struct TrustedHosts {
    source: Source,
    allow_subdomains: bool,
    application_pattern: Option<Regex>,
}

impl TrustedHosts {
    pub(crate) fn application_url(laravel_cloud: bool) -> Self {
        Self {
            source: Source::ApplicationUrl { laravel_cloud },
            allow_subdomains: true,
            application_pattern: None,
        }
    }

    pub(crate) fn new(at: &[&str], subdomains: bool) -> Result<Self, ConfigError> {
        Ok(Self {
            source: Source::Patterns(compile_patterns(at.iter().copied())?),
            allow_subdomains: subdomains,
            application_pattern: None,
        })
    }

    pub(crate) fn using<Fut>(at: impl Fn() -> Fut + Send + Sync + 'static, subdomains: bool) -> Self
    where
        Fut: Future<Output = Result<Vec<String>, ConfigError>> + Send + 'static,
    {
        Self {
            source: Source::Resolver(Arc::new(move || Box::pin(at()))),
            allow_subdomains: subdomains,
            application_pattern: None,
        }
    }

    pub(crate) fn configure(&mut self, config: &dyn Repository) -> Result<(), ConfigError> {
        if self.allow_subdomains
            && let Some(value) = config.get("app.url")
            && let Some(url) = value.as_str().and_then(|url| url::Url::parse(url).ok())
            && let Some(host) = url.host_str()
        {
            self.application_pattern =
                Some(compile(&format!(r"^(.+\.)?{}$", regex::escape(host)))?);
        }
        Ok(())
    }

    pub(crate) async fn snapshot(&self) -> Result<HostSnapshot, HttpError> {
        let patterns = match &self.source {
            Source::ApplicationUrl { .. } => Arc::from([]),
            Source::Patterns(patterns) => patterns.clone(),
            Source::Resolver(resolver) => {
                let names = resolver().await?;
                compile_patterns(names.iter().map(String::as_str))?
            }
        };
        Ok(HostSnapshot {
            patterns,
            application_pattern: self.application_pattern.clone(),
            default_policy: match self.source {
                Source::ApplicationUrl { laravel_cloud } => Some(laravel_cloud),
                _ => None,
            },
        })
    }
}

pub(crate) struct HostSnapshot {
    patterns: Arc<[Regex]>,
    application_pattern: Option<Regex>,
    default_policy: Option<bool>,
}

impl HostSnapshot {
    pub(crate) fn check_request(&self, request: &Request) -> Result<(), HttpError> {
        let effective_host = request.proxy.uri.as_ref().and_then(http::Uri::host);
        if let Some(laravel_cloud) = self.default_policy {
            if laravel_cloud {
                if !request.proxy.forwarded_host {
                    return Ok(());
                }
                let host = effective_host
                    .filter(|_| self.application_pattern.is_some())
                    .ok_or(HttpError::InvalidRequest)?;
                return self.check(host);
            }
            if let Some(host) = effective_host {
                return self.check(host);
            }
            return self.check_incoming(request);
        }
        self.check_incoming(request)?;
        if let Some(host) = effective_host {
            self.check(host)?;
        }
        Ok(())
    }

    fn check_incoming(&self, request: &Request) -> Result<(), HttpError> {
        if self.patterns.is_empty() && self.application_pattern.is_none() {
            return Ok(());
        }
        let host_headers = request.headers().get_all(http::header::HOST);
        let mut values = host_headers.iter();
        if let Some(host) = values.next() {
            if values.next().is_some() {
                return Err(HttpError::InvalidRequest);
            }
            let authority = parse_authority(host.to_str().map_err(|_| HttpError::InvalidRequest)?)?;
            self.check(authority.host())?;
        }
        if let Some(host) = request.parts().uri.host() {
            self.check(host)?;
        } else if !request.headers().contains_key(http::header::HOST) {
            return Err(HttpError::InvalidRequest);
        }
        Ok(())
    }

    fn check(&self, host: &str) -> Result<(), HttpError> {
        if self.patterns.is_empty() && self.application_pattern.is_none() {
            return Ok(());
        }
        for pattern in self.patterns.iter().chain(self.application_pattern.iter()) {
            if pattern.is_match(host.as_bytes()).map_err(internal)? {
                return Ok(());
            }
        }
        Err(HttpError::InvalidRequest)
    }
}

fn compile_patterns<'a>(
    patterns: impl Iterator<Item = &'a str>,
) -> Result<Arc<[Regex]>, ConfigError> {
    patterns
        .filter(|pattern| !pattern.is_empty() && *pattern != "0")
        .map(compile)
        .collect()
}

fn compile(pattern: &str) -> Result<Regex, ConfigError> {
    RegexBuilder::new()
        .caseless(true)
        .build(pattern)
        .map_err(|_| ConfigError::InvalidType {
            key: "trusted hosts".into(),
            expected: "valid PCRE host patterns",
        })
}

fn internal(source: impl std::error::Error + Send + Sync + 'static) -> HttpError {
    HttpError::Internal {
        source: Box::new(source),
    }
}
