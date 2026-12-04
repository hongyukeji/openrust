use std::{
    fmt,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use ::http::HeaderValue;
use cookie_wire::time::{Duration as WireDuration, OffsetDateTime};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

use super::CookieError;

pub(super) const URL_ENCODE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');
const MAX_HEADER_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SameSite {
    Lax,
    Strict,
    None,
}

/// Per-cookie overrides of the configured cookie defaults.
#[derive(Clone, Debug)]
pub struct CookieOptions {
    pub path: Option<String>,
    pub domain: Option<String>,
    pub secure: Option<bool>,
    pub http_only: bool,
    pub raw: bool,
    pub same_site: Option<SameSite>,
    pub partitioned: bool,
}

impl Default for CookieOptions {
    fn default() -> Self {
        Self {
            path: None,
            domain: None,
            secure: None,
            http_only: true,
            raw: false,
            same_site: None,
            partitioned: false,
        }
    }
}

/// An HTTP cookie with its value and attributes.
#[derive(Clone)]
pub struct Cookie {
    name: String,
    value: Option<String>,
    expires: Option<SystemTime>,
    format: WireFormat,
    options: CookieOptions,
    encrypted_header_limit: Option<usize>,
}

#[derive(Clone, Copy)]
enum WireFormat {
    Legacy,
    Native { max_age: Option<i64> },
}

impl fmt::Debug for Cookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cookie").finish_non_exhaustive()
    }
}

impl Cookie {
    /// 创建一个会话 Cookie。
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: Some(value.into()),
            expires: None,
            format: WireFormat::Native { max_age: None },
            options: CookieOptions::default(),
            encrypted_header_limit: None,
        }
    }

    /// 按应用时钟的 UTC 日历计算有效秒数。
    pub fn max_age(mut self, duration: impl Into<jiff::ZonedArithmetic>) -> Self {
        let now =
            crate::support::utc_now_for(crate::support::facades::current_container().as_deref())
                .to_zoned(jiff::tz::TimeZone::UTC);
        let max_age = now.checked_add(duration).map_or(i64::MAX, |later| {
            later
                .timestamp()
                .duration_since(now.timestamp())
                .as_secs()
                .max(0)
        });
        self.format = WireFormat::Native {
            max_age: Some(max_age),
        };
        self
    }

    pub fn expires(mut self, at: impl Into<jiff::Timestamp>) -> Self {
        self.expires = Some(at.into().into());
        if matches!(self.format, WireFormat::Legacy) {
            self.format = WireFormat::Native { max_age: None };
        }
        self
    }

    pub fn forever(mut self) -> Self {
        self.format = WireFormat::Native {
            max_age: Some(400 * 24 * 60 * 60),
        };
        self
    }

    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.options.path = Some(path.into());
        self
    }

    pub fn domain(mut self, domain: impl Into<String>) -> Self {
        self.options.domain = Some(domain.into());
        self
    }

    pub fn secure(mut self, secure: bool) -> Self {
        self.options.secure = Some(secure);
        self
    }

    pub fn http_only(mut self, http_only: bool) -> Self {
        self.options.http_only = http_only;
        self
    }

    pub fn same_site(mut self, same_site: SameSite) -> Self {
        self.options.same_site = Some(same_site);
        self
    }

    pub(crate) fn apply_defaults(&mut self, jar: &super::CookieJar) {
        jar.apply_defaults(&mut self.options);
    }

    pub(crate) fn from_received(
        name: &str,
        value: &str,
        expires: Option<SystemTime>,
        options: CookieOptions,
    ) -> Result<Self, CookieError> {
        let mut cookie = Self::new(name, value);
        cookie.expires = expires;
        cookie.options = options;
        cookie.to_header(false)?;
        Ok(cookie)
    }

    pub(crate) fn try_create(
        name: &str,
        value: Option<&str>,
        expires: Option<SystemTime>,
        options: CookieOptions,
    ) -> Result<Self, CookieError> {
        let cookie = Self {
            name: name.to_owned(),
            value: value.map(str::to_owned),
            expires,
            format: WireFormat::Legacy,
            options,
            encrypted_header_limit: None,
        };
        cookie.to_header(false)?;
        Ok(cookie)
    }

    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn value(&self) -> Option<&str> {
        self.value.as_deref()
    }
    pub fn get_path(&self) -> &str {
        self.options.path.as_deref().unwrap_or("/")
    }
    pub fn get_domain(&self) -> Option<&str> {
        self.options.domain.as_deref()
    }
    pub fn get_secure(&self) -> Option<bool> {
        self.options.secure
    }
    pub fn get_http_only(&self) -> bool {
        self.options.http_only
    }
    pub fn get_same_site(&self) -> Option<SameSite> {
        self.options.same_site
    }
    pub fn partitioned(&self) -> bool {
        self.options.partitioned
    }
    pub fn get_expires(&self) -> Option<SystemTime> {
        self.expires
    }

    pub fn with_value(&self, value: &str) -> Result<Self, CookieError> {
        let mut cookie = self.clone();
        cookie.value = Some(value.into());
        cookie.to_header(false)?;
        Ok(cookie)
    }

    pub(crate) fn with_encrypted_header_limit(mut self, bytes: usize) -> Self {
        self.encrypted_header_limit = Some(bytes);
        self
    }

    pub(super) fn encrypted_header_limit(&self) -> Option<usize> {
        self.encrypted_header_limit
    }

    pub fn to_header(&self, secure_default: bool) -> Result<HeaderValue, CookieError> {
        use fmt::Write as _;

        let name = self.name.as_str();
        let value = self.value.as_deref();
        let options = &self.options;
        if name.is_empty()
            || name == "0"
            || name.len() > MAX_HEADER_BYTES
            || name.bytes().any(|byte| byte.is_ascii_control())
            || (options.raw && name.parse::<::http::HeaderName>().is_err())
            || options.path.as_deref().is_some_and(invalid_attribute)
            || options.domain.as_deref().is_some_and(invalid_attribute)
            || value.is_some_and(|value| {
                value.len() > MAX_HEADER_BYTES || options.raw && invalid_attribute(value)
            })
        {
            return Err(CookieError);
        }
        if let WireFormat::Native { max_age } = self.format {
            return self.native_header(secure_default, max_age);
        }

        let now = cookie_time()?;
        let mut wire = String::new();
        if self.options.raw {
            wire.push_str(&self.name);
        } else {
            wire.extend(utf8_percent_encode(&self.name, URL_ENCODE));
        }
        wire.push('=');
        let expires = if let Some(value) = self.value.as_deref().filter(|value| !value.is_empty()) {
            if self.options.raw {
                wire.push_str(value);
            } else {
                wire.extend(utf8_percent_encode(value, URL_ENCODE));
            }
            self.expires
        } else {
            wire.push_str("deleted");
            Some(
                now.checked_sub(Duration::from_secs(31_536_001))
                    .ok_or(CookieError)?,
            )
        };
        if let Some(expires) = expires {
            let age = expires.duration_since(now).unwrap_or_default().as_secs();
            write!(
                wire,
                "; expires={}; Max-Age={age}",
                httpdate::fmt_http_date(expires)
            )
            .map_err(|_| CookieError)?;
        }
        write!(wire, "; path={}", self.get_path()).map_err(|_| CookieError)?;
        if let Some(domain) = self.get_domain() {
            write!(wire, "; domain={domain}").map_err(|_| CookieError)?;
        }
        if self.get_secure().unwrap_or(secure_default) {
            wire.push_str("; secure");
        }
        if self.get_http_only() {
            wire.push_str("; httponly");
        }
        match self.get_same_site() {
            Some(SameSite::Lax) => wire.push_str("; samesite=lax"),
            Some(SameSite::Strict) => wire.push_str("; samesite=strict"),
            Some(SameSite::None) => wire.push_str("; samesite=none"),
            None => {}
        }
        if self.options.partitioned {
            wire.push_str("; partitioned");
        }
        sensitive_header(&wire)
    }

    fn native_header(
        &self,
        secure_default: bool,
        max_age: Option<i64>,
    ) -> Result<HeaderValue, CookieError> {
        let mut wire = cookie_wire::Cookie::new(&self.name, self.value.as_deref().unwrap_or(""));
        wire.set_path(self.get_path());
        if let Some(domain) = self.get_domain() {
            wire.set_domain(domain);
        }
        wire.set_secure(self.get_secure().unwrap_or(secure_default));
        wire.set_http_only(self.get_http_only());
        wire.set_same_site(self.get_same_site().map(|value| match value {
            SameSite::Lax => cookie_wire::SameSite::Lax,
            SameSite::Strict => cookie_wire::SameSite::Strict,
            SameSite::None => cookie_wire::SameSite::None,
        }));
        wire.set_partitioned(self.partitioned());
        wire.set_max_age(max_age.map(WireDuration::seconds));
        if let Some(expires) = self.expires {
            let timestamp = jiff::Timestamp::try_from(expires).map_err(|_| CookieError)?;
            wire.set_expires(
                OffsetDateTime::from_unix_timestamp(timestamp.as_second())
                    .unwrap_or(OffsetDateTime::UNIX_EPOCH),
            );
        }
        if self.value.is_none() {
            wire.make_removal();
        }
        sensitive_header(&wire.encoded().to_string())
    }
}

impl<N: Into<String>, V: Into<String>> From<(N, V)> for Cookie {
    fn from((name, value): (N, V)) -> Self {
        Self::new(name, value)
    }
}

/// 指定要删除的 Cookie，保留其路径和域。
#[derive(Debug, Clone)]
pub struct Removal(Cookie);

impl From<Cookie> for Removal {
    fn from(mut cookie: Cookie) -> Self {
        cookie.value = None;
        cookie.format = WireFormat::Native { max_age: None };
        Self(cookie)
    }
}

impl From<&str> for Removal {
    fn from(name: &str) -> Self {
        Cookie::new(name, "").into()
    }
}

impl From<String> for Removal {
    fn from(name: String) -> Self {
        Cookie::new(name, "").into()
    }
}

impl From<&String> for Removal {
    fn from(name: &String) -> Self {
        name.as_str().into()
    }
}

impl From<Removal> for Cookie {
    fn from(removal: Removal) -> Self {
        removal.0
    }
}

fn sensitive_header(wire: &str) -> Result<HeaderValue, CookieError> {
    if wire.len() > MAX_HEADER_BYTES {
        return Err(CookieError);
    }
    let mut header = HeaderValue::from_str(wire).map_err(|_| CookieError)?;
    header.set_sensitive(true);
    Ok(header)
}

fn invalid_attribute(value: &str) -> bool {
    value.len() > MAX_HEADER_BYTES
        || value
            .bytes()
            .any(|byte| byte.is_ascii_control() || byte == b';')
}

pub(super) fn cookie_time() -> Result<SystemTime, CookieError> {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| CookieError)?
        .as_secs();
    UNIX_EPOCH
        .checked_add(Duration::from_secs(seconds))
        .ok_or(CookieError)
}
