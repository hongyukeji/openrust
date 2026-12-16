use std::{
    collections::BTreeMap,
    error::Error,
    ffi::OsString,
    io::{self, IsTerminal, Write as _},
    path::Path,
    sync::Arc,
};

use openrust::{
    config::{ConfigError, Environment, Value},
    console,
    contracts::{console::Kernel as _, container::Container as _, foundation::Application as _},
    foundation::{Application, console::Kernel},
    localization::{bundled_locale, system_locale},
};
use serde_json::json;

use crate::{EvmWalletVanityServiceProvider, command::DesktopLaunch, localization::text};

pub async fn run(arguments: Vec<OsString>) -> Result<i32, Box<dyn Error + Send + Sync>> {
    let desktop = cfg!(windows) && arguments.is_empty();
    let mut builder = Application::configure_at(Application::infer_base_path(None)?)
        .with_console_only()
        .with_config(configuration)
        .with_providers(vec![Box::new(EvmWalletVanityServiceProvider)])
        .registered(|app| {
            let storage = app.storage_path("");
            app.use_storage_path(app.base_path().join(storage))?;
            Ok(())
        });
    if desktop {
        builder = builder.registered(|app| {
            app.container().instance(Arc::new(DesktopLaunch))?;
            Ok(())
        });
    }
    let mut kernel = Kernel::new(
        builder.try_create()?,
        console::Application::for_executable("evm-wallet-vanity"),
    );
    let arguments: Vec<_> = std::iter::once(OsString::from(crate::command::NAME))
        .chain(arguments)
        .collect();
    let status = kernel.run_terminal(&arguments).await?;
    if desktop && io::stdin().is_terminal() {
        let prompt = kernel
            .get_application()
            .scope(async { text("press_enter") })
            .await;
        writeln!(io::stdout(), "\n{prompt}")?;
        io::stdin().read_line(&mut String::new())?;
    }
    Ok(status)
}

fn configuration(_: &Path, env: &Environment) -> Result<BTreeMap<String, Value>, ConfigError> {
    let locale = env
        .get_utf8("APP_LOCALE")?
        .filter(|locale| !locale.trim().is_empty())
        .map(|locale| bundled_locale(locale).unwrap_or_else(|| "zh-Hans".to_owned()))
        .unwrap_or_else(|| system_locale("zh-Hans"));
    Ok(BTreeMap::from([(
        "app".into(),
        json!({ "locale": locale, "fallback_locale": "zh-Hans" }),
    )]))
}
