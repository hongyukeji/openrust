//! 搜索配置：只解析所选驱动的环境变量。
use std::{fmt, time::Duration};

use serde::Serialize;
use serde_json::{Value, json};

use super::{__read_section_env, __serialize_section, ConfigError, Environment, typed::invalid};
use crate::time::ExactDuration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    pub engine: EngineConfig,
    pub prefix: String,
    pub queue: bool,
    pub debounce_for: ExactDuration,
    pub max_wait: ExactDuration,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            engine: EngineConfig::Database,
            prefix: String::new(),
            queue: false,
            debounce_for: Duration::from_secs(5).into(),
            max_wait: Duration::from_secs(60).into(),
        }
    }
}

fn duration_value(duration: ExactDuration) -> Value {
    if duration.subsec_nanos() == 0 {
        duration.as_secs().into()
    } else {
        json!(duration)
    }
}

impl Search {
    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        let queue = match env
            .get_utf8("SEARCH_QUEUE")?
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            None | Some("0" | "false" | "(false)") => false,
            Some("1" | "true" | "(true)") => true,
            _ => return Err(invalid("SEARCH_QUEUE", "布尔值")),
        };
        Ok(Self {
            engine: EngineConfig::from_env(env)?,
            prefix: env.get_utf8("SEARCH_PREFIX")?.unwrap_or_default().into(),
            queue,
            ..Self::default()
        })
    }

    /// 保持搜索运行时、配置缓存和队列消费者使用的配置结构。
    pub fn into_value(self) -> Result<Value, ConfigError> {
        let name = self.engine.driver().to_ascii_lowercase();
        let mut config = json!({
            "engine": name,
            "prefix": self.prefix,
            "queue": self.queue,
        });
        let defaults = Self::default();
        if self.debounce_for != defaults.debounce_for {
            config["debounce_for"] = duration_value(self.debounce_for);
        }
        if self.max_wait != defaults.max_wait {
            config["max_wait"] = duration_value(self.max_wait);
        }
        let settings = match self.engine {
            EngineConfig::Database | EngineConfig::Discard => None,
            EngineConfig::Custom(engine) => {
                if engine.settings.is_some() {
                    return Err(invalid(
                        "search.engines",
                        "可缓存的 JSON 参数，请通过 json_settings 设置",
                    ));
                }
                engine.json
            }
            EngineConfig::Typesense(engine) => Some(json!(engine)),
            EngineConfig::Turbopuffer(engine) => Some(json!(engine)),
            EngineConfig::Meilisearch(engine) => Some(engine.into_value()),
        };
        if let Some(settings) = settings {
            config["engines"] = json!({ (name): settings });
        }
        Ok(config)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum EngineConfig {
    #[default]
    Database,
    Meilisearch(MeilisearchEngine),
    Typesense(TypesenseEngine),
    Turbopuffer(TurbopufferEngine),
    Discard,
    Custom(CustomEngine),
}

impl EngineConfig {
    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        let name = env.get_utf8("SEARCH_ENGINE")?.unwrap_or("database");
        Ok(match name.to_ascii_lowercase().as_str() {
            "database" => Self::Database,
            "discard" => Self::Discard,
            "meilisearch" => Self::Meilisearch(MeilisearchEngine::from_env(env)?),
            "typesense" => Self::Typesense(TypesenseEngine::from_env(env)?),
            "turbopuffer" => Self::Turbopuffer(TurbopufferEngine::from_env(env)?),
            _ => Self::custom(name).into(),
        })
    }

    pub fn driver(&self) -> &str {
        match self {
            Self::Database => "database",
            Self::Discard => "discard",
            Self::Meilisearch(_) => "meilisearch",
            Self::Typesense(_) => "typesense",
            Self::Turbopuffer(_) => "turbopuffer",
            Self::Custom(engine) => &engine.driver,
        }
    }

    pub fn custom(driver: impl Into<String>) -> CustomEngine {
        CustomEngine {
            driver: driver.into(),
            settings: None,
            json: None,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct CustomEngine {
    pub driver: String,
    pub settings: Option<super::DriverSettings>,
    pub json: Option<Value>,
}

impl CustomEngine {
    pub fn settings(mut self, settings: impl fmt::Debug + Send + Sync + 'static) -> Self {
        self.settings = Some(super::DriverSettings::new(settings));
        self.json = None;
        self
    }

    pub fn json_settings(mut self, settings: impl Serialize) -> Result<Self, ConfigError> {
        self.json = Some(__serialize_section("search.engines", settings)?);
        self.settings = None;
        Ok(self)
    }
}

impl From<CustomEngine> for EngineConfig {
    fn from(value: CustomEngine) -> Self {
        Self::Custom(value)
    }
}

fn optional(env: &Environment, key: &str) -> Result<Option<String>, ConfigError> {
    Ok(env
        .get_utf8(key)?
        .filter(|value| {
            !value.is_empty()
                && !value.eq_ignore_ascii_case("null")
                && !value.eq_ignore_ascii_case("(null)")
        })
        .map(str::to_owned))
}

#[derive(Clone, PartialEq, Eq)]
pub struct MeilisearchEngine {
    pub host: String,
    pub key: Option<String>,
    pub embedder: Option<MeilisearchEmbedder>,
}

#[derive(Clone, PartialEq, Eq)]
pub enum MeilisearchEmbedder {
    Named(String),
    HuggingFace { model: String },
    OpenAi { model: String, api_key: String },
}

impl MeilisearchEngine {
    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        let name = optional(env, "MEILISEARCH_EMBEDDER")?;
        let source = optional(env, "MEILISEARCH_EMBEDDING_SOURCE")?;
        let embedder = match (name, source.as_deref()) {
            (name, None) => name.map(MeilisearchEmbedder::Named),
            (None, Some(source @ ("huggingFace" | "openAi"))) => {
                let model = optional(env, "MEILISEARCH_EMBEDDING_MODEL")?
                    .ok_or_else(|| invalid("MEILISEARCH_EMBEDDING_MODEL", "非空模型名称"))?;
                Some(if source == "openAi" {
                    let api_key = optional(env, "MEILISEARCH_EMBEDDING_API_KEY")?
                        .ok_or_else(|| invalid("MEILISEARCH_EMBEDDING_API_KEY", "非空密钥"))?;
                    MeilisearchEmbedder::OpenAi { model, api_key }
                } else {
                    MeilisearchEmbedder::HuggingFace { model }
                })
            }
            _ => {
                return Err(invalid(
                    "MEILISEARCH_EMBEDDING_SOURCE",
                    "仅支持 huggingFace 或 openAi，且不能同时指定 MEILISEARCH_EMBEDDER",
                ));
            }
        };
        Ok(Self {
            host: env
                .get_utf8("MEILISEARCH_HOST")?
                .unwrap_or("http://localhost:7700")
                .into(),
            key: optional(env, "MEILISEARCH_KEY")?,
            embedder,
        })
    }

    fn into_value(self) -> Value {
        let mut settings = json!({
            "host": self.host, "key": self.key, "embedder": null,
            "embedding_source": null, "embedding_model": null, "embedding_api_key": null,
        });
        match self.embedder {
            None => {}
            Some(MeilisearchEmbedder::Named(name)) => settings["embedder"] = name.into(),
            Some(MeilisearchEmbedder::HuggingFace { model }) => {
                settings["embedding_source"] = "huggingFace".into();
                settings["embedding_model"] = model.into();
            }
            Some(MeilisearchEmbedder::OpenAi { model, api_key }) => {
                settings["embedding_source"] = "openAi".into();
                settings["embedding_model"] = model.into();
                settings["embedding_api_key"] = api_key.into();
            }
        }
        settings
    }
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct TypesenseEngine {
    pub host: String,
    pub port: u16,
    pub protocol: String,
    pub api_key: Option<String>,
    pub embedding_model: Option<String>,
}

impl TypesenseEngine {
    #[must_use]
    pub fn url(&self) -> String {
        format!("{}://{}:{}", self.protocol, self.host, self.port)
    }

    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        Ok(Self {
            host: env
                .get_utf8("TYPESENSE_HOST")?
                .unwrap_or("localhost")
                .into(),
            port: __read_section_env(env, &["TYPESENSE_PORT"])?.unwrap_or(8108),
            protocol: env.get_utf8("TYPESENSE_PROTOCOL")?.unwrap_or("http").into(),
            api_key: optional(env, "TYPESENSE_API_KEY")?,
            embedding_model: optional(env, "TYPESENSE_EMBEDDING_MODEL")?,
        })
    }
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct TurbopufferEngine {
    pub region: String,
    pub api_key: Option<String>,
    pub base_url: Option<String>,
    pub embedding_model: Option<String>,
}

impl TurbopufferEngine {
    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        Ok(Self {
            region: env
                .get_utf8("TURBOPUFFER_REGION")?
                .unwrap_or("gcp-us-central1")
                .into(),
            api_key: optional(env, "TURBOPUFFER_API_KEY")?,
            base_url: optional(env, "TURBOPUFFER_BASE_URL")?,
            embedding_model: optional(env, "TURBOPUFFER_EMBEDDING_MODEL")?,
        })
    }

    pub fn url(&self) -> String {
        self.base_url
            .clone()
            .unwrap_or_else(|| format!("https://{}.turbopuffer.com", self.region))
    }
}

// 不输出密钥、含凭据的服务器地址和自定义驱动设置。
macro_rules! private_debug {
    ($($ty:ident),+) => {$(
        impl fmt::Debug for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($ty)).finish_non_exhaustive()
            }
        }
    )+};
}

private_debug!(
    MeilisearchEngine,
    MeilisearchEmbedder,
    TypesenseEngine,
    TurbopufferEngine,
    CustomEngine
);
