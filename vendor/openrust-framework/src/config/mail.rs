//! 具名邮件器及其传输参数。
use std::{fmt, time::Duration};

use serde_json::{Value, json};

use super::{DriverSettings, Environment, queue::AwsCredentials};
use crate::mail::Address;
use crate::time::ExactDuration;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Mail {
    pub default: String,
    pub from: Address,
    pub queue_connection: Option<String>,
    pub queue: Option<String>,
    pub logo: Option<String>,
    pub mailers: BTreeMap<String, MailerConfig>,
}

impl Default for Mail {
    fn default() -> Self {
        let mut mail = Self {
            default: "log".into(),
            from: Address::new("hello@example.com").with_name("OpenRust"),
            queue_connection: None,
            queue: None,
            logo: None,
            mailers: BTreeMap::new(),
        };
        mail.add_mailer("log", MailerConfig::Log)
            .add_mailer("resend", Resend::new(""))
            .add_mailer("ses", Ses::new())
            .add_mailer("failover", MailerConfig::failover(["resend", "ses"]));
        mail
    }
}

// 与固定上游的 Env 字符串读取保持一致。
fn sender_value<'a>(env: &'a Environment, key: &str) -> Option<&'a str> {
    let raw = env.get(key)?;
    let value = ['"', '\'']
        .into_iter()
        .find_map(|quote| raw.strip_prefix(quote)?.strip_suffix(quote))
        .unwrap_or(raw);
    if value.is_empty()
        || ["null", "(null)", "empty", "(empty)"]
            .iter()
            .any(|blank| value.eq_ignore_ascii_case(blank))
    {
        return None;
    }
    Some(value)
}

impl Mail {
    pub fn from_env(env: &Environment) -> Self {
        let mut mail = Self {
            default: env.get("MAIL_MAILER").unwrap_or("log").into(),
            from: Address::new(
                sender_value(env, "MAIL_FROM_ADDRESS").unwrap_or("hello@example.com"),
            )
            .with_name(
                sender_value(env, "MAIL_FROM_NAME")
                    .or_else(|| sender_value(env, "APP_NAME"))
                    .unwrap_or("OpenRust"),
            ),
            queue_connection: env.get("MAIL_QUEUE_CONNECTION").map(str::to_owned),
            queue: env.get("MAIL_QUEUE").map(str::to_owned),
            logo: env.get("MAIL_LOGO_URL").map(str::to_owned),
            ..Self::default()
        };
        mail.add_mailer("resend", Resend::from_env(env))
            .add_mailer("ses", Ses::from_env(env));
        mail
    }

    pub fn add_mailer(
        &mut self,
        name: impl Into<String>,
        config: impl Into<MailerConfig>,
    ) -> &mut Self {
        self.mailers.insert(name.into(), config.into());
        self
    }
}

#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum MailerConfig {
    Resend(Resend),
    Ses(Ses),
    Log,
    Failover(FailoverMailer),
    Custom(CustomMailer),
}

impl MailerConfig {
    pub fn custom(driver: impl Into<String>) -> CustomMailer {
        CustomMailer {
            driver: driver.into(),
            settings: None,
        }
    }

    pub fn failover(mailers: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::Failover(FailoverMailer {
            mailers: mailers.into_iter().map(Into::into).collect(),
        })
    }

    pub fn driver(&self) -> &str {
        match self {
            Self::Resend(_) => "resend",
            Self::Ses(_) => "ses",
            Self::Log => "log",
            Self::Failover(_) => "failover",
            Self::Custom(custom) => &custom.driver,
        }
    }

    pub(crate) fn from_value(raw: &Value) -> Self {
        let driver = raw["transport"].as_str().unwrap_or_default();
        match driver {
            "log" => Self::Log,
            "failover" => Self::failover(
                raw["mailers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str),
            ),
            "resend" => {
                let mut config = Resend::new(raw["key"].as_str().unwrap_or_default());
                if let Some(endpoint) = raw["endpoint"].as_str() {
                    config.endpoint = endpoint
                        .strip_suffix("/emails")
                        .unwrap_or(endpoint)
                        .to_owned();
                }
                if let Ok(timeout) = serde_json::from_value(raw["timeout"].clone()) {
                    config.timeout = timeout;
                }
                Self::Resend(config)
            }
            "ses" | "ses-v2" => Self::Ses(Ses {
                region: raw["region"].as_str().map(str::to_owned),
                endpoint: raw["endpoint"].as_str().map(str::to_owned),
                configuration_set: raw["options"]["ConfigurationSetName"]
                    .as_str()
                    .map(str::to_owned),
                credentials: raw["key"].as_str().zip(raw["secret"].as_str()).map(
                    |(key, secret)| AwsCredentials {
                        key: key.into(),
                        secret: secret.into(),
                        token: raw["token"].as_str().map(str::to_owned),
                    },
                ),
            }),
            _ => Self::custom(driver).into(),
        }
    }

    pub(crate) fn runtime_value(&self) -> Value {
        match self {
            Self::Resend(config) => json!({
                "transport": "resend", "key": config.key,
                "endpoint": format!("{}/emails", config.endpoint.trim_end_matches('/')),
                "timeout": config.timeout,
            }),
            Self::Ses(config) => {
                let mut value = json!({"transport":"ses-v2", "region":config.region,
                    "endpoint":config.endpoint, "options":{"ConfigurationSetName":config.configuration_set}});
                if let Some(credentials) = &config.credentials {
                    value["key"] = json!(credentials.key);
                    value["secret"] = json!(credentials.secret);
                    value["token"] = json!(credentials.token);
                }
                value
            }
            Self::Failover(config) => json!({"transport":"failover","mailers":config.mailers}),
            _ => json!({"transport":self.driver()}),
        }
    }
}

#[derive(Clone, Debug)]
pub struct CustomMailer {
    pub driver: String,
    pub settings: Option<DriverSettings>,
}

impl CustomMailer {
    pub fn settings(mut self, settings: impl fmt::Debug + Send + Sync + 'static) -> Self {
        self.settings = Some(DriverSettings::new(settings));
        self
    }
}

#[derive(Clone, Debug)]
pub struct FailoverMailer {
    pub mailers: Vec<String>,
}

#[derive(Clone)]
pub struct Resend {
    pub key: String,
    pub endpoint: String,
    pub timeout: ExactDuration,
}

impl Resend {
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            endpoint: "https://api.resend.com".into(),
            timeout: Duration::from_secs(10).into(),
        }
    }

    pub fn from_env(env: &Environment) -> Self {
        Self::new(env.get("RESEND_API_KEY").unwrap_or_default())
    }

    pub fn endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = endpoint.into();
        self
    }
}

impl fmt::Debug for Resend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Resend")
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Default)]
pub struct Ses {
    pub region: Option<String>,
    pub endpoint: Option<String>,
    pub credentials: Option<AwsCredentials>,
    pub configuration_set: Option<String>,
}

impl fmt::Debug for Ses {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ses")
            .field("region", &self.region)
            .finish_non_exhaustive()
    }
}

impl Ses {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_env(env: &Environment) -> Self {
        Self {
            region: env.get("AWS_DEFAULT_REGION").map(str::to_owned),
            endpoint: env.get("AWS_ENDPOINT_URL_SESV2").map(str::to_owned),
            credentials: env
                .get("AWS_ACCESS_KEY_ID")
                .zip(env.get("AWS_SECRET_ACCESS_KEY"))
                .map(|(key, secret)| AwsCredentials {
                    key: key.into(),
                    secret: secret.into(),
                    token: env.get("AWS_SESSION_TOKEN").map(str::to_owned),
                }),
            configuration_set: env.get("SES_CONFIGURATION_SET").map(str::to_owned),
        }
    }

    pub fn region(mut self, region: impl Into<String>) -> Self {
        self.region = Some(region.into());
        self
    }

    pub fn endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = Some(endpoint.into());
        self
    }

    pub fn credentials(mut self, key: impl Into<String>, secret: impl Into<String>) -> Self {
        self.credentials = Some(AwsCredentials {
            key: key.into(),
            secret: secret.into(),
            token: None,
        });
        self
    }

    pub fn configuration_set(mut self, name: impl Into<String>) -> Self {
        self.configuration_set = Some(name.into());
        self
    }
}

impl From<Resend> for MailerConfig {
    fn from(value: Resend) -> Self {
        Self::Resend(value)
    }
}

impl From<Ses> for MailerConfig {
    fn from(value: Ses) -> Self {
        Self::Ses(value)
    }
}

impl From<CustomMailer> for MailerConfig {
    fn from(value: CustomMailer) -> Self {
        Self::Custom(value)
    }
}
