use std::fmt::Write;

use crate::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output, generator_command::snake_case,
    },
    database::eloquent::__ModelDescription,
    foundation::Application,
};
use clap::{Arg, ArgAction, Command as Syntax};

pub(super) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    let syntax = Syntax::new("model:show")
        .about("查看已编译模型的静态声明")
        .arg(Arg::new("model").required(true))
        .arg(Arg::new("module").long("module"))
        .arg(Arg::new("json").long("json").action(ArgAction::SetTrue));
    artisan.add_command(Box::new(ModelShowCommand(CommandDefinition::new(syntax))))
}

struct ModelShowCommand(CommandDefinition);

impl Command for ModelShowCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        _: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let name = input
                .matches()
                .get_one::<String>("model")
                .expect("required model");
            let parts = super::model_make_command::validated_parts(name)?;
            let class = parts.last().expect("validated");
            let path = parts
                .iter()
                .map(|part| snake_case(part))
                .collect::<Vec<_>>()
                .join("::");
            let module = input
                .matches()
                .get_one::<String>("module")
                .map(|raw| super::source_edit::module_name(raw))
                .transpose()?;
            let suffix = match &module {
                Some(name) => format!("module_{name}::models::{path}"),
                None => format!("::app::models::{path}"),
            };
            let mut models = inventory::iter::<__ModelDescription>
                .into_iter()
                .filter(|entry| {
                    entry.class == *class
                        && if module.is_some() {
                            entry.module == suffix
                        } else {
                            entry.module.ends_with(&suffix)
                        }
                });
            let model = models
                .next()
                .ok_or_else(|| ConsoleError::new(format!("找不到已编译的模型 [{name}]")))?;
            if models.next().is_some() {
                return Err(ConsoleError::new(format!(
                    "模型路径 [{name}] 存在多个已编译类型"
                )));
            }
            let mut description = (model.describe)();
            description["model"] = parts.join("/").into();
            description["columns"] = serde_json::json!(model.columns);
            if input.matches().get_flag("json") {
                writeln!(output.stdout, "{description}").expect("writing to String");
            } else {
                for (key, value) in description.as_object().expect("model description") {
                    writeln!(output.stdout, "{key:<16} {value}").expect("writing to String");
                }
            }
            Ok(0)
        })
    }
}
