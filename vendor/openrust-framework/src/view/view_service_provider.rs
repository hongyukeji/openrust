use std::{path::Path, sync::Arc};

use crate::{
    config::ConfigError,
    contracts::{
        config::Repository,
        container::{BindingResolutionError, Container as _},
        foundation::Application as _,
    },
    foundation::Application,
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

use super::{Factory, FileViewFinder};

/// Registers the view factory for the current application.
pub struct ViewServiceProvider;

impl ServiceProvider for ViewServiceProvider {
    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let assets: Vec<_> = super::error_pages::VIEWS
                .iter()
                .map(|(status, bytes)| {
                    (
                        format!("resources/views/errors/{status}.blade.html"),
                        bytes.as_bytes(),
                    )
                })
                .collect();
            let files: Vec<_> = assets
                .iter()
                .map(|(path, bytes)| (path.as_str(), *bytes))
                .collect();
            self.publishes(app, &files, "error-views")
        })
    }

    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let base = app.base_path().to_path_buf();
            let container = app.container();
            container.scoped::<super::factory::SharedViewData, _>(|_| Ok(Arc::default()))?;
            let owner = Arc::downgrade(&app.container_handle());
            let native_views = app.package_manifest().native_views();
            container.singleton_named("view", move |container| {
                let config = container.get::<dyn Repository>("config")?;
                configured_factory(
                    &base,
                    &container
                        .make::<crate::foundation::Paths>()?
                        .storage_path("framework/views"),
                    config.as_ref(),
                )
                .map(|factory| {
                    factory.compiler().native_views(native_views);
                    Arc::new(factory.with_owner(owner.clone()))
                })
                .map_err(|source| BindingResolutionError::FactoryFailed {
                    service: "view",
                    source: Box::new(source),
                })
            })?;
            container.alias("view", crate::container::ServiceKey::typed::<Factory>())?;
            container.singleton_named("blade.compiler", |container| {
                Ok(container.get::<Factory>("view")?.compiler_handle())
            })?;
            container.alias(
                "blade.compiler",
                crate::container::ServiceKey::typed::<super::compilers::BladeCompiler>(),
            )?;
            container.singleton_named::<dyn crate::contracts::view::Factory, _>(
                "view.contract",
                |container| {
                    let concrete = container.get::<Factory>("view")?;
                    Ok(concrete as Arc<dyn crate::contracts::view::Factory>)
                },
            )?;
            container.alias(
                "view.contract",
                crate::container::ServiceKey::typed::<dyn crate::contracts::view::Factory>(),
            )?;
            Ok(())
        })
    }
}

fn configured_factory(
    base: &Path,
    compiled_default: &Path,
    config: &dyn Repository,
) -> Result<Factory, ConfigError> {
    let paths = match config.get("view.paths") {
        Some(value) => {
            let invalid = || ConfigError::InvalidType {
                key: "view.paths".to_owned(),
                expected: "an array of non-empty directory paths",
            };
            value
                .as_array()
                .ok_or_else(invalid)?
                .iter()
                .map(|path| {
                    path.as_str()
                        .filter(|path| !path.trim().is_empty())
                        .map(|path| base.join(path))
                        .ok_or_else(invalid)
                })
                .collect::<Result<Vec<_>, _>>()?
        }
        None => vec![base.join("resources/views")],
    };
    let compiled = match config.get("view.compiled") {
        Some(value) => base.join(
            value
                .as_str()
                .filter(|path| !path.trim().is_empty())
                .ok_or(ConfigError::InvalidType {
                    key: "view.compiled".to_owned(),
                    expected: "a non-empty directory path",
                })?,
        ),
        None => compiled_default.to_owned(),
    };
    let debug = config
        .get("app.debug")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    Ok(
        Factory::new(FileViewFinder::new(paths).with_debug(debug), compiled)
            .with_embedded_namespace("errors", super::error_pages::VIEWS)
            .with_embedded_namespace("pagination", crate::pagination::VIEWS)
            .with_embedded_namespace("notifications", crate::notifications::messages::VIEWS)
            .with_embedded_namespace("auth", crate::auth::native_email_verification::VIEWS),
    )
}
