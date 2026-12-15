use std::{io, time::Duration};

use openrust::{
    contracts::config::Repository,
    foundation::{Runner, RunnerContext, RunningService, RuntimeResult},
    http::HttpFuture,
};
use serde::Deserialize;
use serde_json::Value;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

use crate::protocols::pusher::server::{Application, ClientEvents, RateLimit, Server};

#[derive(Clone, Deserialize)]
pub(crate) struct Settings {
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) path: String,
    pub(crate) hostname: Option<String>,
    pub(crate) max_request_size: usize,
    #[serde(default)]
    options: super::tls::Options,
    scaling: Option<Scaling>,
}

#[derive(Clone, Deserialize)]
struct Scaling {
    enabled: bool,
    channel: String,
    server: RedisSettings,
}

#[derive(Clone, Deserialize)]
struct RedisSettings {
    url: Option<String>,
    host: String,
    port: u16,
    username: Option<String>,
    password: Option<String>,
    database: u32,
    timeout: u64,
}

impl RedisSettings {
    fn connection_url(&self) -> io::Result<String> {
        if let Some(url) = &self.url
            && !url.is_empty()
        {
            return Ok(url.clone());
        }
        let invalid = |_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid Reverb Redis server configuration.",
            )
        };
        let mut url = url::Url::parse("redis://localhost").expect("valid Redis base URL");
        url.set_host(Some(&self.host)).map_err(invalid)?;
        let invalid = |_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid Reverb Redis server configuration.",
            )
        };
        url.set_port(Some(self.port)).map_err(invalid)?;
        url.set_username(self.username.as_deref().unwrap_or(""))
            .map_err(invalid)?;
        url.set_password(self.password.as_deref())
            .map_err(invalid)?;
        url.set_path(&format!("/{}", self.database));
        Ok(url.into())
    }
}

#[derive(Deserialize)]
struct AppSettings {
    #[serde(default)]
    app_id: String,
    #[serde(default)]
    key: String,
    #[serde(default)]
    secret: String,
    allowed_origins: Vec<String>,
    activity_timeout: u64,
    ping_interval: u64,
    max_connections: Option<usize>,
    max_channels_per_connection: Option<usize>,
    rate_limit: Option<RateLimit>,
    max_message_size: usize,
    accept_client_events_from: String,
}

pub(crate) struct ReverbRuntime {
    pub(crate) settings: Settings,
    pub(crate) debug: bool,
    applications: Vec<AppSettings>,
}

impl ReverbRuntime {
    pub(crate) fn from_config(config: &dyn Repository) -> RuntimeResult<Self> {
        let name = config
            .get("reverb.default")
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_else(|| "reverb".into());
        let settings = config
            .get(&format!("reverb.servers.{name}"))
            .and_then(|value| serde_json::from_value(value).ok())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Invalid Reverb server configuration.",
                )
            })?;
        let applications = config
            .get("reverb.apps.apps")
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "Reverb 应用配置格式无效。"))?
            .unwrap_or_default();
        Ok(Self {
            settings,
            debug: false,
            applications,
        })
    }
}

pub(crate) struct ReverbRunner(pub std::sync::Arc<dyn Repository>, pub std::path::PathBuf);

impl Runner for ReverbRunner {
    fn signature(&self) -> &str {
        "reverb"
    }

    fn should_run(&self) -> HttpFuture<'_, RuntimeResult<bool>> {
        Box::pin(async move {
            if self
                .0
                .get("reverb.enabled")
                .and_then(|enabled| enabled.as_bool())
                != Some(true)
            {
                return Ok(false);
            }
            match self
                .0
                .get("reverb.mode")
                .as_ref()
                .and_then(Value::as_str)
                .unwrap_or("embedded")
            {
                "embedded" => Ok(true),
                "standalone" => Ok(false),
                _ => Err(
                    io::Error::new(io::ErrorKind::InvalidInput, "Invalid Reverb run mode.").into(),
                ),
            }
        })
    }

    fn run(&self, context: RunnerContext) -> HttpFuture<'_, RuntimeResult<()>> {
        Box::pin(async move {
            ReverbRuntime::from_config(self.0.as_ref())?
                .prepare(context, &self.1)
                .await?
                .await
        })
    }

    fn prepare(
        &self,
        context: RunnerContext,
    ) -> HttpFuture<'_, RuntimeResult<Option<RunningService>>> {
        Box::pin(async move {
            Ok(Some(
                ReverbRuntime::from_config(self.0.as_ref())?
                    .prepare(context, &self.1)
                    .await?,
            ))
        })
    }
}

impl ReverbRuntime {
    pub(crate) fn prepare<'a>(
        &'a self,
        shutdown: CancellationToken,
        base: &'a std::path::Path,
    ) -> HttpFuture<'a, RuntimeResult<RunningService>> {
        Box::pin(async move {
            let hostname = self.settings.hostname.as_deref().unwrap_or_default();
            if hostname.chars().any(char::is_control) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Invalid Reverb hostname.",
                )
                .into());
            }
            let tls = self.settings.options.acceptor(base)?;
            let applications = self
                .applications
                .iter()
                .map(|app| {
                    let application = Application {
                        id: app.app_id.clone(),
                        key: app.key.clone(),
                        secret: app.secret.clone(),
                        allowed_origins: app.allowed_origins.clone(),
                        activity_timeout: Duration::from_secs(app.activity_timeout),
                        ping_interval: Duration::from_secs(app.ping_interval),
                        max_connections: app.max_connections,
                        max_message_size: app.max_message_size,
                        client_events: match app.accept_client_events_from.as_str() {
                            "members" => ClientEvents::Members,
                            "all" => ClientEvents::All,
                            "none" => ClientEvents::Disabled,
                            _ => {
                                return Err(io::Error::new(
                                    io::ErrorKind::InvalidInput,
                                    "Invalid Reverb client events mode.",
                                ));
                            }
                        },
                    };
                    Ok((
                        application,
                        app.max_channels_per_connection.unwrap_or(1000),
                        app.rate_limit,
                    ))
                })
                .collect::<Result<Vec<_>, io::Error>>()?;
            let mut server = Server::with_limits(
                applications,
                &self.settings.path,
                self.settings.max_request_size,
            )?
            .with_debug(self.debug)?;
            if let Some(scaling) = self
                .settings
                .scaling
                .as_ref()
                .filter(|scaling| scaling.enabled)
            {
                server = server
                    .with_redis(
                        &scaling.server.connection_url()?,
                        scaling.channel.clone(),
                        Duration::from_secs(scaling.server.timeout),
                    )
                    .await?;
            }
            let listener = TcpListener::bind((self.settings.host.as_str(), self.settings.port))
                .await
                .map_err(|error| {
                    io::Error::new(
                        error.kind(),
                        format!("Cannot bind Reverb listener: {error}"),
                    )
                })?;
            let address = listener.local_addr()?;
            let advertised = if hostname.is_empty() || hostname == self.settings.host {
                String::new()
            } else {
                format!(" ({hostname})")
            };
            let path = self.settings.path.trim_matches('/');
            let path = if path.is_empty() {
                String::new()
            } else {
                format!("/{path}")
            };
            Ok(Box::pin(async move {
                let scheme = if tls.is_some() { "wss" } else { "ws" };
                println!("Reverb listening on {scheme}://{address}{path}{advertised}");
                if let Some(acceptor) = tls {
                    let listener = super::tls::TlsListener::new(listener, acceptor);
                    server.serve_listener(listener, shutdown).await?;
                } else {
                    server.serve(listener, shutdown).await?;
                }
                Ok(())
            }) as RunningService)
        })
    }
}
