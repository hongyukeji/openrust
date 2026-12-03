use std::{collections::HashMap, env, ffi::OsString, io, path::Path};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use zeroize::Zeroizing;

use crate::{
    config::{ConfigError, Environment, EnvironmentOptions, EnvironmentSource},
    encryption::{Cipher, Encrypter},
};

/// Captures environment variables and the selected environment file.
pub struct LoadEnvironmentVariables;

impl LoadEnvironmentVariables {
    pub fn bootstrap(
        base_path: &Path,
        selected_env: Option<&str>,
    ) -> Result<Environment, ConfigError> {
        Self::load(Self::snapshot(base_path, selected_env, false)?)
    }

    pub(crate) fn with_options(
        base: &Path,
        selected: Option<&str>,
        testing: bool,
        options: EnvironmentOptions,
    ) -> Result<Environment, ConfigError> {
        let mut environment = match options.source {
            EnvironmentSource::Inherited => Self::load(Self::snapshot(base, selected, testing)?)?,
            EnvironmentSource::Testing => {
                let mut environment = Self::load(Self::snapshot(base, None, true)?)?;
                configure_test_environment(base, &mut environment, &options.overrides)?;
                environment
            }
            EnvironmentSource::Replaced(mut environment) => {
                environment.file = base.join(".env");
                environment
            }
        };
        environment.values.extend(options.overrides);
        Ok(environment)
    }

    pub(crate) fn snapshot(
        base_path: &Path,
        selected_env: Option<&str>,
        testing: bool,
    ) -> Result<Environment, ConfigError> {
        let mut environment = Environment {
            paths: Default::default(),
            file: base_path.join(".env"),
            values: env::vars_os()
                .filter_map(|(key, value)| key.into_string().ok().map(|key| (key, value)))
                .collect(),
        };
        if testing {
            environment
                .values
                .insert("APP_ENV".into(), "testing".into());
            environment.values.remove("APP_CONFIG_CACHE");
            environment.values.remove("APP_PACKAGES_CACHE");
            environment.values.remove("APP_ROUTES_CACHE");
            environment.values.remove("APP_EVENTS_CACHE");
        }
        let process_env = environment
            .get_utf8("APP_ENV")?
            .filter(|name| !name.is_empty() && *name != "0");
        let mut path = environment.file.clone();
        for name in [selected_env, process_env].into_iter().flatten() {
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            {
                return Err(ConfigError::InvalidEnvironmentName);
            }
            let candidate = base_path.join(format!(".env.{name}"));
            match candidate.metadata() {
                Ok(metadata) if metadata.is_file() => {
                    path = candidate;
                    break;
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(source) => {
                    return Err(ConfigError::ReadFailed {
                        path: candidate,
                        source,
                    });
                }
            }
        }

        environment.file = path;
        Ok(environment)
    }

    pub(crate) fn load(mut environment: Environment) -> Result<Environment, ConfigError> {
        let path = &environment.file;
        let file_values = match std::fs::read(path) {
            Ok(bytes) => {
                let bytes = zeroize::Zeroizing::new(bytes);
                dotenvy::from_read_iter(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes))
                    .collect::<Result<std::collections::HashMap<_, _>, _>>()
                    .map_err(|error| file_error(path, error))?
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Default::default(),
            Err(source) => {
                return Err(ConfigError::ReadFailed {
                    path: path.to_owned(),
                    source,
                });
            }
        };
        for (key, value) in file_values {
            environment
                .values
                .entry(key)
                .or_insert_with(|| value.into());
        }
        if environment.get("APP_ENV") == Some("testing") {
            for key in ["CACHE_STORE", "SESSION_DRIVER"] {
                environment
                    .values
                    .entry(key.into())
                    .or_insert_with(|| "array".into());
            }
        }
        Ok(environment)
    }
}

fn configure_test_environment(
    base: &Path,
    environment: &mut Environment,
    overrides: &HashMap<String, OsString>,
) -> Result<(), ConfigError> {
    environment
        .values
        .insert("APP_BASE_PATH".into(), base.into());
    for (key, value) in [
        ("APP_DEBUG", "true"),
        ("BCRYPT_ROUNDS", "4"),
        ("BROADCAST_CONNECTION", "null"),
        ("CACHE_STORE", "array"),
        ("MAIL_MAILER", "log"),
        ("QUEUE_CONNECTION", "sync"),
        ("SESSION_DRIVER", "array"),
    ] {
        if !overrides.contains_key(key)
            && environment
                .get_utf8(key)?
                .is_none_or(|value| value.trim().is_empty())
        {
            environment.values.insert(key.into(), value.into());
        }
    }
    if !overrides.contains_key("APP_KEY")
        && environment
            .get_utf8("APP_KEY")?
            .is_none_or(|key| key.trim().is_empty())
    {
        let configured = match overrides.get("APP_CIPHER") {
            Some(cipher) => Some(cipher.to_str().ok_or_else(|| ConfigError::InvalidType {
                key: "APP_CIPHER".into(),
                expected: "valid UTF-8",
            })?),
            None => environment.get_utf8("APP_CIPHER")?,
        }
        .filter(|cipher| !cipher.trim().is_empty());
        let cipher = configured
            .map(str::parse)
            .transpose()
            .map_err(ConfigError::TestKeyGeneration)?
            .unwrap_or(Cipher::Aes256Cbc);
        let key = Zeroizing::new(
            Encrypter::generate_key(cipher).map_err(ConfigError::TestKeyGeneration)?,
        );
        let mut encoded = String::from("base64:");
        STANDARD.encode_string(&*key, &mut encoded);
        environment.values.insert("APP_KEY".into(), encoded.into());
    }
    Ok(())
}

fn file_error(path: &Path, error: dotenvy::Error) -> ConfigError {
    match error {
        dotenvy::Error::Io(source) => ConfigError::ReadFailed {
            path: path.to_owned(),
            source,
        },
        _ => ConfigError::InvalidEnvironmentFile {
            path: path.to_owned(),
        },
    }
}
