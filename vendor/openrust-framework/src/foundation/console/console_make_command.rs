use std::{borrow::Cow, path::PathBuf};

use clap::{Arg, ArgAction, Command as Syntax};

use crate::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, GeneratorCommand, Input, Output,
        generator_command::{Stub, snake_case, source_name_parts, write_generated},
    },
    contracts::foundation::Application as _,
    foundation::Application,
    support::Str,
};

use super::{
    source_edit::{file_error, lock_source, module_declaration, module_identifier},
    test_make_command,
};

pub(super) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    artisan.add_command(Box::new(ConsoleMakeCommand(CommandDefinition::new(
        Syntax::new("make:command")
            .about("Create a new Artisan command")
            .arg(
                Arg::new("name")
                    .required(true)
                    .help("The name of the command type"),
            )
            .arg(
                Arg::new("command")
                    .long("command")
                    .help("The terminal command name"),
            )
            .arg(
                Arg::new("test")
                    .long("test")
                    .help("Generate an accompanying feature test")
                    .action(ArgAction::SetTrue),
            )
            .arg(
                Arg::new("force")
                    .short('f')
                    .long("force")
                    .help("Replace an existing command file")
                    .action(ArgAction::SetTrue),
            ),
    ))))
}

struct ConsoleMakeCommand(CommandDefinition);

impl Command for ConsoleMakeCommand {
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
            let path = self.get_path(app, command_type(input), input)?;
            let relative = path
                .strip_prefix(app.base_path())
                .unwrap_or(&path)
                .to_owned();
            let force = input.matches().get_flag("force");
            let code = self.get_stub(app, input)?;
            let root = app.base_path().to_owned();
            let name = command_type(input).to_owned();
            tokio::task::spawn_blocking(move || {
                let _lock = lock_source(&root)?;
                let mut directory = root.join("app/console/commands");
                let mut changes = Vec::new();
                let mut parts = validated_parts(&name)?.peekable();
                while let Some(part) = parts.next() {
                    let module = snake_case(part);
                    let child = directory.join(&module);
                    let conflict = if parts.peek().is_some() {
                        child.with_extension("rs")
                    } else {
                        child.join("mod.rs")
                    };
                    if conflict
                        .try_exists()
                        .map_err(|error| file_error(&conflict, error))?
                    {
                        return Err(ConsoleError::new(format!(
                            "模块路径冲突：{}",
                            conflict.display()
                        )));
                    }
                    if let Some(edit) = module_declaration(
                        &directory.join("mod.rs"),
                        &module_identifier(&module),
                        false,
                        false,
                    )? {
                        changes.push(edit);
                    }
                    directory = child;
                }
                if changes.is_empty()
                    || std::fs::read(&path).ok().as_deref() != Some(code.as_bytes())
                {
                    write_generated(&path, code.as_bytes(), force)
                        .map_err(|error| file_error(&path, error))?;
                }
                for edit in changes.into_iter().rev() {
                    edit.apply()?;
                }
                Ok::<_, ConsoleError>(())
            })
            .await
            .map_err(|error| ConsoleError::new(error.to_string()))?
            .map_err(|error| ConsoleError::new(format!("{}: {error}", relative.display())))?;
            output.info(&format!(
                "Console command [{}] created successfully.",
                relative.display()
            ));
            output.stdout.push_str("重新构建应用以加载新命令。\n");
            if input.matches().get_flag("test") {
                let name = command_type(input);
                let name = name.strip_suffix(".rs").unwrap_or(name).replace('\\', "/");
                let test = format!("Console/Commands/{name}Test");
                test_make_command::generate_matching(app, &test, force, output)
                    .await
                    .map_err(|error| ConsoleError::new(format!(
                        "Command created. Could not generate its test: {error} Retry with make:test {test}."
                    )))?;
            }
            Ok(0)
        })
    }
}

impl GeneratorCommand for ConsoleMakeCommand {
    fn get_path(&self, app: &Application, name: &str, _: &Input) -> Result<PathBuf, ConsoleError> {
        let mut path = app.base_path().join("app/console/commands");
        path.extend(validated_parts(name)?.map(snake_case));
        Ok(path.with_extension("rs"))
    }

    fn get_stub(
        &self,
        app: &Application,
        input: &Input,
    ) -> Result<Cow<'static, str>, ConsoleError> {
        let class = validated_parts(command_type(input))?
            .last()
            .expect("validated name");
        let command = input
            .matches()
            .get_one::<String>("command")
            .filter(|command| !command.is_empty())
            .cloned()
            .unwrap_or_else(|| format!("app:{}", Str::kebab(class)));
        if !command.split(':').all(|part| {
            part.as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        }) {
            return Err(ConsoleError::new(
                "Use a command name such as app:send-report.",
            ));
        }

        let template = Stub::Console
            .load(app.base_path())
            .map_err(|error| ConsoleError::new(error.to_string()))?;
        Ok(Cow::Owned(
            template
                .replace("{{class}}", class)
                .replace("{{function}}", &module_identifier(&snake_case(class)))
                .replace("{{command}}", &command),
        ))
    }
}

fn command_type(input: &Input) -> &str {
    input
        .matches()
        .get_one::<String>("name")
        .expect("name required by Clap")
}

fn validated_parts(name: &str) -> Result<impl Iterator<Item = &str>, ConsoleError> {
    source_name_parts(name, "Use a PascalCase command type, such as SendReport.")
}
