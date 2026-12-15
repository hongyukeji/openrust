use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{ConfigError, Environment};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sampler {
    AlwaysOn,
    AlwaysOff,
    TraceIdRatio(f64),
    #[default]
    ParentBasedAlwaysOn,
    ParentBasedAlwaysOff,
    ParentBasedTraceIdRatio(f64),
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenTelemetry {
    pub endpoint: Option<String>,
    pub headers: BTreeMap<String, String>,
    pub service_name: Option<String>,
    pub resource_attributes: BTreeMap<String, String>,
    pub sampler: Sampler,
}

impl std::fmt::Debug for OpenTelemetry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenTelemetry")
            .field("enabled", &self.endpoint.is_some())
            .field("sampler", &self.sampler)
            .finish_non_exhaustive()
    }
}

fn pairs(raw: &str) -> impl Iterator<Item = (String, String)> + '_ {
    raw.split(',').filter_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let decoded = percent_encoding::percent_decode_str(value.trim()).decode_utf8_lossy();
        Some((name.to_owned(), decoded.into_owned()))
    })
}

impl OpenTelemetry {
    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        let get = |key: &str| {
            env.get_utf8(key)
                .map(|s| s.map(str::trim).filter(|v| !v.is_empty()))
        };
        let disabled = get("OTEL_SDK_DISABLED")?.is_some_and(|v| v.eq_ignore_ascii_case("true"))
            || get("OTEL_TRACES_EXPORTER")?.is_some_and(|v| v.eq_ignore_ascii_case("none"));
        let endpoint = if disabled {
            None
        } else if let Some(url) = get("OTEL_EXPORTER_OTLP_TRACES_ENDPOINT")? {
            Some(url.to_owned())
        } else {
            get("OTEL_EXPORTER_OTLP_ENDPOINT")?
                .map(|url| format!("{}/v1/traces", url.trim_end_matches('/')))
        };
        let mut headers = BTreeMap::new();
        for key in [
            "OTEL_EXPORTER_OTLP_HEADERS",
            "OTEL_EXPORTER_OTLP_TRACES_HEADERS",
        ] {
            for (name, value) in pairs(get(key)?.unwrap_or_default()) {
                headers.insert(name.to_ascii_lowercase(), value);
            }
        }
        let ratio = || {
            get("OTEL_TRACES_SAMPLER_ARG")?
                .unwrap_or("1")
                .parse::<f64>()
                .ok()
                .filter(|n| (0.0..=1.0).contains(n))
                .ok_or_else(|| ConfigError::InvalidType {
                    key: "OTEL_TRACES_SAMPLER_ARG".into(),
                    expected: "0 到 1 之间的数值",
                })
        };
        let sampler = match get("OTEL_TRACES_SAMPLER")?
            .unwrap_or("parentbased_always_on")
            .to_ascii_lowercase()
            .as_str()
        {
            "always_on" => Sampler::AlwaysOn,
            "always_off" => Sampler::AlwaysOff,
            "parentbased_always_on" => Sampler::ParentBasedAlwaysOn,
            "parentbased_always_off" => Sampler::ParentBasedAlwaysOff,
            "traceidratio" => Sampler::TraceIdRatio(ratio()?),
            "parentbased_traceidratio" => Sampler::ParentBasedTraceIdRatio(ratio()?),
            _ => {
                return Err(ConfigError::InvalidType {
                    key: "OTEL_TRACES_SAMPLER".into(),
                    expected: "有效的 OpenTelemetry 采样策略",
                });
            }
        };
        Ok(Self {
            endpoint,
            headers,
            service_name: get("OTEL_SERVICE_NAME")?.map(str::to_owned),
            resource_attributes: pairs(get("OTEL_RESOURCE_ATTRIBUTES")?.unwrap_or_default())
                .collect(),
            sampler,
        })
    }
}
