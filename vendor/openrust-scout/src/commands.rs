use clap::{Arg, ArgAction, Command as Syntax, builder::NonEmptyStringValueParser};
use openrust::{
    console::{Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output},
    foundation::Application,
    support::facades::Artisan,
};

use crate::engine_manager::{IndexOperation, has_no_index};

#[derive(Clone, Copy)]
enum Operation {
    Import,
    Flush,
    CreateIndex,
    DeleteIndex,
}

struct ScoutCommand(CommandDefinition, Operation);
pub(crate) fn register() -> Result<(), ConsoleError> {
    for (name, operation, description) in [
        (
            "scout:import",
            Operation::Import,
            "Import the given model into the search index",
        ),
        (
            "scout:flush",
            Operation::Flush,
            "Flush all of the model's records from the index",
        ),
        ("scout:index", Operation::CreateIndex, "创建 Scout 搜索索引"),
        (
            "scout:delete-index",
            Operation::DeleteIndex,
            "删除 Scout 搜索索引",
        ),
    ] {
        let argument = match operation {
            Operation::Import | Operation::Flush => "model",
            Operation::CreateIndex | Operation::DeleteIndex => "name",
        };
        let mut syntax = Syntax::new(name)
            .about(description)
            .arg(Arg::new(argument).required(true));
        if matches!(operation, Operation::CreateIndex | Operation::DeleteIndex) {
            syntax = syntax.mut_arg(argument, |arg| {
                arg.value_parser(NonEmptyStringValueParser::new())
            });
        }
        if matches!(operation, Operation::Import) {
            syntax = syntax
                .arg(
                    Arg::new("chunk")
                        .short('c')
                        .long("chunk")
                        .value_parser(clap::value_parser!(u64)),
                )
                .arg(Arg::new("fresh").long("fresh").action(ArgAction::SetTrue));
        }
        if matches!(operation, Operation::CreateIndex) {
            syntax = syntax.arg(
                Arg::new("key")
                    .short('k')
                    .long("key")
                    .value_parser(NonEmptyStringValueParser::new())
                    .help("索引主键名称"),
            );
        }
        Artisan::add(Box::new(ScoutCommand(
            CommandDefinition::new(syntax),
            operation,
        )))?;
    }
    Ok(())
}
fn error(e: impl std::fmt::Display) -> ConsoleError {
    ConsoleError::new(e.to_string())
}
impl Command for ScoutCommand {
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
            let manager = app.make::<crate::EngineManager>().await.map_err(error)?;
            if matches!(self.1, Operation::CreateIndex | Operation::DeleteIndex) {
                return self.1.manage_index(&manager, input, output).await;
            }
            let name = input
                .matches()
                .get_one::<String>("model")
                .expect("required model");
            let registration = manager
                .models
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .get(name)
                .cloned()
                .ok_or_else(|| error(format!("Scout model [{name}] is not registered")))?;
            if matches!(self.1, Operation::Import) {
                if input.matches().get_flag("fresh") {
                    (registration.flush)().await.map_err(error)?;
                }
                let count = (registration.import)(input.matches().get_one::<u64>("chunk").copied())
                    .await
                    .map_err(error)?;
                output.info(&format!("[{name}] models imported: {count}"));
            } else {
                (registration.flush)().await.map_err(error)?;
                output.info(&format!("All [{name}] records have been flushed."));
            }
            Ok(0)
        })
    }
}

impl Operation {
    async fn manage_index(
        self,
        manager: &std::sync::Arc<crate::EngineManager>,
        input: &Input,
        output: &mut Output,
    ) -> Result<i32, ConsoleError> {
        let name = input
            .matches()
            .get_one::<String>("name")
            .expect("clap 要求索引名称");
        let registration = manager
            .models
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(name)
            .cloned();
        let driver = manager.get_default_driver();
        let (index, manage, model) = match registration {
            Some(model) => {
                let (index, uses_soft_deletes) = (model.index_target)(manager).map_err(error)?;
                (
                    index,
                    Some(model.manage_index),
                    Some((name.as_str(), uses_soft_deletes)),
                )
            }
            None => {
                let prefix = manager.prefix();
                let name = if name.starts_with(&prefix) {
                    name.clone()
                } else {
                    format!("{prefix}{name}")
                };
                (name, manager.index_engine(&driver), None)
            }
        };
        let create = matches!(self, Self::CreateIndex);
        let operation = if create {
            IndexOperation::Create {
                primary_key: input.matches().get_one::<String>("key").map(String::as_str),
                model,
            }
        } else {
            IndexOperation::Delete
        };
        let managed = match manage {
            Some(manage) => manage(manager, &driver, &index, operation)
                .await
                .map_err(error)?,
            None if has_no_index(&driver) => false,
            None => {
                return Err(error(format!(
                    "Scout 引擎 `{driver}` 未注册按索引名管理 `{index}` 的入口"
                )));
            }
        };
        if managed {
            let action = if create { "已创建" } else { "已删除" };
            output.info(&format!("{action} Scout 搜索索引 `{index}`"));
        } else {
            output.info(&format!("Scout 引擎 `{driver}` 无独立索引 `{index}`"));
        }
        Ok(0)
    }
}
