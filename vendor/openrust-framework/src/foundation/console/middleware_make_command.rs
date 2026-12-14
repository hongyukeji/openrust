use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use clap::{Arg, ArgAction};

use crate::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input,
        Output,
        generator_command::{Stub, snake_case, source_name_parts, write_generated},
    },
    contracts::foundation::Application as _,
    foundation::Application,
};

use super::source_edit::{declare_module, file_error, lock_source, replace};

struct MiddlewareMakeCommand(CommandDefinition);

impl Command for MiddlewareMakeCommand {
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
            let name = input
                .matches()
                .get_one::<String>("name")
                .expect("required name");
            let force = input.matches().get_flag("force");
            let root = app.base_path().to_owned();
            let name = name.clone();
            let (path, written) =
                tokio::task::spawn_blocking(move || generate(&root, &name, force))
                    .await
                    .map_err(ConsoleError::from_source)??;
            if written {
                output.info(&format!("已创建中间件 [{}] 并声明模块。", path.display()));
            } else {
                output.stderr.push_str("中间件已存在。\n");
            }
            Ok(0)
        })
    }
}

fn generate(root: &Path, name: &str, force: bool) -> Result<(PathBuf, bool), ConsoleError> {
    let parts: Vec<_> = source_name_parts(
        name,
        "请使用 PascalCase 中间件类型名，例如 EnsureTenant 或 Admin/EnsureTenant。",
    )?
    .collect();
    let class = parts.last().expect("validated name");
    let code = Stub::Middleware
        .load(root)
        .map_err(ConsoleError::from_source)?
        .replace("{{class}}", class);

    let _lock = lock_source(root)?;
    let mut directory = PathBuf::from("app/http");
    let mut declarations = Vec::new();
    for (index, module) in std::iter::once(String::from("middleware"))
        .chain(parts.iter().map(|part| snake_case(part)))
        .enumerate()
    {
        let parent = root.join(&directory).join("mod.rs");
        let previous = match fs::read_to_string(&parent) {
            Ok(source) => Some(source),
            Err(error) if index > 0 && error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(file_error(&parent, error)),
        };
        let identifier = if syn::parse_str::<syn::Ident>(&module).is_ok() {
            module.clone()
        } else {
            format!("r#{module}")
        };
        let contents = previous.as_deref().unwrap_or_default();
        let updated = declare_module(contents, &identifier, None)?;
        if updated != contents {
            declarations.push((parent, previous, updated));
        }
        directory.push(module);
        let conflict = if index == parts.len() {
            root.join(&directory).join("mod.rs")
        } else {
            root.join(&directory).with_extension("rs")
        };
        if conflict
            .try_exists()
            .map_err(|error| file_error(&conflict, error))?
        {
            return Err(ConsoleError::new(format!(
                "{} 已定义同名模块。",
                conflict.display()
            )));
        }
    }

    let relative = directory.with_extension("rs");
    let source = root.join(&relative);
    // 已写入模板但尚未提交全部模块声明时，允许重试完成登记。
    let repair = !force
        && !declarations.is_empty()
        && fs::read(&source).ok().as_deref() == Some(code.as_bytes());
    if !repair {
        match write_generated(&source, code.as_bytes(), force) {
            Ok(()) => {}
            Err(error) if !force && error.kind() == ErrorKind::AlreadyExists => {
                return Ok((relative, false));
            }
            Err(error) => return Err(file_error(&source, error)),
        }
    }
    for (path, previous, updated) in declarations.into_iter().rev() {
        match previous {
            Some(previous) => replace(&path, &previous, &updated)?,
            None => write_generated(&path, updated.trim_start_matches('\n').as_bytes(), false)
                .map_err(|error| file_error(&path, error))?,
        }
    }
    Ok((relative, true))
}

pub(super) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    let syntax = clap::Command::new("make:middleware")
        .about("创建 HTTP 中间件")
        .arg(Arg::new("name").required(true).help("中间件类型名称"))
        .arg(
            Arg::new("force")
                .long("force")
                .short('f')
                .action(ArgAction::SetTrue)
                .help("覆盖已有中间件文件"),
        );
    artisan.add_command(Box::new(MiddlewareMakeCommand(CommandDefinition::new(
        syntax,
    ))))
}
