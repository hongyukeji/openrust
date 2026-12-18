use clap::{Arg, ArgAction, Command as Syntax};

use crate::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output,
    },
    database::seeder,
    foundation::Application,
};

pub(super) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    let flag = |name: &'static str| Arg::new(name).long(name).action(ArgAction::SetTrue);
    let definition = CommandDefinition::new(
        Syntax::new("db:seed")
            .about("Seed the database with records")
            .arg(Arg::new("seeder").value_name("class"))
            .arg(Arg::new("class").long("class"))
            .arg(
                Arg::new("module")
                    .long("module")
                    .conflicts_with_all(["class", "seeder"]),
            )
            .arg(Arg::new("database").long("database"))
            .arg(flag("force")),
    );
    artisan.add_command(Box::new(SeedCommand(definition)))
}

struct SeedCommand(CommandDefinition);

impl Command for SeedCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        application: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let matches = input.matches();
            if !super::super::confirm(application, matches)? {
                output.stdout.push_str(&crate::console::command_cancelled());
                output.stdout.push('\n');
                return Ok(1);
            }
            let name = matches
                .get_one::<String>("seeder")
                .or_else(|| matches.get_one::<String>("class"))
                .map(String::as_str);
            let database = matches.get_one::<String>("database").map(String::as_str);
            let selected = if let Some(module) = matches.get_one::<String>("module") {
                let module = crate::foundation::console::source_edit::module_name(module)?;
                let package = application
                    .package_manifest()
                    .packages()
                    .iter()
                    .find(|p| p.name == format!("module-{module}"))
                    .ok_or_else(|| ConsoleError::new("未发现已启用的模块"))?;
                let mut entries = inventory::iter::<seeder::__CompiledSeeder>
                    .into_iter()
                    .filter(|entry| entry.crate_name == package.library && entry.default);
                let entry = entries
                    .next()
                    .ok_or_else(|| ConsoleError::new("模块没有默认填充器"))?;
                if entries.next().is_some() {
                    return Err(ConsoleError::new("模块存在多个默认填充器"));
                }
                seeder::SelectedSeeder::Compiled(entry)
            } else {
                seeder::select(application, name)
                    .map_err(|error| ConsoleError::new(error.to_string()))?
            };
            seeder::run(application, database, selected, output).await?;
            Ok(0)
        })
    }
}
