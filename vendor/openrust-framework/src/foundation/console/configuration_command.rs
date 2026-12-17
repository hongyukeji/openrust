use std::fmt::Write as _;

use clap::Arg;

use crate::{
    config::Value,
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output,
    },
    contracts::foundation::Application as _,
    foundation::Application,
};

struct ConfigurationShowCommand(CommandDefinition);

struct ConfigurationMakeCommand(CommandDefinition);

impl Command for ConfigurationMakeCommand {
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
                .expect("配置名为必填项");
            if !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                || syn::parse_str::<syn::Ident>(name).is_err()
                || name == "gen"
            {
                return Err(ConsoleError::new(
                    "请使用有效的 Rust 小写模块名，例如 billing_rules",
                ));
            }
            let root = app.base_path().to_owned();
            let module = name.clone();
            tokio::task::spawn_blocking(move || make_config(&root, &module))
                .await
                .map_err(|error| ConsoleError::new(error.to_string()))??;
            output.info(&format!("已注册 config/{name}.rs，重新编译应用后生效"));
            Ok(0)
        })
    }
}

fn make_config(root: &std::path::Path, name: &str) -> Result<(), ConsoleError> {
    use super::{
        installation::SourceInstallation,
        source_edit::{file_error, lock_manifest},
    };
    use crate::console::generator_command::write_generated;
    const STUB: &str = include_str!("stubs/config.rs.stub");
    let _lock = lock_manifest(root)?;
    let directory = root.join("config");
    let path = directory.join(format!("{name}.rs"));
    if directory.is_symlink()
        || directory.join("mod.rs").is_symlink()
        || directory.join(name).join("mod.rs").exists()
    {
        return Err(ConsoleError::new(
            "配置模块路径存在冲突，请检查 config 目录",
        ));
    }
    let loader = super::source_edit::read(&directory.join("mod.rs"))?;
    let compact: String = loader.split_whitespace().collect();
    if compact.contains(&format!("(\"{name}\".")) {
        return Err(ConsoleError::new(format!(
            "配置键 {name} 已存在，请检查 config/mod.rs"
        )));
    }
    write_generated(&path, STUB.as_bytes(), false).map_err(|e| file_error(&path, e))?;
    if let Err(error) = SourceInstallation::configuration(root, name, None) {
        if std::fs::read(&path).is_ok_and(|content| content == STUB.as_bytes()) {
            std::fs::remove_file(&path).map_err(|e| file_error(&path, e))?;
        }
        return Err(error);
    }
    Ok(())
}

impl Command for ConfigurationShowCommand {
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
            let key = input
                .matches()
                .get_one::<String>("config")
                .expect("required configuration key");
            let value = app
                .config()
                .map_err(|source| ConsoleError::new(source.to_string()))?
                .get(key)
                .ok_or_else(|| {
                    ConsoleError::new(format!("Configuration file or key {key} does not exist."))
                })?;
            output.stdout.push('\n');
            if matches!(value, Value::Array(_) | Value::Object(_)) {
                writeln!(output.stdout, "  {key}").expect("writing to String");
                render(&mut output.stdout, "", &value);
            } else {
                render(&mut output.stdout, key, &value);
            }
            output.stdout.push('\n');
            Ok(0)
        })
    }
}

fn render(output: &mut String, key: &str, value: &Value) {
    let child = |name: &str| {
        if key.is_empty() {
            name.to_owned()
        } else {
            format!("{key}.{name}")
        }
    };
    match value {
        Value::Object(items) if !items.is_empty() => {
            for (name, value) in items {
                render(output, &child(name), value);
            }
        }
        Value::Array(items) if !items.is_empty() => {
            for (index, value) in items.iter().enumerate() {
                render(output, &child(&index.to_string()), value);
            }
        }
        Value::Object(_) | Value::Array(_) if key.is_empty() => {}
        Value::Object(_) | Value::Array(_) => {
            let _ = writeln!(output, "  {key}  []");
        }
        Value::String(value) if !value.chars().any(char::is_control) => {
            let _ = writeln!(output, "  {key}  {value}");
        }
        _ => {
            let _ = writeln!(output, "  {key}  {value}");
        }
    }
}

pub(super) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    artisan.add_command(Box::new(ConfigurationMakeCommand(CommandDefinition::new(
        clap::Command::new("make:config")
            .visible_alias("config:make")
            .about("生成并注册应用配置模块")
            .arg(
                Arg::new("name")
                    .required(true)
                    .help("配置模块名，例如 billing_rules"),
            ),
    ))))?;
    artisan.add_command(Box::new(ConfigurationShowCommand(CommandDefinition::new(
        clap::Command::new("config:show")
            .about("Display all of the values for a given configuration file or key")
            .arg(
                Arg::new("config")
                    .required(true)
                    .help("The configuration file or key to show"),
            ),
    ))))
}
