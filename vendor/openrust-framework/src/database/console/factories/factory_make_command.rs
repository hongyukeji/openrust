use std::path::PathBuf;

use clap::{Arg, ArgAction, Command as Syntax};

use crate::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output,
        generator_command::{Stub, snake_case, write_generated},
    },
    contracts::foundation::Application as _,
    foundation::Application,
};

pub(crate) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    artisan.add_command(Box::new(FactoryMakeCommand(CommandDefinition::new(
        Syntax::new("make:factory")
            .about("Create a new Eloquent model factory")
            .arg(Arg::new("name").required(true))
            .arg(Arg::new("model").short('m').long("model"))
            .arg(
                Arg::new("typed")
                    .long("typed")
                    .action(ArgAction::SetTrue)
                    .help("为 #[model] 声明生成具名工厂"),
            )
            .arg(Arg::new("force").long("force").action(ArgAction::SetTrue)),
    ))))
}

struct FactoryMakeCommand(CommandDefinition);

impl Command for FactoryMakeCommand {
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
            let arguments = input.matches();
            let name = arguments
                .get_one::<String>("name")
                .expect("required by Clap");
            let parts = type_parts(name)?;
            let (class, namespaces) = parts.split_last().expect("validated name");
            let class = if class.ends_with("Factory") {
                (*class).to_owned()
            } else {
                format!("{class}Factory")
            };
            let model = match arguments.get_one::<String>("model") {
                Some(model) => model_import(&type_parts(model)?),
                None => {
                    let model = class.strip_suffix("Factory").expect("factory suffix");
                    let mut model_parts = namespaces.to_vec();
                    model_parts.extend(type_parts(model)?);
                    model_import(&model_parts)
                }
            };
            let mut relative = PathBuf::from("database/factories");
            relative.extend(namespaces.iter().map(|part| snake_case(part)));
            relative.push(format!("{}.rs", snake_case(&class)));
            let path = app.base_path().join(&relative);
            let stub = if arguments.get_flag("typed") {
                Stub::TypedFactory
            } else {
                Stub::Factory
            };
            let code = stub
                .load(app.base_path())
                .map_err(|error| ConsoleError::new(error.to_string()))?
                .replace("{{import}}", &model)
                .replace(
                    "{{model}}",
                    model.rsplit("::").next().expect("validated model"),
                )
                .replace("{{class}}", &class);
            let force = arguments.get_flag("force");
            tokio::task::spawn_blocking(move || write_generated(&path, code.as_bytes(), force))
                .await
                .map_err(|error| ConsoleError::new(error.to_string()))?
                .map_err(|error| ConsoleError::new(format!("{}: {error}", relative.display())))?;
            output.info(&format!(
                "Factory [{}] created successfully.",
                relative.display()
            ));
            Ok(0)
        })
    }
}

fn type_parts(name: &str) -> Result<Vec<&str>, ConsoleError> {
    let parts: Vec<_> = name.split(['/', '\\']).collect();
    if parts.iter().any(|part| {
        !part.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
            || !part.bytes().all(|byte| byte.is_ascii_alphanumeric())
            || matches!(
                snake_case(part).as_str(),
                "self" | "super" | "crate" | "mod"
            )
    }) {
        return Err(ConsoleError::new("Use a PascalCase model or factory name."));
    }
    Ok(parts)
}

fn model_import(parts: &[&str]) -> String {
    let class = *parts.last().expect("validated name");
    let mut import = String::from("crate::app::models");
    for part in parts {
        import.push_str("::");
        import.push_str(&snake_case(part));
    }
    import.push_str("::");
    import.push_str(class);
    import
}
