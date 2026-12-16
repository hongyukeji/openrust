use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{Arc, Mutex},
};

use super::{
    Application, ArtisanCommand, CommandDefinition, Console, ConsoleError, ConsoleFuture, Input,
    Output,
};

/// 由结构体命令宏实现；每次调用从本次命令行重新解析参数。
pub trait Command: clap::Parser + Send + 'static {
    const LONG_RUNNING: bool = false;
    const TICKS: bool = false;

    fn handle(self, console: &mut Console<'_>) -> impl Future<Output = crate::Result<u8>> + Send;
}

struct Typed<C>(CommandDefinition, std::marker::PhantomData<fn() -> C>);

impl<C: Command> ArtisanCommand for Typed<C> {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }

    fn handle<'a>(
        &'a self,
        _app: &'a crate::Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let command =
                C::from_arg_matches(input.matches()).map_err(ConsoleError::from_source)?;
            command.handle(&mut input.io(output)).await.into_exit_code()
        })
    }
}

#[doc(hidden)]
pub struct __CommandRegistration {
    pub crate_name: &'static str,
    pub name: fn() -> &'static str,
    pub build: fn() -> Box<dyn ArtisanCommand>,
}

inventory::collect!(__CommandRegistration);

/// 应用启动时收集的命令定义，不提前触发 Artisan 生命周期。
#[derive(Clone, Default)]
pub struct Commands(Arc<Mutex<Registry>>);

#[derive(Default)]
struct Registry {
    crates: HashSet<String>,
    registered: BTreeMap<String, Arc<dyn ArtisanCommand>>,
    conflict: Option<String>,
}

impl Commands {
    /// 显式注册结构体命令，替换之前的同名定义。
    pub fn add<C: Command>(&mut self) -> &mut Self {
        let mut definition = CommandDefinition::new(C::command());
        if C::LONG_RUNNING || C::TICKS {
            definition = definition.long_running();
        }
        if C::TICKS {
            definition = definition.with_ticks();
        }
        let name = definition.name().to_owned();
        let command = Typed::<C>(definition, std::marker::PhantomData);
        self.0
            .lock()
            .expect("命令声明锁中毒")
            .registered
            .insert(name, Arc::new(command));
        self
    }

    pub fn discover(&mut self, crate_name: &str) -> &mut Self {
        let mut registry = self.0.lock().expect("命令声明锁中毒");
        if !registry.crates.insert(crate_name.to_owned()) {
            drop(registry);
            return self;
        }
        let mut entries: Vec<_> = inventory::iter::<__CommandRegistration>
            .into_iter()
            .filter(|entry| entry.crate_name == crate_name)
            .collect();
        entries.sort_unstable_by_key(|entry| (entry.name)());
        let mut owners = HashMap::new();
        for entry in entries {
            let command = (entry.build)();
            let name = command.definition().name().to_owned();
            let function = (entry.name)();
            if let Some(previous) = owners.insert(name.clone(), function) {
                registry.conflict.get_or_insert_with(|| {
                    format!("命令 `{name}` 在同一 crate 中由 `{previous}` 和 `{function}` 重复声明")
                });
            }
            registry.registered.insert(name, Arc::from(command));
        }
        drop(registry);
        self
    }

    /// 在自动发现之后合入应用显式声明，保留同名覆盖和冲突诊断。
    pub(crate) fn extend(&self, commands: Self) {
        let mut source = commands.0.lock().expect("命令声明锁中毒");
        let mut target = self.0.lock().expect("命令声明锁中毒");
        target.crates.extend(source.crates.drain());
        target.registered.append(&mut source.registered);
        if target.conflict.is_none() {
            target.conflict = source.conflict.take();
        }
    }

    pub(crate) fn install(&self, artisan: &mut Application) -> Result<(), ConsoleError> {
        let registry = self.0.lock().expect("命令声明锁中毒");
        if let Some(message) = &registry.conflict {
            return Err(ConsoleError::new(message.clone()));
        }
        let commands: Vec<_> = registry.registered.values().cloned().collect();
        drop(registry);
        for command in commands {
            artisan.add_shared_command(command)?;
        }
        Ok(())
    }

    pub(crate) fn validate(&self, version: &'static str) -> Result<(), ConsoleError> {
        if self.0.lock().expect("命令声明锁中毒").registered.is_empty() {
            return Ok(());
        }
        let mut artisan = Application::new();
        self.install(&mut artisan)?;
        artisan.validate_definitions(version)
    }
}

mod sealed {
    pub trait Result {}
    impl Result for () {}
    impl Result for u8 {}
    impl Result for crate::Result<()> {}
    impl Result for crate::Result<u8> {}
}

/// 将结构体命令的返回值转换为退出状态，保留原始错误。
pub trait CommandResult: sealed::Result {
    fn into_result(self) -> crate::Result<u8>;
}

impl CommandResult for () {
    fn into_result(self) -> crate::Result<u8> {
        Ok(0)
    }
}

impl CommandResult for u8 {
    fn into_result(self) -> crate::Result<u8> {
        Ok(self)
    }
}

impl CommandResult for crate::Result<()> {
    fn into_result(self) -> crate::Result<u8> {
        self.map(|()| 0)
    }
}

impl CommandResult for crate::Result<u8> {
    fn into_result(self) -> crate::Result<u8> {
        self
    }
}

#[doc(hidden)]
pub trait __CommandResult {
    fn into_exit_code(self) -> Result<i32, ConsoleError>;
}

impl __CommandResult for () {
    fn into_exit_code(self) -> Result<i32, ConsoleError> {
        Ok(0)
    }
}

impl __CommandResult for u8 {
    fn into_exit_code(self) -> Result<i32, ConsoleError> {
        Ok(i32::from(self))
    }
}

impl<T, E> __CommandResult for Result<T, E>
where
    T: __CommandResult,
    E: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    fn into_exit_code(self) -> Result<i32, ConsoleError> {
        self.map_err(|error| {
            let error = error.into();
            match error.downcast::<ConsoleError>() {
                Ok(error) => *error,
                Err(error) => ConsoleError(super::ConsoleFailure::Source(error.into())),
            }
        })?
        .into_exit_code()
    }
}
