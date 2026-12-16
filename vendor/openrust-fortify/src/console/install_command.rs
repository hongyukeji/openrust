use openrust::{
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    foundation::{
        Application,
        console::source_edit::{UserModelSource, insert_before, read, replace},
    },
};
use std::path::{Path, PathBuf};

pub struct InstallCommand(CommandDefinition);
impl Default for InstallCommand {
    fn default() -> Self {
        Self(CommandDefinition::new(
            clap::Command::new("fortify:install").about("Install all of the Fortify resources"),
        ))
    }
}
impl Command for InstallCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        app: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let installation =
                openrust::foundation::console::installation::SourceInstallation::new(app)?;
            install_resources(&installation, false, None, output).await?;
            output.info("Fortify scaffolding installed successfully.");
            output.info("Rebuild the application, then run pending migrations. Configure views or set fortify.views=false. The default User requires email-verification routes.");
            Ok(0)
        })
    }
}

type Edit = (PathBuf, String, String);
fn manual(path: &Path, detail: &str) -> ConsoleError {
    ConsoleError::new(format!(
        "Cannot configure {} automatically: {detail}. Register Fortify manually.",
        path.display()
    ))
}
fn module(source: &str, name: &str) -> String {
    if source.contains(&format!("openrust::register_extension! {{ \"fortify\", pub(crate) mod {name}; }}")) || source.lines().any(|line| matches!(line.trim(), value if value == format!("mod {name};") || value == format!("pub(crate) mod {name};") || value == format!("pub mod {name};"))) {
        source.to_owned()
    } else {
        format!("{source}\nopenrust::register_extension! {{ \"fortify\", pub(crate) mod {name}; }}\n")
    }
}
fn plan(root: &Path) -> Result<Vec<Edit>, ConsoleError> {
    let mut edits = Vec::new();
    for (relative, name) in [
        ("app/mod.rs", "actions"),
        ("app/providers/mod.rs", "fortify_service_provider"),
        ("config/mod.rs", "fortify"),
    ] {
        let path = root.join(relative);
        let previous = read(&path)?;
        let updated = module(&previous, name);
        if updated != previous {
            edits.push((path, previous, updated));
        }
    }
    let actions = root.join("app/actions/mod.rs");
    if actions.exists() {
        let previous = read(&actions)?;
        let updated = module(&previous, "fortify");
        if previous != updated {
            edits.push((actions, previous, updated));
        }
    }
    let path = root.join("bootstrap/providers.rs");
    let previous = read(&path)?;
    let package = "openrust_fortify::FortifyServiceProvider";
    let application = "crate::app::providers::fortify_service_provider::FortifyServiceProvider";
    let compact: String = previous.chars().filter(|c| !c.is_whitespace()).collect();
    let missing: Vec<_> = [package, application]
        .into_iter()
        .filter(|provider| {
            !compact.contains(&format!("Box::new({provider})"))
                && !compact.contains(&format!("Box::new({provider},)"))
        })
        .collect();
    if !missing.is_empty() {
        let mut updated = previous.clone();
        for provider in missing {
            updated = openrust::foundation::console::source_edit::append_registration(
                &updated,
                &path,
                &format!("@ \"fortify\" => Box::new({provider}),"),
            )
            .map_err(|_| manual(&path, "missing or ambiguous provider vector"))?;
        }
        edits.push((path, previous, updated));
    }
    let path = root.join("config/mod.rs");
    let previous = read(&path)?;
    if !previous.contains("fortify::load(") || !previous.contains("fortify::options()") {
        let updated = insert_before(
            &previous,
            &path,
            r#"openrust::register_extension! ("fortify", {
        values.insert("fortify".to_owned(), fortify::load(env, &values["app"])?);
        values.insert("fortify-options".to_owned(), fortify::options());
    });"#,
            |line| line.trim() == "Ok(values)",
        )?;
        // The declaration planned above and the map edit target the same source.
        let updated = module(&updated, "fortify");
        edits.retain(|(target, _, _)| target != &path);
        edits.push((path, previous, updated));
    }
    let path = root.join("app/models/user.rs");
    let previous = read(&path)?;
    let mut updated = UserModelSource::parse(&previous)?.with_clone()?;
    updated = UserModelSource::parse(&updated)?.with_private_columns(&[
        ("two_factor_secret", "String"),
        ("two_factor_recovery_codes", "String"),
        ("two_factor_confirmed_at", "openrust::time::Timestamp"),
    ])?;
    updated = UserModelSource::parse(&updated)?
        .with_hidden(&["two_factor_secret", "two_factor_recovery_codes"])?;
    for capability in [
        "openrust_fortify::TwoFactorAuthenticatable",
        "openrust_fortify::passkeys::PasskeyAuthenticatable",
    ] {
        if !UserModelSource::parse(&updated)?.implements(capability) {
            updated.push_str(&format!(
                "\n#[openrust::extension(\"fortify\")]\nimpl {capability} for User {{}}\n"
            ));
        }
    }
    if previous != updated {
        edits.push((path, previous, updated));
    }
    Ok(edits)
}

pub(crate) fn initialize<'a>(
    installation: &'a openrust::foundation::console::installation::SourceInstallation<'a>,
    options: openrust::foundation::console::installation::InstallationOptions<'a>,
    output: &'a mut Output,
) -> ConsoleFuture<'a, Result<(), ConsoleError>> {
    Box::pin(install_resources(
        installation,
        options.force,
        Some(options.extensions.iter().any(|name| name == "passkeys")),
        output,
    ))
}
async fn install_resources(
    installation: &openrust::foundation::console::installation::SourceInstallation<'_>,
    force: bool,
    passkeys: Option<bool>,
    output: &mut Output,
) -> Result<(), ConsoleError> {
    let root = installation.root();
    plan(root)?;
    let configure_headless =
        passkeys.is_some() && (force || !root.join("config/fortify.rs").exists());
    for tag in ["fortify-config", "fortify-support", "fortify-migrations"] {
        installation
            .publish(tag, force && tag != "fortify-migrations", output)
            .await?;
    }
    for (path, previous, updated) in plan(root)? {
        let updated = if previous.contains("\r\n") {
            updated.replace("\r\n", "\n").replace('\n', "\r\n")
        } else {
            updated
        };
        replace(&path, &previous, &updated)?;
    }
    crate::starter::install::wire_deletion_module(root)?;
    if configure_headless {
        let path = root.join("config/fortify.rs");
        let previous = read(&path)?;
        let updated = previous
            .replace("\"views\":true", "\"views\":false")
            .replace(
                "\"features\":[\"registration\"",
                "\"features\":[\"email-verification\",\"registration\"",
            );
        let updated = if passkeys == Some(false) {
            updated.replace(",\"passkeys\"]", "]")
        } else {
            updated
        };
        replace(&path, &previous, &updated)?;
    }
    Ok(())
}
