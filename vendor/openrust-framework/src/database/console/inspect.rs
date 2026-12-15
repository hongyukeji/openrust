use std::fmt::Write as _;

use clap::{Arg, ArgAction};
use serde_json::json;

use crate::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output,
    },
    database::{Connection, Db},
    foundation::Application,
};

struct InspectCommand {
    definition: CommandDefinition,
    inspect_table: bool,
}

impl Command for InspectCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.definition
    }

    fn handle<'a>(
        &'a self,
        _app: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let matches = input.matches();
            let name = matches.get_one::<String>("database").map(String::as_str);
            let connection = Db::connection(name).map_err(ConsoleError::from_source)?;
            let json = matches.get_flag("json");
            if self.inspect_table {
                let table = matches.get_one::<String>("table").expect("required table");
                show_table(&connection, table, json, &mut output.stdout).await?;
            } else {
                show_database(&connection, json, &mut output.stdout).await?;
            }
            Ok(0)
        })
    }
}

async fn show_database(
    connection: &Connection,
    json: bool,
    output: &mut String,
) -> Result<(), ConsoleError> {
    let mut schema = connection.get_schema_builder();
    let mut tables = schema
        .get_tables(None)
        .await
        .map_err(ConsoleError::from_source)?;
    let mut views = schema
        .get_views(None)
        .await
        .map_err(ConsoleError::from_source)?;
    tables.sort_by(|a, b| a.schema_qualified_name.cmp(&b.schema_qualified_name));
    views.sort_by(|a, b| a.schema_qualified_name.cmp(&b.schema_qualified_name));

    if json {
        let summary = json!({
            "connection": connection.get_name(),
            "driver": connection.get_driver_name(),
            "database": connection.get_database_name(),
            "tables": tables.iter().map(|table| json!({
                "name": table.name,
                "schema": table.schema,
                "schema_qualified_name": table.schema_qualified_name,
            })).collect::<Vec<_>>(),
            "views": views.iter().map(|view| json!({
                "name": view.name,
                "schema": view.schema,
                "schema_qualified_name": view.schema_qualified_name,
            })).collect::<Vec<_>>(),
        });
        writeln!(output, "{summary}").expect("writing to String");
    } else {
        writeln!(
            output,
            "数据库 {:?}  连接 {:?}  驱动 {}",
            connection.get_database_name(),
            connection.get_name(),
            connection.get_driver_name(),
        )
        .expect("writing to String");
        writeln!(output, "表（{}）", tables.len()).expect("writing to String");
        for table in tables {
            writeln!(output, "  {:?}", table.schema_qualified_name).expect("writing to String");
        }
        writeln!(output, "视图（{}）", views.len()).expect("writing to String");
        for view in views {
            writeln!(output, "  {:?}", view.schema_qualified_name).expect("writing to String");
        }
    }
    Ok(())
}

async fn show_table(
    connection: &Connection,
    table: &str,
    json: bool,
    output: &mut String,
) -> Result<(), ConsoleError> {
    let mut schema = connection.get_schema_builder();
    if !schema
        .has_table(table)
        .await
        .map_err(ConsoleError::from_source)?
    {
        return Err(ConsoleError::new(format!(
            "连接 {:?} 中不存在表 {table:?}。",
            connection.get_name(),
        )));
    }
    let columns = schema
        .get_columns(table)
        .await
        .map_err(ConsoleError::from_source)?;
    let indexes = schema
        .get_indexes(table)
        .await
        .map_err(ConsoleError::from_source)?;
    let foreign_keys = schema
        .get_foreign_keys(table)
        .await
        .map_err(ConsoleError::from_source)?;

    if json {
        let summary = json!({
            "connection": connection.get_name(),
            "driver": connection.get_driver_name(),
            "table": table,
            "columns": columns.iter().map(|column| json!({
                "name": column.name,
                "type": column.full_type,
                "nullable": column.nullable,
                "default": column.default,
                "primary": column.primary,
                "auto_increment": column.auto_increment,
            })).collect::<Vec<_>>(),
            "indexes": indexes.iter().map(|index| json!({
                "name": index.name,
                "columns": index.columns,
                "type": index.index_type,
                "unique": index.unique,
                "primary": index.primary,
            })).collect::<Vec<_>>(),
            "foreign_keys": foreign_keys.iter().map(|key| json!({
                "name": key.name,
                "columns": key.columns,
                "foreign_schema": key.foreign_schema,
                "foreign_table": key.foreign_table,
                "foreign_columns": key.foreign_columns,
                "on_delete": key.on_delete,
                "on_update": key.on_update,
            })).collect::<Vec<_>>(),
        });
        writeln!(output, "{summary}").expect("writing to String");
    } else {
        writeln!(output, "表 {table:?}  连接 {:?}", connection.get_name())
            .expect("writing to String");
        writeln!(output, "列").expect("writing to String");
        for column in columns {
            writeln!(
                output,
                "  {:?}  {:?}  {}",
                column.name,
                column.full_type,
                if column.nullable { "NULL" } else { "NOT NULL" }
            )
            .expect("writing to String");
        }
        writeln!(output, "索引").expect("writing to String");
        for index in indexes {
            let kind = if index.primary {
                "  PRIMARY"
            } else if index.unique {
                "  UNIQUE"
            } else {
                ""
            };
            writeln!(output, "  {:?}  {:?}{kind}", index.name, index.columns)
                .expect("writing to String");
        }
        writeln!(output, "外键").expect("writing to String");
        for key in foreign_keys {
            writeln!(
                output,
                "  {:?} -> {:?} {:?}",
                key.columns, key.foreign_table, key.foreign_columns
            )
            .expect("writing to String");
        }
    }
    Ok(())
}

pub(crate) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    for (name, description, inspect_table) in [
        ("db:show", "查看数据库的表和视图", false),
        ("db:table", "查看数据表的列、索引和外键", true),
    ] {
        let mut syntax = clap::Command::new(name)
            .about(description)
            .arg(
                Arg::new("database")
                    .long("database")
                    .value_name("CONNECTION"),
            )
            .arg(Arg::new("json").long("json").action(ArgAction::SetTrue));
        if inspect_table {
            syntax = syntax.arg(Arg::new("table").required(true).value_name("TABLE"));
        }
        artisan.add_command(Box::new(InspectCommand {
            definition: CommandDefinition::new(syntax),
            inspect_table,
        }))?;
    }
    Ok(())
}
