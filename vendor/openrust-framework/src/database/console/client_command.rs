use crate::{
    console::{
        Application as Artisan, ArtisanCommand, CommandDefinition, ConsoleError, ConsoleFuture,
        Input, Output,
    },
    database::{Db, migrations::client_command},
    foundation::Application,
};
use clap::{Arg, ArgAction, Command as Syntax};

struct ClientCommand(CommandDefinition);

pub(crate) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    let syntax = Syntax::new("db")
        .about("启动数据库命令行客户端")
        .arg(Arg::new("connection").help("数据库连接名"))
        .arg(
            Arg::new("read")
                .long("read")
                .conflicts_with("write")
                .action(ArgAction::SetTrue)
                .help("使用读连接"),
        )
        .arg(
            Arg::new("write")
                .long("write")
                .action(ArgAction::SetTrue)
                .help("使用写连接"),
        )
        .arg(
            Arg::new("pooled")
                .long("pooled")
                .action(ArgAction::SetTrue)
                .help("使用 PostgreSQL 连接池端点"),
        );
    artisan.add_command(Box::new(ClientCommand(CommandDefinition::new(syntax))))
}

impl ArtisanCommand for ClientCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        _: &'a Application,
        input: &'a Input,
        _: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let args = input.matches();
            let name = match args.get_one::<String>("connection") {
                Some(name) => name.clone(),
                None => Db::default_connection_name().map_err(ConsoleError::from_source)?,
            };
            let name = if args.get_flag("read") {
                format!("{name}::read")
            } else if args.get_flag("write") {
                format!("{name}::write")
            } else {
                name
            };
            let mut connection = Db::connection(Some(&name)).map_err(ConsoleError::from_source)?;
            if connection.has_direct_connection()
                && !args.get_flag("pooled")
                && connection.query_role.is_none()
            {
                connection = Db::connection(Some(&format!("{name}::direct")))
                    .map_err(ConsoleError::from_source)?;
            }
            let mut command = client_command(&connection)
                .await
                .map_err(ConsoleError::from_source)?;
            let status = command.kill_on_drop(true).status().await.map_err(|error| {
                ConsoleError::new(format!(
                    "无法启动数据库客户端 {}：{error}",
                    command.as_std().get_program().to_string_lossy()
                ))
            })?;
            Ok(status.code().unwrap_or(1))
        })
    }
}
