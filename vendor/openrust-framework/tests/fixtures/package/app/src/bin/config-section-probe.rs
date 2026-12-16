use std::{error::Error, process::ExitCode};

use openrust::{
    config::{ConfigError, Environment},
    foundation::{Application, configuration::Routing, run_application},
    support::facades::Route,
};
use serde_json::{Value, json};

#[openrust::config::section(key = "api")]
fn replace_api(environment: &Environment) -> Result<Value, ConfigError> {
    Ok(json!({"prefix": environment.get_utf8("PROBE_API_PREFIX")?.unwrap_or("fallback")}))
}

fn application() -> Result<Application, Box<dyn Error + Send + Sync>> {
    Ok(Application::configure_at(std::env::current_dir()?)
        .with_config(|_, environment| {
            let port = environment.get_utf8("PROBE_HTTP_PORT")?.unwrap_or("0")
                .parse::<u16>().map_err(|_| ConfigError::InvalidType {
                    key: "PROBE_HTTP_PORT".into(),
                    expected: "an HTTP port",
                })?;
            Ok([
                ("app".into(), json!({"host":"127.0.0.1","port":port,"env":"testing","locale":"en","fallback_locale":"en"})),
                ("api".into(), json!({"prefix":"original","unused":true})),
            ].into())
        })
        .discover_services(env!("CARGO_CRATE_NAME"))
        .with_route_files(Routing::default().api(|| {
            Route::get("/probe", || async { "configuration probe" })?;
            Ok(())
        }))
        .try_create()?)
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    run_application(application).await
}
