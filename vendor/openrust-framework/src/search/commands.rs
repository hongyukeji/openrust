use clap::{Arg, ArgAction, Command as Syntax};
use serde_json::Value;

use crate::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input,
        Output,
    },
    foundation::Application,
};

use super::{__Registration, engine, queued};

#[derive(Clone, Copy)]
enum Operation {
    Import,
    Flush,
    SyncIndex,
    DeleteIndex,
}

struct SearchCommand(CommandDefinition, Operation);

pub(crate) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    for (operation, name, description) in [
        (Operation::Import, "search:import", "导入模型记录到搜索索引"),
        (Operation::Flush, "search:flush", "清空模型的搜索索引"),
        (
            Operation::SyncIndex,
            "search:index",
            "创建搜索索引并更新设置",
        ),
        (
            Operation::DeleteIndex,
            "search:delete-index",
            "删除搜索索引",
        ),
    ] {
        let value_name = if matches!(operation, Operation::DeleteIndex) {
            "NAME"
        } else {
            "MODEL"
        };
        let mut syntax = Syntax::new(name).about(description).arg(
            Arg::new("model")
                .value_name(value_name)
                .required(!matches!(operation, Operation::SyncIndex)),
        );
        if matches!(operation, Operation::Import) {
            syntax = syntax.arg(
                Arg::new("fresh")
                    .long("fresh")
                    .action(ArgAction::SetTrue)
                    .help("导入前清空索引"),
            );
        }
        artisan.add_command(Box::new(SearchCommand(
            CommandDefinition::new(syntax),
            operation,
        )))?;
    }
    Ok(())
}

impl Command for SearchCommand {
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
            self.1
                .run(app, input, output)
                .await
                .map_err(|error| ConsoleError::new(error.to_string()))?;
            Ok(0)
        })
    }
}

impl Operation {
    async fn run(self, app: &Application, input: &Input, output: &mut Output) -> crate::Result<()> {
        let name = input
            .matches()
            .get_one::<String>("model")
            .map(String::as_str);
        let config = app.configuration_repository()?;
        let (driver, _) = engine::configured(config.as_ref());
        if matches!(self, Self::DeleteIndex) {
            let name = name.expect("clap 要求索引名称");
            if let Some(engine) = engine::current(app.container_handle()).await? {
                let name = match named(name) {
                    Some(registration) => (registration.index_of)().name,
                    None => {
                        let prefix = config.get("search.prefix");
                        let prefix = prefix.as_ref().and_then(Value::as_str).unwrap_or_default();
                        if name.starts_with(prefix) {
                            name.to_owned()
                        } else {
                            format!("{prefix}{name}")
                        }
                    }
                };
                if engine.delete_index(&name).await? {
                    output.info(&format!("已删除搜索索引 `{name}`"));
                } else {
                    output.info(&format!("搜索索引 `{name}` 不存在"));
                }
            } else {
                no_indexes(output, &driver);
            }
            return Ok(());
        }

        let registrations = match name {
            Some(name) => vec![named(name).ok_or_else(|| unknown_model(name))?],
            None => inventory::iter::<__Registration>.into_iter().collect(),
        };
        let engine = engine::current(app.container_handle()).await?;
        if matches!(self, Self::Import) {
            let registration = registrations[0];
            let fresh = input.matches().get_flag("fresh");
            let queued = queued::enabled(config.as_ref());
            if driver == "discard" {
                no_indexes(output, &driver);
                return Ok(());
            }
            let has_index = engine.is_some();
            let index = (registration.index_of)();
            let rows = (registration.import)(engine, config, fresh).await?;
            if !has_index && index.dimensions.is_none() {
                no_indexes(output, &driver);
            } else if !has_index {
                let status = if queued {
                    "已排队生成"
                } else {
                    "已生成"
                };
                output.info(&format!(
                    "{status}模型 `{}` 的 {rows} 条记录的搜索向量",
                    registration.model
                ));
            } else {
                let model = registration.model;
                let status = if queued {
                    "已排队导入"
                } else {
                    "已导入"
                };
                output.info(&format!(
                    "{status}模型 `{model}` 的 {rows} 条记录到搜索索引 `{}`",
                    index.name
                ));
            }
            return Ok(());
        }

        let Some(engine) = engine else {
            no_indexes(output, &driver);
            return Ok(());
        };
        if registrations.is_empty() {
            output.info("没有找到声明 `#[model(searchable)]` 的模型");
        }
        for registration in registrations {
            let index = (registration.index_of)();
            if matches!(self, Self::Flush) {
                engine.flush(&index).await?;
                output.info(&format!("已清空搜索索引 `{}`", index.name));
            } else {
                engine.sync_index(&index).await?;
                output.info(&format!("已同步搜索索引 `{}`", index.name));
            }
        }
        Ok(())
    }
}

fn named(name: &str) -> Option<&'static __Registration> {
    let mut registrations = inventory::iter::<__Registration>.into_iter();
    registrations
        .find(|entry| entry.model == name || entry.index == name || (entry.index_of)().name == name)
}

fn unknown_model(name: &str) -> crate::Error {
    let mut models = inventory::iter::<__Registration>
        .into_iter()
        .map(|entry| entry.model)
        .collect::<Vec<_>>();
    models.sort_unstable();
    if models.is_empty() {
        crate::fail(format!(
            "找不到可搜索模型 `{name}`，应用没有声明 `#[model(searchable)]` 的模型"
        ))
    } else {
        crate::fail(format!(
            "找不到可搜索模型 `{name}`，已注册的模型为 {}",
            models.join("、")
        ))
    }
}

fn no_indexes(output: &mut Output, driver: &str) {
    output.info(&format!("搜索引擎 `{driver}` 无独立索引"));
}
