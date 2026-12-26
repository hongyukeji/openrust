use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    future::Future,
    sync::Arc,
    time::{Duration, Instant},
};

use tokio::sync::mpsc;

use crate::{
    console::{ConsoleError, Output},
    contracts::{container::Container as _, foundation::Application as _},
    foundation::{Application, BootstrapError},
    support::ProviderResult,
};

use super::{
    Connection, DatabaseError, DatabaseFuture, DatabaseManager, DatabaseResult, query::Record,
    test_transaction,
};

#[doc(hidden)]
pub use inventory as __inventory;

#[doc(hidden)]
pub struct __CompiledSeeder {
    pub crate_name: &'static str,
    pub name: &'static str,
    pub path: fn() -> &'static str,
    pub default: bool,
    pub run: fn() -> DatabaseFuture<'static, ProviderResult>,
}

inventory::collect!(__CompiledSeeder);

pub(crate) type SeedGraph = BTreeSet<&'static str>;

pub(crate) fn compiled_seeder<S>(_: &S) -> Option<&'static __CompiledSeeder> {
    let path = std::any::type_name::<S>();
    inventory::iter::<__CompiledSeeder>
        .into_iter()
        .find(|entry| (entry.path)() == path)
}

/// 配置可由 Artisan 按名称运行的编译期播种器。
#[derive(Debug, Default)]
pub struct Seeders {
    crates: BTreeSet<String>,
}

impl Seeders {
    /// 发现给定 crate 中使用 `#[seeder]` 登记的函数。同一 crate 只登记一次。
    pub fn discover(&mut self, crate_name: &str) -> &mut Self {
        self.crates.insert(crate_name.to_owned());
        self
    }

    pub(crate) fn install(self, application: &Application) -> ProviderResult {
        let container = application.container();
        let previous = container
            .bound::<CompiledSeeders>()
            .then(|| container.make::<CompiledSeeders>())
            .transpose()?;
        let crates = self
            .crates
            .iter()
            .map(String::as_str)
            .chain(
                previous
                    .iter()
                    .flat_map(|seeders| seeders.named.values().map(|entry| entry.crate_name)),
            )
            .collect::<Vec<_>>();
        let legacy = container.make::<SeederRegistry>()?;
        if let Some(compiled) = CompiledSeeders::discover(&crates, legacy.0)? {
            container.instance(Arc::new(compiled))?;
        }
        Ok(())
    }
}

pub(crate) struct CompiledSeeders {
    named: BTreeMap<&'static str, &'static __CompiledSeeder>,
    default: Option<&'static __CompiledSeeder>,
}

impl CompiledSeeders {
    pub(crate) fn discover(
        crates: &[&str],
        legacy: &[SeederEntry],
    ) -> Result<Option<Self>, BootstrapError> {
        let mut result = Self {
            named: BTreeMap::new(),
            default: None,
        };
        let mut entries: Vec<_> = inventory::iter::<__CompiledSeeder>
            .into_iter()
            .filter(|entry| crates.contains(&entry.crate_name))
            .collect();
        entries.sort_unstable_by_key(|entry| (entry.path)());
        for entry in entries {
            if let Some(previous) = result.named.insert(entry.name, entry) {
                return Err(BootstrapError::Seeders(format!(
                    "播种函数 {:?} 同时由 {} 和 {} 登记",
                    entry.name,
                    (previous.path)(),
                    (entry.path)()
                )));
            }
            if legacy
                .iter()
                .any(|previous| normalize(previous.name) == entry.name)
            {
                return Err(BootstrapError::Seeders(format!(
                    "播种函数 {:?} 与已登记的同名 Seeder 类冲突：{}",
                    entry.name,
                    (entry.path)()
                )));
            }
            if entry.default
                && let Some(first) = result.default.replace(entry)
            {
                return Err(BootstrapError::Seeders(format!(
                    "默认播种函数重复登记：{} 和 {}",
                    (first.path)(),
                    (entry.path)()
                )));
            }
        }
        Ok((!result.named.is_empty()).then_some(result))
    }

    fn find(&self, requested: Option<&str>) -> Option<&'static __CompiledSeeder> {
        match requested {
            Some(name) => self.named.get(name).copied(),
            None => self.default,
        }
    }
}

tokio::task_local! {
    static COMPILED_SEED_RUN: RefCell<SeedGraph>;
    static SEED_PROGRESS: mpsc::UnboundedSender<SeederProgress>;
}

struct SeederProgress {
    name: &'static str,
    elapsed: Duration,
    successful: bool,
}

pub(crate) fn running_seed_graph() -> bool {
    COMPILED_SEED_RUN.try_with(|_| ()).is_ok()
}

pub(crate) async fn run_seed_graph<E>(
    completed: SeedGraph,
    work: impl Future<Output = Result<(), E>>,
) -> Result<SeedGraph, E> {
    COMPILED_SEED_RUN
        .scope(RefCell::new(completed), async {
            work.await?;
            Ok(COMPILED_SEED_RUN.with(|run| run.take()))
        })
        .await
}

pub(crate) async fn run_compiled_seeder(
    connection: Connection,
    seeder: &'static __CompiledSeeder,
) -> DatabaseResult<SeedGraph> {
    Box::pin(test_transaction::run_seeder_transaction(
        connection,
        async {
            run_seed_graph(
                SeedGraph::new(),
                super::eloquent::concerns::unguarded((seeder.run)()),
            )
            .await
            .map_err(|source| DatabaseError::CompiledSeederFailed {
                seeder: seeder.name.to_owned(),
                source,
            })
        },
    ))
    .await
}

#[doc(hidden)]
pub async fn __run_compiled<E>(
    name: &'static str,
    without_events: bool,
    work: impl Future<Output = Result<(), E>>,
) -> Result<(), E> {
    if COMPILED_SEED_RUN
        .try_with(|run| !run.borrow_mut().insert(name))
        .unwrap_or(false)
    {
        return Ok(());
    }
    let started = SEED_PROGRESS.try_with(|_| Instant::now()).ok();
    let result = if without_events {
        super::eloquent::concerns::without_events(work).await
    } else {
        work.await
    };
    if let Some(started) = started {
        let progress = SeederProgress {
            name,
            elapsed: started.elapsed(),
            successful: result.is_ok(),
        };
        let _ = SEED_PROGRESS.try_with(|sender| sender.send(progress));
    }
    result
}

/// A compiled database seeder.
pub trait Seeder: Send + Sync {
    fn run<'a>(
        &'a self,
        context: &'a mut SeederContext<'_>,
    ) -> DatabaseFuture<'a, DatabaseResult<()>>;
}

/// A named seeder registered by the application.
pub struct SeederEntry {
    name: &'static str,
    seeder: &'static dyn Seeder,
    without_model_events: bool,
}

impl SeederEntry {
    pub const fn new(name: &'static str, seeder: &'static dyn Seeder) -> Self {
        Self {
            name,
            seeder,
            without_model_events: false,
        }
    }

    /// Mutes Eloquent model events for this seeder and the seeders it calls.
    #[must_use]
    pub const fn without_model_events(mut self) -> Self {
        self.without_model_events = true;
        self
    }
}

/// The application's compiled seeders.
#[derive(Default)]
pub struct SeederRegistry(pub &'static [SeederEntry]);

impl SeederRegistry {
    fn find(&self, name: &str) -> DatabaseResult<&'static SeederEntry> {
        let name = normalize(name);
        let mut matches = self.0.iter().filter(|entry| normalize(entry.name) == name);
        let entry = matches
            .next()
            .ok_or_else(|| DatabaseError::UnknownSeeder(name.to_owned()))?;
        if matches.next().is_some() {
            return Err(DatabaseError::InvalidSeeder("duplicate registration"));
        }
        Ok(entry)
    }
}

pub(crate) const DEFAULT: &str = "DatabaseSeeder";

fn normalize(name: &str) -> &str {
    let name = name.trim_start_matches('\\');
    name.strip_prefix("Database\\Seeders\\").unwrap_or(name)
}

/// The application, database connection and arguments available during one seeder call.
pub struct SeederContext<'a> {
    application: &'a Application,
    registry: &'a SeederRegistry,
    connection: &'a Connection,
    output: &'a mut Output,
    called: &'a mut BTreeSet<&'static str>,
    stack: Vec<&'static str>,
    parameters: &'a Record,
}

impl SeederContext<'_> {
    pub fn application(&self) -> &Application {
        self.application
    }

    pub fn connection(&self) -> &Connection {
        self.connection
    }

    pub fn parameters(&self) -> &Record {
        self.parameters
    }

    pub async fn call(&mut self, names: &[&str]) -> DatabaseResult<()> {
        self.call_with_many(names, Record::new()).await
    }

    pub async fn call_silent(&mut self, names: &[&str]) -> DatabaseResult<()> {
        self.call_silent_with(names, Record::new()).await
    }

    pub async fn call_once(&mut self, names: &[&str]) -> DatabaseResult<()> {
        self.call_once_with(names, false, Record::new()).await
    }

    pub async fn call_with(&mut self, name: &str, parameters: Record) -> DatabaseResult<()> {
        self.call_with_many(&[name], parameters).await
    }

    /// Runs the seeders in order with the same arguments for each.
    pub async fn call_with_many(
        &mut self,
        names: &[&str],
        parameters: Record,
    ) -> DatabaseResult<()> {
        self.call_seeders(names, &parameters, false, false).await
    }

    /// Passes arguments to each seeder while suppressing its progress lines.
    pub async fn call_silent_with(
        &mut self,
        names: &[&str],
        parameters: Record,
    ) -> DatabaseResult<()> {
        self.call_seeders(names, &parameters, true, false).await
    }

    /// Passes arguments to each seeder that has yet to complete in this invocation.
    pub async fn call_once_with(
        &mut self,
        names: &[&str],
        silent: bool,
        parameters: Record,
    ) -> DatabaseResult<()> {
        self.call_seeders(names, &parameters, silent, true).await
    }

    async fn call_seeders(
        &mut self,
        names: &[&str],
        parameters: &Record,
        silent: bool,
        once: bool,
    ) -> DatabaseResult<()> {
        for name in names {
            self.invoke(name, parameters, silent, once).await?;
        }
        Ok(())
    }

    async fn invoke(
        &mut self,
        name: &str,
        parameters: &Record,
        silent: bool,
        once: bool,
    ) -> DatabaseResult<()> {
        let entry = self.registry.find(name)?;
        let name = normalize(entry.name);
        if once && self.called.contains(name) {
            return Ok(());
        }
        if self.stack.contains(&name) {
            return Err(DatabaseError::InvalidSeeder("recursive call"));
        }
        if !silent {
            writeln!(self.output.stdout, "{} RUNNING", entry.name).expect("writing to a String");
        }
        let mut stack = self.stack.clone();
        stack.push(name);
        let mut child = SeederContext {
            application: self.application,
            registry: self.registry,
            connection: self.connection,
            output: self.output,
            called: self.called,
            stack,
            parameters,
        };
        let run = async { entry.seeder.run(&mut child).await };
        let result = if entry.without_model_events {
            super::eloquent::concerns::without_events(run).await
        } else {
            run.await
        };
        result.map_err(|error| DatabaseError::SeederFailed {
            seeder: entry.name.to_owned(),
            source: Box::new(error),
        })?;
        self.called.insert(name);
        if !silent {
            writeln!(self.output.stdout, "{} DONE", entry.name).expect("writing to a String");
        }
        Ok(())
    }
}

pub(crate) enum SelectedSeeder {
    Compiled(&'static __CompiledSeeder),
    Legacy {
        registry: Arc<SeederRegistry>,
        entry: &'static SeederEntry,
    },
}

/// Resolve a seeder without connecting so migration commands can validate it before any writes.
pub(crate) fn select(
    application: &Application,
    name: Option<&str>,
) -> DatabaseResult<SelectedSeeder> {
    let container = application.container();
    let compiled = container
        .bound::<CompiledSeeders>()
        .then(|| container.make::<CompiledSeeders>())
        .transpose()?;
    if let Some(entry) = compiled.as_ref().and_then(|compiled| compiled.find(name)) {
        return Ok(SelectedSeeder::Compiled(entry));
    }
    let registry =
        container.get::<SeederRegistry>(crate::container::ServiceKey::typed::<SeederRegistry>())?;
    match registry.find(name.unwrap_or(DEFAULT)) {
        Ok(entry) => Ok(SelectedSeeder::Legacy { registry, entry }),
        Err(DatabaseError::UnknownSeeder(_)) if compiled.is_some() => {
            let available: BTreeSet<_> = compiled
                .iter()
                .flat_map(|registry| registry.named.keys().copied())
                .chain(registry.0.iter().map(|entry| normalize(entry.name)))
                .collect();
            Err(DatabaseError::CompiledSeederNotFound {
                requested: name.map(str::to_owned),
                available: available.into_iter().collect(),
            })
        }
        Err(error) => Err(error),
    }
}

/// Runs the selected seeder and its children on the application connection.
pub(crate) async fn run(
    application: &Application,
    database: Option<&str>,
    seeder: SelectedSeeder,
    output: &mut Output,
) -> Result<(), ConsoleError> {
    let manager = application
        .container()
        .get::<DatabaseManager>("db")
        .map_err(ConsoleError::from_source)?;
    let selected = match database.filter(|name| !name.is_empty()) {
        Some(database) => database.to_owned(),
        None => manager.get_default_connection()?,
    };
    let connection = manager.connection(selected.as_str())?;
    output.info("Seeding database.");
    let (registry, name) = match seeder {
        SelectedSeeder::Compiled(entry) => {
            let (sender, mut receiver) = mpsc::unbounded_channel();
            let seeding = SEED_PROGRESS.scope(
                sender,
                manager.using_connection(&selected, run_compiled_seeder(connection, entry)),
            );
            let showing = async {
                while let Some(progress) = receiver.recv().await {
                    let name = progress.name.rsplit("::").next().unwrap_or(progress.name);
                    let status = if progress.successful {
                        "完成"
                    } else {
                        "失败"
                    };
                    output
                        .emit_progress(&format!("{name} {status} ({:.1?})\n", progress.elapsed))?;
                }
                Ok::<(), ConsoleError>(())
            };
            let (execution, presentation) = tokio::join!(seeding, showing);
            execution.map_err(|error| ConsoleError::new(error.to_string()))?;
            presentation?;
            return output.emit_progress("数据库播种完成。\n");
        }
        SelectedSeeder::Legacy { registry, entry } => (registry, entry.name),
    };
    let mut called = BTreeSet::new();
    let parameters = Record::new();
    let mut context = SeederContext {
        application,
        registry: Arc::as_ref(&registry),
        connection: &connection,
        output,
        called: &mut called,
        stack: Vec::new(),
        parameters: &parameters,
    };
    manager
        .using_connection(
            &selected,
            super::eloquent::concerns::unguarded(context.invoke(
                name,
                &parameters,
                normalize(name) == DEFAULT,
                false,
            )),
        )
        .await
        .map_err(|error| ConsoleError::new(error.to_string()))
}
