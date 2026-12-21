use std::{collections::BTreeMap, io, sync::Arc};

use openrust::{
    auth::AuthIdentifier,
    broadcasting::{
        BroadcastChannel, BroadcastException, BroadcastFuture, BroadcastManager, BroadcastPayload,
        BroadcastResult, ChannelAuthorization,
    },
    config::broadcasting::Reverb,
    contracts::{
        broadcasting::Broadcaster, container::Container as _, foundation::Application as _,
    },
    foundation::{Application, Runner},
    http::{Request, Response, StatusCode},
    support::{ProviderResult, ServiceProvider, facades::Broadcast},
};
use serde::Deserialize;
use serde_json::{Value, json};
use url::Url;

use crate::protocols::pusher::signatures;

pub struct ReverbServiceProvider;

impl ServiceProvider for ReverbServiceProvider {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        env: &openrust::config::Environment,
    ) -> ProviderResult {
        self.merge_startup_config(config, crate::configuration::load(env)?, "reverb")?;
        Ok(())
    }
    fn boot<'a>(&'a mut self, app: &'a Application) -> BroadcastFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.publishes(
                app,
                &[("config/reverb.rs", include_bytes!("../config/reverb.rs"))],
                "reverb-config",
            )?;
            app.container()
                .make::<openrust::foundation::console::installation::ExtensionInstallers>()?
                .register("reverb", install_configuration);
            let broadcasts = app.make::<BroadcastManager>().await?;
            for driver in ["reverb", "pusher"] {
                broadcasts.extend(driver, |configuration| {
                    let broadcaster = ReverbBroadcaster::new(configuration)?;
                    Ok(Arc::new(broadcaster))
                })?;
            }
            self.commands(app, crate::servers::reverb::console::commands::register);
            self.reloads(app, "reverb:restart", Some("reverb"));
            Ok(())
        })
    }

    fn runners(&self, app: &Application) -> Vec<Arc<dyn Runner>> {
        vec![Arc::new(crate::servers::reverb::server::ReverbRunner(
            app.config().expect("booted application configuration"),
            app.base_path().to_path_buf(),
        ))]
    }
}

#[derive(Deserialize)]
struct Connections {
    connections: u64,
}

#[derive(Deserialize)]
struct Settings {
    key: String,
    secret: String,
    app_id: String,
    #[serde(default)]
    options: Option<Options>,
    #[serde(default)]
    endpoint: Option<String>,
    #[serde(default)]
    timeout: Option<openrust::time::ExactDuration>,
    #[serde(default)]
    client_options: ClientOptions,
}

#[derive(Default, Deserialize)]
struct ClientOptions {
    verify: Option<Value>,
}

#[derive(Deserialize)]
struct Options {
    host: String,
    scheme: String,
    port: u16,
    #[serde(default)]
    path: String,
}

pub struct ReverbBroadcaster {
    settings: Reverb,
    url: Url,
    signing_path: String,
    client: reqwest::Client,
    authenticated_user:
        std::sync::RwLock<Option<Arc<openrust::broadcasting::AuthenticatedUserResolver>>>,
}

impl ReverbBroadcaster {
    pub fn new(configuration: &Value) -> BroadcastResult<Self> {
        let settings: Settings =
            serde_json::from_value(configuration.clone()).map_err(|_| configuration_error())?;
        let mut connection = Reverb::new(settings.app_id, settings.key, settings.secret);
        if let Some(timeout) = settings.timeout {
            connection.timeout = timeout;
        }
        let path = match (settings.endpoint, settings.options) {
            (Some(endpoint), None) => {
                connection.endpoint = endpoint;
                String::new()
            }
            (None, Some(options)) if matches!(options.scheme.as_str(), "http" | "https") => {
                let mut url =
                    Url::parse(&format!("{}://localhost", options.scheme)).map_err(backend)?;
                url.set_host(Some(&options.host))
                    .map_err(|_| configuration_error())?;
                url.set_port(Some(options.port))
                    .map_err(|_| configuration_error())?;
                connection.endpoint = url.to_string();
                options.path
            }
            _ => return Err(configuration_error()),
        };
        let mut url = connection.origin().map_err(|_| configuration_error())?;
        let signing_path = format!("/apps/{}/events", connection.app_id);
        let prefix = path.trim_matches('/');
        if prefix.is_empty() {
            url.set_path(&signing_path);
        } else {
            url.set_path(&format!("/{prefix}{signing_path}"));
        }
        let mut client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(*connection.timeout);
        match settings.client_options.verify {
            None | Some(Value::Bool(true)) => {}
            Some(Value::Bool(false)) => {
                client = client.tls_danger_accept_invalid_certs(true);
            }
            Some(Value::String(path)) => {
                let pem = std::fs::read(path).map_err(backend)?;
                let certificates = reqwest::Certificate::from_pem_bundle(&pem).map_err(backend)?;
                if certificates.is_empty() {
                    return Err(configuration_error());
                }
                client = client.tls_certs_only(certificates);
            }
            Some(_) => return Err(configuration_error()),
        }
        let client = client.build().map_err(backend)?;
        Ok(Self {
            settings: connection,
            url,
            signing_path,
            client,
            authenticated_user: std::sync::RwLock::default(),
        })
    }

    /// 统计至少订阅一个频道的连接。查询只返回数量，不读取频道成员。
    pub async fn connection_count(&self) -> BroadcastResult<u64> {
        let prefix = self
            .signing_path
            .strip_suffix("/events")
            .ok_or_else(configuration_error)?;
        let path = format!("{prefix}/connections");
        let mut url = self.url.clone();
        let prefix = url
            .path()
            .strip_suffix("/events")
            .ok_or_else(configuration_error)?;
        url.set_path(&format!("{prefix}/connections"));

        let query = self.signed_query("GET", &path, None)?;
        let mut response = self
            .client
            .get(url)
            .query(&query)
            .send()
            .await
            .map_err(|error| backend(error.without_url()))?;
        let status = response.status();
        if !status.is_success() {
            return Err(backend(io::Error::other(format!(
                "Reverb 无法查询连接数，HTTP {}",
                status.as_u16()
            ))));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| backend(error.without_url()))?
        {
            if chunk.len() > 1024 - body.len() {
                return Err(backend(io::Error::other("Reverb 连接数响应超限")));
            }
            body.extend_from_slice(&chunk);
        }
        let response: Connections = serde_json::from_slice(&body).map_err(backend)?;
        Ok(response.connections)
    }

    fn signed_query(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
    ) -> BroadcastResult<BTreeMap<String, String>> {
        let timestamp = openrust::support::Date::now(Some(openrust::support::DateTimezone::UTC))
            .map_err(backend)?
            .as_date_time()
            .timestamp()
            .as_second();
        let mut query = BTreeMap::from([
            ("auth_key".into(), self.settings.key.clone()),
            ("auth_timestamp".into(), timestamp.to_string()),
            ("auth_version".into(), "1.0".to_owned()),
        ]);
        if let Some(body) = body {
            query.insert("body_md5".into(), signatures::body_checksum(body));
        }
        let signature = signatures::sign_request(
            self.settings.secret.as_bytes(),
            method,
            path,
            &query,
            body.unwrap_or_default(),
        );
        query.insert("auth_signature".into(), signature);
        Ok(query)
    }

    fn signed_response(
        &self,
        channel: &str,
        socket: &str,
        identity: Option<AuthIdentifier>,
        authorization: ChannelAuthorization,
    ) -> BroadcastResult<Response> {
        let data = match (authorization, identity) {
            (ChannelAuthorization::Allowed, _) if channel.starts_with("private-") => None,
            (ChannelAuthorization::PresenceMember(member), Some(identity))
                if channel.starts_with("presence-") && member.id() == identity.to_string() =>
            {
                Some(json!({"user_id":member.id(),"user_info":member.info()}).to_string())
            }
            (ChannelAuthorization::Presence(user_info), Some(identity))
                if channel.starts_with("presence-") =>
            {
                let id = identity.to_string();
                Some(json!({"user_id":id,"user_info":user_info}).to_string())
            }
            _ => return Err(BroadcastException::AccessDenied),
        };
        let response = openrust::broadcast::grant(&self.settings, socket, channel, data);
        Response::json(StatusCode::OK, response).map_err(backend)
    }

    async fn authorize(
        &self,
        request: &mut Request,
    ) -> BroadcastResult<(String, String, Option<AuthIdentifier>, ChannelAuthorization)> {
        let socket = socket_id(request).await?;
        let channel = input(request, "channel_name").await?;
        if channel.starts_with("private-encrypted-") {
            return Err(BroadcastException::AccessDenied);
        }
        let (normalized, kind) = if let Some(name) = channel.strip_prefix("private-") {
            (name, openrust::broadcast::ChannelKind::Private)
        } else if let Some(name) = channel.strip_prefix("presence-") {
            (name, openrust::broadcast::ChannelKind::Presence)
        } else {
            return Err(BroadcastException::AccessDenied);
        };
        if normalized.is_empty() || !crate::protocols::pusher::channels::valid_channel(&channel) {
            return Err(BroadcastException::InvalidChannel);
        }
        let (identity, result) = Broadcast::channel_registry()?
            .authorize_request_for_kind(normalized, kind, request)
            .await?;
        Ok((channel, socket, identity, result))
    }
}

impl Broadcaster for ReverbBroadcaster {
    fn resolve_authenticated_user_using(
        &self,
        callback: Arc<openrust::broadcasting::AuthenticatedUserResolver>,
    ) -> BroadcastResult<()> {
        *self.authenticated_user.write().expect("广播认证回调锁中毒") = Some(callback);
        Ok(())
    }
    fn resolve_authenticated_user<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> BroadcastFuture<'a, BroadcastResult<Option<Response>>> {
        Box::pin(async move {
            let callback = self
                .authenticated_user
                .read()
                .expect("广播认证回调锁中毒")
                .clone();
            let Some(callback) = callback else {
                return Ok(None);
            };
            let socket = socket_id(request).await?;
            let Some(user) = callback(request).await? else {
                return Ok(None);
            };
            let user_data = serde_json::to_string(&user).map_err(backend)?;
            let signature =
                signatures::sign_user(self.settings.secret.as_bytes(), &socket, &user_data);
            let body =
                json!({"auth":format!("{}:{signature}",self.settings.key),"user_data":user_data});
            Ok(Some(Response::json(StatusCode::OK, body).map_err(backend)?))
        })
    }

    fn auth<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> BroadcastFuture<'a, BroadcastResult<Response>> {
        Box::pin(async move {
            let (channel, socket, identity, result) = self.authorize(request).await?;
            self.signed_response(&channel, &socket, identity, result)
        })
    }

    fn valid_authentication_response<'a>(
        &'a self,
        request: &'a mut Request,
        result: ChannelAuthorization,
    ) -> BroadcastFuture<'a, BroadcastResult<Response>> {
        Box::pin(async move {
            let (channel, socket, identity, verified) = self.authorize(request).await?;
            if matches!(result, ChannelAuthorization::Denied)
                || matches!(verified, ChannelAuthorization::Denied)
            {
                return Err(BroadcastException::AccessDenied);
            }
            self.signed_response(&channel, &socket, identity, verified)
        })
    }

    fn broadcast<'a>(
        &'a self,
        channels: &'a [BroadcastChannel],
        event: &'a str,
        payload: &'a BroadcastPayload,
        socket: Option<&'a str>,
    ) -> BroadcastFuture<'a, BroadcastResult<()>> {
        Box::pin(async move {
            let channels = channels
                .iter()
                .map(|channel| channel.wire_name().into_owned())
                .collect();
            let message = openrust::broadcast::Message::new(event.to_owned(), channels, payload)
                .and_then(|message| message.except_socket(socket))
                .map_err(|error| BroadcastException::Backend(error.into()))?;
            for batch in message.batches() {
                let body = serde_json::to_vec(&batch).map_err(backend)?;
                let query = self.signed_query("POST", &self.signing_path, Some(&body))?;
                let response = self
                    .client
                    .post(self.url.clone())
                    .query(&query)
                    .header("content-type", "application/json")
                    .body(body)
                    .send()
                    .await
                    .map_err(|error| backend(error.without_url()))?;
                let status = response.status();
                if !status.is_success() {
                    let reason = format!("Reverb 拒绝广播，HTTP {}", status.as_u16());
                    if openrust::queue::delivery::refused_status(status.as_u16()) {
                        return Err(backend(openrust::queue::delivery::Refused(reason)));
                    }
                    return Err(backend(io::Error::other(reason)));
                }
            }
            Ok(())
        })
    }
}

async fn socket_id(request: &mut Request) -> BroadcastResult<String> {
    let socket = input(request, "socket_id").await?;
    openrust::broadcast::validate_socket(&socket)
        .map_err(|_| BroadcastException::InvalidChannel)?;
    Ok(socket)
}

async fn input(request: &mut Request, key: &str) -> BroadcastResult<String> {
    request
        .input(Some(key))
        .await
        .map_err(BroadcastException::Binding)?
        .and_then(|value| value.as_str().map(str::to_owned))
        .ok_or(BroadcastException::InvalidChannel)
}

fn configuration_error() -> BroadcastException {
    backend(io::Error::new(
        io::ErrorKind::InvalidInput,
        "Invalid Reverb broadcast connection.",
    ))
}

fn backend(error: impl std::error::Error + Send + Sync + 'static) -> BroadcastException {
    BroadcastException::Backend(Box::new(error))
}

fn install_configuration<'a>(
    installation: &'a openrust::foundation::console::installation::SourceInstallation<'a>,
    options: openrust::foundation::console::installation::InstallationOptions<'a>,
    output: &'a mut openrust::console::Output,
) -> openrust::console::ConsoleFuture<'a, Result<(), openrust::console::ConsoleError>> {
    Box::pin(async move {
        installation
            .publish("reverb-config", options.force, output)
            .await?;
        installation.register_optional_configuration("reverb", "reverb")
    })
}
