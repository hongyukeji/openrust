use std::{error::Error, path::PathBuf};

use openrust::foundation::{
    Application,
    configuration::{ApplicationBuilder, Routing},
};

use crate::{app::console::commands, config, database, routes};

pub fn create_application() -> Result<Application, Box<dyn Error + Send + Sync>> {
    let base_path = Application::infer_base_path(
        (!cfg!(feature = "standalone")).then_some(env!("CARGO_MANIFEST_DIR")),
    )?;
    configure(base_path).try_create().map_err(Into::into)
}

pub(crate) fn configure(base_path: PathBuf) -> ApplicationBuilder {
    Application::configure(base_path)
        .with_config(config::load)
        .with_packages(super::packages::manifest())
        .with_providers_config(|providers| {
            providers.extend(super::providers::providers());
        })
        .discover_services(env!("CARGO_CRATE_NAME"))
        .with_migrations(database::migrations::entries())
        .with_schema(openrust::database::schema!("database/schema"))
        .with_seeders(database::seeders::entries())
        .with_artisan_commands(commands::register)
        .with_routing_config(|#[allow(unused_variables)] config| {
            let routing = Routing::default()
                .api(routes::api::register)
                .web(routes::web::register)
                .commands(routes::console::register)
                .health("/up");
            #[cfg(feature = "inertia")]
            if config.get("inertia.home").and_then(|value| value.as_bool()) == Some(true) {
                return routing.web(routes::web::register_inertia_fallback);
            }
            routing
        })
        .with_middleware(|#[allow(unused_variables)] middleware| {
            #[cfg(feature = "inertia")]
            middleware.web(|web| {
                web.append(openrust::inertia::middleware(
                    crate::app::http::middleware::HandleInertiaRequests,
                ));
            });
        })
        .with_exceptions(|exceptions| {
            exceptions.should_render_json_when(|request, _| {
                request.is_api_request() || request.expects_json()
            });
        })
}
