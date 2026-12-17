use std::{fs, io, path::Path};

use crate::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output,
    },
    container::ServiceKey,
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
};

use super::{Factory, ViewError, ViewResult, compilers::Compiler, factory::is_blade_path};

struct ViewMakeCommand(CommandDefinition);

impl Command for ViewMakeCommand {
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
            let args = input.matches();
            let name = args.get_one::<String>("name").expect("视图名称为必填项");
            let name = name.trim().replace('\\', "/");
            let view = super::file_view_finder::relative_name(&name).map_err(console_error)?;
            let relative = Path::new("resources/views").join(view).with_extension(
                args.get_one::<String>("extension")
                    .expect("已设置默认扩展名"),
            );
            let target = app.base_path().join(&relative);
            let force = args.get_flag("force");
            let root = app.base_path().to_owned();
            tokio::task::spawn_blocking(move || {
                for path in target.ancestors().take_while(|path| *path != root) {
                    match fs::symlink_metadata(path) {
                        Ok(meta) if meta.is_symlink() => {
                            return Err(ConsoleError::new(format!(
                                "视图路径包含符号链接 {}",
                                path.display()
                            )));
                        }
                        Ok(_) => (),
                        Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                        Err(error) => return Err(console_error(error)),
                    }
                }
                let template = crate::console::generator_command::Stub::View
                    .load(&root)
                    .map_err(console_error)?;
                crate::console::generator_command::write_generated(
                    &target,
                    template.as_bytes(),
                    force,
                )
                .map_err(|error| ConsoleError::new(format!("{} {error}", target.display())))
            })
            .await
            .map_err(console_error)??;
            output.info(&format!("已创建视图 {}", relative.display()));
            Ok(0)
        })
    }
}

struct ViewCacheCommand {
    definition: CommandDefinition,
    precompile: bool,
}

impl Command for ViewCacheCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.definition
    }

    fn handle<'a>(
        &'a self,
        app: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let views = app
                .container()
                .get::<Factory>(ServiceKey::typed::<Factory>())
                .map_err(console_error)?;
            tokio::task::spawn_blocking({
                let precompile = self.precompile;
                move || {
                    views.compiler().clear()?;
                    if precompile {
                        for path in views.cache_paths() {
                            compile_directory(&views, &path)?;
                        }
                    }
                    Ok::<_, ViewError>(())
                }
            })
            .await
            .map_err(console_error)?
            .map_err(|error| {
                use std::error::Error as _;
                console_error(match error.source() {
                    Some(source) => format!("{error} {source}"),
                    None => error.to_string(),
                })
            })?;
            output.info(if self.precompile {
                "Blade templates cached successfully."
            } else {
                "Compiled views cleared successfully."
            });
            Ok(0)
        })
    }
}

fn compile_directory(views: &Factory, path: &Path) -> ViewResult<()> {
    let files = match fs::read_dir(path) {
        Ok(files) => files,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(ViewError::ReadFailed(error)),
    };
    for entry in files {
        let entry = entry.map_err(ViewError::ReadFailed)?;
        let kind = entry.file_type().map_err(ViewError::ReadFailed)?;
        let path = entry.path();
        if kind.is_dir() && entry.file_name() != "vendor" {
            compile_directory(views, &path)?;
        } else if kind.is_file() && is_blade_path(&path) {
            let path = path.canonicalize().map_err(ViewError::ReadFailed)?;
            views.compiler().compile(&path)?;
        }
    }
    Ok(())
}

fn console_error(error: impl std::fmt::Display) -> ConsoleError {
    ConsoleError::new(error.to_string())
}

pub(crate) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    artisan.add_command(Box::new(ViewMakeCommand(CommandDefinition::new(
        clap::Command::new("make:view")
            .about("创建 Blade 视图")
            .arg(
                clap::Arg::new("extension")
                    .long("extension")
                    .default_value("blade.html")
                    .value_parser(["blade.html", "html"])
                    .help("生成的视图扩展名"),
            )
            .arg(
                clap::Arg::new("name")
                    .required(true)
                    .help("视图名称，例如 admin.users.index"),
            )
            .arg(
                clap::Arg::new("force")
                    .long("force")
                    .short('f')
                    .action(clap::ArgAction::SetTrue)
                    .help("覆盖已有模板"),
            ),
    ))))?;
    for (name, about, precompile) in [
        (
            "view:cache",
            "Compile all of the application's Blade templates",
            true,
        ),
        ("view:clear", "Clear all compiled view files", false),
    ] {
        artisan.add_command(Box::new(ViewCacheCommand {
            definition: CommandDefinition::new(clap::Command::new(name).about(about)),
            precompile,
        }))?;
    }
    Ok(())
}
