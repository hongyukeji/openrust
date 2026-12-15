use clap::{Arg, ArgAction, Command as Syntax, builder::NonEmptyStringValueParser};
use openrust::{
    console::{
        ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
    },
    foundation::Application,
    support::facades::Artisan,
};

use crate::{
    EngineManager,
    engine_manager::{IndexOperation, has_no_index},
};
use serde_json::Value;
use std::sync::Arc;

#[derive(Clone, Copy)]
enum Operation {
    Import,
    Flush,
    CreateIndex,
    DeleteIndex,
    SyncIndexSettings,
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
        (
            "scout:sync-index-settings",
            Operation::SyncIndexSettings,
            "同步 Scout 索引设置",
        ),
    ] {
        let mut syntax = Syntax::new(name).about(description);
        syntax = match operation {
            Operation::Import | Operation::Flush => syntax.arg(Arg::new("model").required(true)),
            Operation::CreateIndex | Operation::DeleteIndex => syntax.arg(
                Arg::new("name")
                    .required(true)
                    .value_parser(NonEmptyStringValueParser::new()),
            ),
            Operation::SyncIndexSettings => syntax.arg(
                Arg::new("driver")
                    .long("driver")
                    .value_parser(NonEmptyStringValueParser::new()),
            ),
        };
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
            if matches!(self.1, Operation::SyncIndexSettings) {
                return sync_index_settings(&manager, input, output).await;
            }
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
        manager: &Arc<EngineManager>,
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
            None => (
                manager.qualify_index(name),
                manager.index_engine(&driver),
                None,
            ),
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
        } else if driver == "typesense" && create {
            output.info(&format!("Typesense 集合 `{index}` 将在首次同步时创建"));
        } else if driver == "turbopuffer" && create {
            output.info(&format!(
                "Turbopuffer 命名空间 `{index}` 将在首次同步时创建"
            ));
        } else if driver == "algolia" && create {
            output.info(&format!("Algolia 索引 `{index}` 将在首次写入时创建"));
        } else {
            output.info(&format!("Scout 引擎 `{driver}` 无独立索引 `{index}`"));
        }
        Ok(0)
    }
}

async fn sync_index_settings(
    manager: &Arc<EngineManager>,
    input: &Input,
    output: &mut Output,
) -> Result<i32, ConsoleError> {
    let driver = input
        .matches()
        .get_one::<String>("driver")
        .cloned()
        .unwrap_or_else(|| manager.get_default_driver());
    let service = match driver.as_str() {
        "algolia" => "Algolia",
        "meilisearch" => "Meilisearch",
        _ => return Err(error(format!("Scout 引擎 `{driver}` 不支持同步索引设置"))),
    };
    let configured = manager
        .config
        .get(&format!("scout.{driver}.index-settings"));
    let indexes = match configured {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Object(values)) => values
            .into_iter()
            .map(|(name, settings)| (name, Some(settings)))
            .collect(),
        Some(Value::Array(names)) => names
            .into_iter()
            .map(|name| {
                name.as_str()
                    .filter(|name| !name.is_empty())
                    .map(|name| (name.to_owned(), None))
                    .ok_or_else(|| error("Scout 索引设置列表须使用非空的索引名称"))
            })
            .collect::<Result<Vec<_>, _>>()?,
        _ => return Err(error("Scout 索引设置配置须为对象或索引名称列表")),
    };
    if indexes.is_empty() {
        output.info(&format!("Scout 未配置 {service} 索引设置"));
        return Ok(0);
    }
    enum Engine {
        Algolia(crate::engines::AlgoliaEngine),
        Meilisearch(crate::engines::MeilisearchEngine),
    }
    let engine = if driver == "algolia" {
        Engine::Algolia(manager.algolia().map_err(error)?)
    } else {
        Engine::Meilisearch(manager.meilisearch().map_err(error)?)
    };
    let mut updates = Vec::with_capacity(indexes.len());
    for (name, settings) in indexes {
        let registration = manager
            .models
            .read()
            .unwrap_or_else(|cause| cause.into_inner())
            .get(&name)
            .cloned();
        let (index, uses_soft_deletes) = match registration {
            Some(model) => (model.index_target)(manager).map_err(error)?,
            None => (manager.qualify_index(&name), false),
        };
        let settings = match &engine {
            Engine::Algolia(engine) => engine.prepare_index_settings(settings, uses_soft_deletes),
            Engine::Meilisearch(engine) => {
                engine.prepare_index_settings(settings, uses_soft_deletes)
            }
        };
        updates.push((index, settings.map_err(error)?));
    }
    for (index, settings) in updates {
        match &engine {
            Engine::Algolia(engine) => engine.apply_index_settings(&index, settings).await,
            Engine::Meilisearch(engine) => engine.apply_index_settings(&index, settings).await,
        }
        .map_err(error)?;
        output.info(&format!("已同步 Scout 索引 `{index}` 的设置"));
    }
    Ok(0)
}
