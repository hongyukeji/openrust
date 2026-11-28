use crate::localization::text;

use openrust::{
    console::{Command, CommandDefinition, CommandIo, ConsoleError, ConsoleFuture, Input, Output},
    contracts::{config::Repository, container::Container as _, foundation::Application as _},
    foundation::Application,
    support::facades::Artisan,
};
use zeroize::Zeroizing;

use crate::vanity_command::{Request, syntax};

struct VanityCommand(CommandDefinition);

pub(crate) fn register() -> Result<(), ConsoleError> {
    let command = syntax("evm:wallet:vanity");
    Artisan::add(Box::new(VanityCommand(CommandDefinition::new(command))))?;
    Ok(())
}

async fn password(
    input: &Input,
    output: &mut Output,
    new: bool,
) -> Result<Zeroizing<String>, ConsoleError> {
    if !input.is_interactive() {
        return Err(ConsoleError::new(text("password_input")));
    }
    let mut style = CommandIo::new(input, output);
    let password = Zeroizing::new(
        style
            .secret_with(&text("password"), false)
            .await?
            .unwrap_or_default(),
    );
    if new {
        let confirmation = Zeroizing::new(
            style
                .secret_with(&text("confirm_password"), false)
                .await?
                .unwrap_or_default(),
        );
        if *password != *confirmation {
            return Err(ConsoleError::new(text("password_mismatch")));
        }
    }
    Ok(password)
}

impl Command for VanityCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        app: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let request = Request::parse(
                |key| {
                    input
                        .option(key)
                        .and_then(|value| value.as_str().map(str::to_owned))
                },
                input.option("estimate").and_then(|value| value.as_bool()) == Some(true),
                || {
                    let config = app
                        .container()
                        .get::<dyn Repository>("config")
                        .map_err(|error| crate::invalid(error.to_string()))?;
                    config
                        .get("evm_wallet_vanity")
                        .map(serde_json::from_value)
                        .transpose()
                        .map(Option::unwrap_or_default)
                        .map_err(Into::into)
                },
            )
            .map_err(ConsoleError::from_source)?;
            let secret = if let (true, Some(new)) = (
                input.option("password").and_then(|value| value.as_bool()) == Some(true),
                request.password_confirmation(),
            ) {
                password(input, output, new).await?
            } else {
                Zeroizing::default()
            };
            request
                .execute(
                    &app.storage_path("app/evm-wallet-vanity"),
                    &secret,
                    None,
                    |message| {
                        let _ = output.write_raw(&format!("{message}\n"));
                    },
                )
                .await
                .map_err(ConsoleError::from_source)
        })
    }
}
