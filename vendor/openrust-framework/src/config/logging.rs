use std::{fmt, str::FromStr};

use tracing_subscriber::filter::{EnvFilter, Targets};

/// 已规范化的日志级别或按目标匹配的指令。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLevel(String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidLogLevel(String);

impl fmt::Display for InvalidLogLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "无效的日志级别或过滤指令：{}", self.0)
    }
}

impl std::error::Error for InvalidLogLevel {}

impl Default for LogLevel {
    fn default() -> Self {
        Self("info".to_owned())
    }
}

impl LogLevel {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn filter(&self) -> EnvFilter {
        EnvFilter::new(&self.0)
    }

    pub(crate) fn static_targets(&self) -> Targets {
        let mut targets = Targets::new();
        for directive in self.0.split(',').filter(|d| !d.contains('[')) {
            let (target, level) = directive.rsplit_once('=').unwrap_or(("", directive));
            let Ok(level) = level.parse::<tracing::level_filters::LevelFilter>() else {
                continue;
            };
            targets = if target.is_empty() {
                targets.with_default(level)
            } else {
                targets.with_target(target, level)
            };
        }
        targets
    }
}

impl fmt::Display for LogLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for LogLevel {
    type Err = InvalidLogLevel;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut directives = Vec::new();
        for directive in value.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let (target, level) = match directive.rsplit_once('=') {
                Some((target, level)) if !target.is_empty() => (Some(target), level),
                Some(_) => return Err(InvalidLogLevel(directive.into())),
                None => (None, directive),
            };
            let level = match level.to_ascii_lowercase().as_str() {
                "notice" => "info",
                "warning" => "warn",
                "critical" | "alert" | "emergency" => "error",
                "trace" | "debug" | "info" | "warn" | "error" | "off" => level,
                _ => return Err(InvalidLogLevel(directive.into())),
            };
            directives.push(match target {
                Some(target) => format!("{target}={level}"),
                None => level.to_owned(),
            });
        }
        let normalized = directives.join(",");
        if normalized.is_empty() {
            return Err(InvalidLogLevel(value.into()));
        }
        EnvFilter::try_new(&normalized).map_err(|_| InvalidLogLevel(normalized.clone()))?;
        Ok(Self(normalized))
    }
}
