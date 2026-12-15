use crate::localization::text;

use std::io::{self, IsTerminal as _};

use openrust::{
    config::{Environment, Value},
    console::{
        ArtisanCommand as Command, CommandDefinition, CommandIo, ConsoleError, ConsoleFuture,
        Input, Output, Question, Table, Terminal,
    },
    contracts::{config::Repository, container::Container as _, foundation::Application as _},
    foundation::Application,
    support::facades::Artisan,
};
use zeroize::Zeroizing;

use crate::{
    search::Report,
    vanity_command::{Request, syntax},
};

struct VanityCommand(CommandDefinition);

pub(crate) const NAME: &str = "evm:wallet:vanity";
pub(crate) struct DesktopLaunch;

pub(crate) fn register() -> Result<(), ConsoleError> {
    let command = syntax(NAME);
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
    let password = read_password(&mut style, "password").await?;
    if new {
        let confirmation = read_password(&mut style, "confirm_password").await?;
        if *password != *confirmation {
            return Err(ConsoleError::new(text("password_mismatch")));
        }
    }
    Ok(password)
}

async fn read_password(
    style: &mut CommandIo<'_>,
    label: &str,
) -> Result<Zeroizing<String>, ConsoleError> {
    let mut question = Question::new(text(label), None)?;
    question
        .set_hidden(true)?
        .set_hidden_fallback(false)
        .set_trimmable(false);
    let answer = style.get_output().ask_question(&question).await?;
    let mut password = Zeroizing::new(match answer {
        Value::String(password) => password,
        _ => String::new(),
    });
    if password.ends_with('\n') {
        password.pop();
        if password.ends_with('\r') {
            password.pop();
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
            let desktop = app.container().bound::<DesktopLaunch>();
            let terminal = output.streams_to_terminal() && io::stdout().is_terminal();
            let decorated_terminal = terminal && output.is_decorated();
            let desktop_env = if desktop {
                let title = text("title");
                if decorated_terminal {
                    CommandIo::new(input, output).get_output().title(&title)?;
                } else {
                    output
                        .write_raw(&format!("{title}\n\n"))
                        .map_err(ConsoleError::from_source)?;
                }
                Some(
                    app.make::<Environment>()
                        .await
                        .map_err(ConsoleError::from_source)?,
                )
            } else {
                None
            };
            let desktop_option = |variable| -> Result<Option<&str>, ConsoleError> {
                let Some(env) = &desktop_env else {
                    return Ok(None);
                };
                Ok(env
                    .get_utf8(variable)
                    .map_err(ConsoleError::from_source)?
                    .filter(|value| !value.is_empty()))
            };
            let resume = desktop_option("EVM_WALLET_VANITY_RESUME")?;
            let count = desktop_option("EVM_WALLET_VANITY_COUNT")?;
            let request = Request::parse(
                |key| {
                    input
                        .option(key)
                        .and_then(|value| value.as_str().map(str::to_owned))
                        .or_else(|| match key {
                            "resume" => resume.map(str::to_owned),
                            "count" => count.map(str::to_owned),
                            _ => None,
                        })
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
            let destination = desktop.then(|| app.base_path().join("wallets"));
            let progress = decorated_terminal.then(|| output.section().handle());
            let result = request
                .execute(
                    &app.storage_path("app/evm-wallet-vanity"),
                    &secret,
                    destination.as_deref(),
                    |report| {
                        let restore_progress = matches!(&report, Report::Hits(_));
                        match report {
                            Report::Progress(message) => {
                                if let Some(handle) = &progress
                                    && let Ok(mut section) = output.section_output(handle)
                                {
                                    let _ = section.overwrite(message.as_str());
                                }
                            }
                            event => {
                                let mut previous = String::new();
                                if let Some(handle) = &progress
                                    && let Ok(mut section) = output.section_output(handle)
                                {
                                    if restore_progress {
                                        previous = section.get_content();
                                    }
                                    let _ = section.clear(None);
                                }
                                match event {
                                    Report::Line(message) | Report::Hits(message) => {
                                        let _ = output.write_raw(&format!("{message}\n"));
                                    }
                                    Report::Details(rows) => {
                                        if terminal {
                                            let _ = render_details_table(output, rows);
                                        } else {
                                            for (label, value) in rows {
                                                let _ = output.write_raw(&format!(
                                                    "{} {value}\n",
                                                    text(label)
                                                ));
                                            }
                                        }
                                    }
                                    Report::Progress(_) => unreachable!(),
                                }
                                if !previous.is_empty()
                                    && let Some(handle) = &progress
                                    && let Ok(mut section) = output.section_output(handle)
                                {
                                    let _ = section.overwrite(previous.trim_end_matches('\n'));
                                }
                            }
                        }
                    },
                )
                .await;
            if let Some(handle) = &progress {
                output.section_output(handle)?.clear(None)?;
            }
            result.map_err(ConsoleError::from_source)
        })
    }
}

fn render_details_table(
    output: &mut Output,
    rows: Vec<(&'static str, String)>,
) -> Result<(), ConsoleError> {
    // 预留两个单元格的内边距和三条边框。
    let content_width = Terminal::new().get_width().max(16) - 7;
    let label_width = (content_width / 2).min(24);
    let mut table = Table::new(output)?;
    table
        .set_headers([text("detail_item"), text("detail_value")])
        .set_rows(rows.into_iter().map(|(label, value)| [text(label), value]));
    table.set_column_max_width(0, label_width)?;
    table.set_column_max_width(1, content_width - label_width)?;
    table.render()
}
