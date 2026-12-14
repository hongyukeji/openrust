use crate::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError, ConsoleFuture, Input,
        Output,
    },
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    session::SessionManager,
};

struct SessionGcCommand(CommandDefinition);

impl Command for SessionGcCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        app: &'a Application,
        _input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let sessions = app
                .container()
                .get::<SessionManager>("session")
                .map_err(ConsoleError::from_source)?;
            match sessions.collect_expired_sessions().await.map_err(|error| {
                ConsoleError::new(format!("无法对当前会话存储执行过期清理：{error}。"))
            })? {
                Some(deleted) => output.info(&format!("已清理 {deleted} 个过期会话。")),
                None => output.info("当前会话驱动自行处理过期或没有可清理的持久会话。"),
            }
            Ok(0)
        })
    }
}

pub(super) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    artisan.add_command(Box::new(SessionGcCommand(CommandDefinition::new(
        clap::Command::new("session:garbage-collect").about("清理当前存储中的过期会话"),
    ))))
}
