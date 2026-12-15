use std::fmt::Write as _;

use clap::{Arg, ArgAction};
use serde_json::json;

use crate::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output,
    },
    foundation::Application,
};

struct AboutCommand(CommandDefinition);

impl Command for AboutCommand {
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
            let config = app
                .configuration_repository()
                .map_err(ConsoleError::from_source)?;
            let configured = |key: &str| {
                config
                    .get(key)
                    .and_then(|value| value.as_str().map(str::to_owned))
            };
            let database_connection = configured("database.default");
            let database_driver = database_connection
                .as_ref()
                .and_then(|name| configured(&format!("database.connections.{name}.driver")));
            let summary = json!({
                "application": configured("app.name"),
                "application_version": configured("app.version"),
                "framework_version": app.version(),
                "environment": configured("app.env"),
                "configuration_cached": app.configuration_is_cached(),
                "database_connection": database_connection,
                "database_driver": database_driver,
                "cache_store": configured("cache.default"),
                "session_driver": configured("session.driver"),
                "queue_connection": configured("queue.default"),
            });
            if input.matches().get_flag("json") {
                writeln!(output.stdout, "{summary}").expect("writing to String");
            } else {
                for (key, value) in summary.as_object().expect("summary object") {
                    let value = value
                        .as_str()
                        .filter(|value| !value.chars().any(char::is_control))
                        .map(str::to_owned)
                        .unwrap_or_else(|| value.to_string());
                    writeln!(output.stdout, "  {key}  {value}").expect("writing to String");
                }
            }
            Ok(0)
        })
    }
}

pub(super) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    artisan.add_command(Box::new(AboutCommand(CommandDefinition::new(
        clap::Command::new("about")
            .about("显示应用与运行环境摘要")
            .arg(Arg::new("json").long("json").action(ArgAction::SetTrue)),
    ))))
}
