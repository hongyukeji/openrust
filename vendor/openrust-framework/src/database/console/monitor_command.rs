use std::{collections::HashSet, fmt::Write, sync::Arc};

use clap::{Arg, Command as Syntax, value_parser};

use crate::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output,
    },
    contracts::events::Dispatcher as _,
    database::{Db, events::DatabaseBusy},
    events::{Dispatcher, EventContext},
    foundation::Application,
};

pub(crate) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    let syntax = Syntax::new("db:monitor")
        .about("查看数据库服务器连接数并在达到阈值时派发事件")
        .arg(
            Arg::new("databases")
                .long("databases")
                .value_delimiter(',')
                .value_name("CONNECTIONS")
                .help("以逗号分隔的连接名称，省略时使用默认连接"),
        )
        .arg(
            Arg::new("max")
                .long("max")
                .value_parser(value_parser!(u64).range(1..))
                .help("触发 DatabaseBusy 事件的最小连接数"),
        );
    artisan.add_command(Box::new(MonitorCommand(CommandDefinition::new(syntax))))
}

struct MonitorCommand(CommandDefinition);

impl Command for MonitorCommand {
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
            let matches = input.matches();
            let max = matches.get_one::<u64>("max").copied();
            let names = match matches.get_many::<String>("databases") {
                Some(names) => names.map(|name| Some(name.trim())).collect::<Vec<_>>(),
                None => vec![None],
            };
            let mut seen = HashSet::new();
            let mut samples = Vec::new();
            for name in names {
                if name == Some("") {
                    return Err(ConsoleError::new("数据库连接名称不能为空"));
                }
                if !seen.insert(name) {
                    continue;
                }
                let connection = Db::connection(name).map_err(ConsoleError::from_source)?;
                let count = connection
                    .thread_count()
                    .await
                    .map_err(ConsoleError::from_source)?
                    .ok_or_else(|| ConsoleError::new("SQLite 不提供服务端连接数"))?;
                samples.push((connection.get_name().to_owned(), count));
            }
            for (connection_name, connections) in samples {
                if max.is_some_and(|limit| connections >= limit) {
                    writeln!(output.stdout, "{connection_name} [{connections}] ALERT")
                        .expect("writing to String");
                    let dispatcher = app
                        .make::<Dispatcher>()
                        .await
                        .map_err(ConsoleError::from_source)?;
                    dispatcher
                        .dispatch(
                            Arc::new(DatabaseBusy {
                                connection_name,
                                connections,
                            }),
                            &mut EventContext::new(),
                        )
                        .await
                        .map_err(ConsoleError::from_source)?;
                } else {
                    writeln!(output.stdout, "{connection_name} [{connections}] OK")
                        .expect("writing to String");
                }
            }
            Ok(0)
        })
    }
}
