//! Runs the actual framework entry in child processes with a test provider.
use openrust::{
    class_projection,
    console::{
        ArtisanCommand as FrameworkCommand, CommandDefinition, ConsoleError, ConsoleFuture, Input,
        Output,
    },
    container::{
        AttributeParameter, AttributeValue, Bind, BindWhen, Callback, ClassAttribute,
        ClassDescriptor, ConstructorParam, Container, EnvironmentQuery, EnvironmentResult,
        FactoryFuture, Lifetime, MethodCall, ParameterKey, ParameterOverrides, ParameterValue,
        ResolvedArgs, ServiceKey,
        attributes::{CurrentResolving, RequestAttribute, RouteParameter},
    },
    contracts::{
        container::{BindingResolutionError, Container as _, ContextualAttribute, SelfBuilding},
        foundation::Application as _,
    },
    foundation::{Application, configuration::Routing},
    support::{
        ProviderResult, ServiceProvider,
        facades::{Artisan, Facade},
    },
};
use std::{
    collections::BTreeMap,
    error::Error,
    process::{Command, ExitCode},
    sync::Arc,
};

struct Greeting(String);
struct Greetings;
impl Facade for Greetings {
    type Service = Greeting;
    fn get_facade_accessor() -> ServiceKey {
        "greeting".into()
    }
}
struct ScopedProbe;
struct ReboundResults;
impl Facade for ReboundResults {
    type Service = u32;
    fn get_facade_accessor() -> ServiceKey {
        "rebind-result".into()
    }
}
struct ExtendedProbe(u32);
struct ExtendedProbes;
impl Facade for ExtendedProbes {
    type Service = ExtendedProbe;
    fn get_facade_accessor() -> ServiceKey {
        ServiceKey::typed::<ExtendedProbe>()
    }
}
struct ContextProbe(Arc<Greeting>);
struct ContextProbes;
impl Facade for ContextProbes {
    type Service = ContextProbe;
    fn get_facade_accessor() -> ServiceKey {
        ServiceKey::typed::<ContextProbe>()
    }
}
struct ScopedProbes;
struct HookResults;
impl Facade for HookResults {
    type Service = String;
    fn get_facade_accessor() -> ServiceKey {
        "hook-result".into()
    }
}
impl Facade for ScopedProbes {
    type Service = ScopedProbe;
    const CACHED: bool = false;
    fn get_facade_accessor() -> ServiceKey {
        ServiceKey::typed::<ScopedProbe>()
    }
}
struct AsyncProbeCommand(CommandDefinition);
impl FrameworkCommand for AsyncProbeCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        app: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let value = app
                .make_named::<u32>("async-sum")
                .await
                .map_err(|error| ConsoleError::new(error.to_string()))?;
            output.stdout.push_str(&value.to_string());
            Ok(0)
        })
    }
}
struct ParametersProbeCommand(CommandDefinition);
impl FrameworkCommand for ParametersProbeCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        app: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let mut parameters = ParameterOverrides::new();
            parameters.insert(ParameterKey::name("number"), ParameterValue::new(12u32));
            let value = app
                .make_with_named::<u32>("parameter-number", parameters)
                .await
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            let cached = app
                .make_named::<u32>("parameter-number")
                .await
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            output.stdout.push_str(&format!("{value}:{cached}"));
            Ok(0)
        })
    }
}
struct ProbeGreeting;
impl ContextualAttribute for ProbeGreeting {
    fn resolve(
        &self,
        container: &Container,
        parameter: AttributeParameter,
    ) -> Result<AttributeValue, BindingResolutionError> {
        assert_eq!(parameter.name, "greeting");
        let greeting = container.make::<Greeting>()?;
        Ok(ParameterValue::new(Arc::new(Greeting(format!("attribute:{}", greeting.0)))).into())
    }
}
struct ObserveConstruction;
struct CompiledProbe(Arc<Greeting>);
trait CompiledProbeView: Send + Sync {
    fn greeting(&self) -> &str;
}
impl CompiledProbeView for CompiledProbe {
    fn greeting(&self) -> &str {
        &self.0.0
    }
}
impl SelfBuilding for CompiledProbe {
    fn new_instance(args: ResolvedArgs, _: &Container) -> FactoryFuture<'_, Self> {
        Box::pin(async move {
            assert_eq!(*args.get::<ServiceKey>(1)?, ServiceKey::typed::<Self>());
            assert!(args.value(2)?.is_null());
            assert!(args.value(3)?.is_null());
            Ok(Arc::new(Self(args.service(0)?)))
        })
    }
}
struct ConstructionCommand(CommandDefinition);
impl FrameworkCommand for ConstructionCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        app: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let value = app
                .make_named::<dyn CompiledProbeView>("compiled.probe")
                .await
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            let event = app
                .container()
                .offset_get::<dyn CompiledProbeView>("projection.event")
                .map_err(|error| ConsoleError::new(error.to_string()))?;
            assert!(Arc::ptr_eq(&event, &value));
            app.container()
                .fire_after_resolving_attribute_callbacks(
                    &[ClassAttribute::marker(|| Ok(ObserveConstruction))],
                    &ParameterValue::service(value.clone()).into(),
                    None,
                )
                .map_err(|source| ConsoleError::new(source.to_string()))?;
            let observed = app
                .container()
                .offset_get::<dyn CompiledProbeView>("projection.attribute")
                .map_err(|source| ConsoleError::new(source.to_string()))?;
            assert!(Arc::ptr_eq(&observed, &value));
            output
                .stdout
                .push_str(&format!("constructed:{}", value.greeting()));
            Ok(0)
        })
    }
}
struct EnvironmentCommand(CommandDefinition);
impl FrameworkCommand for EnvironmentCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        app: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let c = app.container();
            c.resolve_environment_using(Some(Arc::new(|query| {
                Ok(match query {
                    EnvironmentQuery::Name(name) => (name == "local").into(),
                    EnvironmentQuery::Names([]) => "local".into(),
                    EnvironmentQuery::Names(names) => names.contains(&"local").into(),
                })
            })));
            c.register_class(
                ClassDescriptor::concrete(vec![], |_| Ok(Arc::new(16_u16)))
                    .map_err(|error| ConsoleError::new(error.to_string()))?,
            )
            .map_err(|error| ConsoleError::new(error.to_string()))?;
            c.register_lifetime::<u16>(Lifetime::Singleton);
            c.register_binding_attributes::<u16>(vec![
                BindWhen::new(Bind::new::<u16, u16>(|value| value), |container| {
                    container.current_environment_is("local").map(bool::from)
                })
                .into(),
            ])
            .map_err(|error| ConsoleError::new(error.to_string()))?;
            let shared = c
                .make_async::<u16>()
                .await
                .map_err(|error| ConsoleError::new(error.to_string()))?;
            assert_eq!(*shared, 16);
            assert!(Arc::ptr_eq(
                &shared,
                &c.make::<u16>()
                    .map_err(|error| ConsoleError::new(error.to_string()))?
            ));
            let EnvironmentResult::String(name) = c
                .current_environment_is(&[])
                .map_err(|e| ConsoleError::new(e.to_string()))?
            else {
                panic!("custom resolver result");
            };
            let matches = bool::from(
                c.current_environment_is("local")
                    .map_err(|e| ConsoleError::new(e.to_string()))?,
            );
            output
                .stdout
                .push_str(&format!("environment:{name}:{matches}"));
            Ok(0)
        })
    }
}
struct DirectoryCommand(CommandDefinition);
impl FrameworkCommand for DirectoryCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        app: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let current = Container::get_instance();
            assert!(std::ptr::eq(current.as_ref(), app.container()));
            current
                .offset_set("directory.probe", Arc::new(2_u32))
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            let definitions = current.get_bindings();
            let original = &definitions
                .get(&ServiceKey::typed::<Greeting>())
                .expect("provider factory")
                .concrete;
            let value = original
                .call_async::<Greeting>(app.container(), ParameterOverrides::new())
                .await
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            let directory = Container::default();
            directory
                .instance(Arc::new(1u32))
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            directory.flush();
            assert!(!directory.bound::<u32>());
            output.stdout.push_str(&format!(
                "directory:{}:{}",
                value.0,
                current
                    .offset_get::<u32>("directory.probe")
                    .map_err(|e| ConsoleError::new(e.to_string()))?
            ));
            current.offset_unset("directory.probe");
            assert!(!current.offset_exists("directory.probe"));
            Ok(0)
        })
    }
}
struct LazyCommand(CommandDefinition);
impl FrameworkCommand for LazyCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        app: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let factory = app.factory::<Greeting>();
            let wrapped = app.wrap(
                Callback::reusable(&[], move |_| {
                    let future = factory();
                    async move {
                        let value = future.await?;
                        tokio::task::yield_now().await;
                        Ok(format!(
                            "lazy:{}:{}",
                            value.0,
                            Greetings::get_facade_root_async().await?.0
                        ))
                    }
                }),
                ParameterOverrides::new(),
            );
            let value = wrapped()
                .await
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            output.stdout.push_str(&value);
            Ok(0)
        })
    }
}
struct MethodCommand(CommandDefinition);
impl FrameworkCommand for MethodCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        app: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let value: String = app
                .call(
                    MethodCall::<CompiledProbe>::class("describe"),
                    ParameterOverrides::new(),
                )
                .await
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            output.stdout.push_str(&value);
            Ok(0)
        })
    }
}
struct VariadicProbe(Vec<Arc<Greeting>>);
struct VariadicCommand(CommandDefinition);
impl FrameworkCommand for VariadicCommand {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        app: &'a Application,
        _: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let value = app
                .make::<VariadicProbe>()
                .await
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            output.stdout.push_str(
                &value
                    .0
                    .iter()
                    .map(|g| g.0.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
            );
            Ok(0)
        })
    }
}
struct Provider;
impl ServiceProvider for Provider {
    fn register<'a>(
        &'a mut self,
        app: &'a Application,
    ) -> openrust::http::HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.container()
                .register_method::<CompiledProbe, String, _>(
                    "describe",
                    vec![ConstructorParam::class::<Greeting>("greeting")],
                    |receiver, args, _| {
                        Box::pin(async move {
                            tokio::task::yield_now().await;
                            Ok(format!(
                                "called:{}:{}",
                                receiver.0.0,
                                args.resolved.service::<Greeting>(0)?.0
                            ))
                        })
                    },
                )?;
            app.container()
                .bind_named::<Greeting, _>("variadic-first", |_| {
                    Ok(Arc::new(Greeting("first".into())))
                })?;
            app.container()
                .bind_named::<Greeting, _>("variadic-second", |_| {
                    Ok(Arc::new(Greeting("second".into())))
                })?;
            app.container()
                .register_class(ClassDescriptor::concrete::<VariadicProbe, _>(
                    vec![ConstructorParam::class::<Greeting>("greetings").variadic()],
                    |args| Ok(Arc::new(VariadicProbe(args.services(0)?))),
                )?)?;
            app.container()
                .when::<VariadicProbe>()?
                .needs::<Greeting>()
                .give_services(["variadic-first", "variadic-second"])?;
            app.container().register_class(
                ClassDescriptor::self_building::<CompiledProbe>(
                    vec![ConstructorParam::class::<Greeting>("greeting")],
                    |args| Ok(Arc::new(CompiledProbe(args.service(0)?))),
                    vec![
                        ConstructorParam::class::<Greeting>("greeting")
                            .with_attribute(ClassAttribute::contextual(|| Ok(ProbeGreeting))),
                        ConstructorParam::scalar::<ServiceKey>("current")
                            .with_attribute(ClassAttribute::contextual(|| Ok(CurrentResolving))),
                        ConstructorParam::scalar::<String>("principal")
                            .nullable()
                            .with_attribute(ClassAttribute::contextual(|| {
                                Ok(RequestAttribute::new("principal"))
                            })),
                        ConstructorParam::scalar::<String>("project")
                            .nullable()
                            .with_attribute(ClassAttribute::contextual(|| {
                                Ok(RouteParameter::default())
                            })),
                    ],
                )?
                .with_projection(class_projection!(CompiledProbe => dyn CompiledProbeView)),
            )?;
            app.container()
                .alias(ServiceKey::typed::<CompiledProbe>(), "compiled.probe")?;
            app.container()
                .after_resolving_attribute::<ObserveConstruction>(|event, container| {
                    let view = event
                        .service::<dyn CompiledProbeView>(container)?
                        .expect("probe view");
                    container.offset_set("projection.attribute", view)
                });
            app.container().after_resolving(
                Some(ServiceKey::typed::<dyn CompiledProbeView>()),
                |event, container| {
                    let view = event
                        .value::<dyn CompiledProbeView>()
                        .expect("projected event value");
                    container.offset_set("projection.event", view)
                },
            )?;
            app.container()
                .singleton_async_named::<u32, _>("parameter-number", |c| {
                    Box::pin(async move {
                        tokio::task::yield_now().await;
                        let value = c
                            .get_last_parameter_override()
                            .get(&ParameterKey::name("number"))
                            .map(|v| v.downcast::<u32>())
                            .transpose()?
                            .map_or(0, |v| *v);
                        Ok(Arc::new(value))
                    })
                })
                .await?;
            app.container()
                .bind_async_named::<u32, _>("async-number", |_| {
                    Box::pin(async {
                        tokio::task::yield_now().await;
                        Ok(Arc::new(3))
                    })
                })
                .await?;
            app.container()
                .bind_async_named::<u32, _>("async-sum", |c| {
                    Box::pin(
                        async move { Ok(Arc::new(*c.get_async::<u32>("async-number").await? + 4)) },
                    )
                })
                .await?;
            app.container()
                .instance_named("rebind-probe", Arc::new(1_u32))?;
            app.container()
                .rebinding::<u32, _>("rebind-probe", |container, value| {
                    container.instance_named("rebind-result", value)?;
                    Ok(())
                })?;
            app.container()
                .instance_named("rebind-probe", Arc::new(2_u32))?;
            app.container()
                .bind::<ExtendedProbe, _>(|_| Ok(Arc::new(ExtendedProbe(1))))
                .unwrap();
            app.container()
                .extend::<ExtendedProbe, _>(ServiceKey::typed::<ExtendedProbe>(), |value, _| {
                    Ok(Arc::new(ExtendedProbe(value.0 + 10)))
                })?;
            app.container()
                .scoped::<ScopedProbe, _>(|_| Ok(Arc::new(ScopedProbe)))
                .unwrap();
            app.container().after_resolving(
                Some(ServiceKey::typed::<ScopedProbe>()),
                |event, c| {
                    assert!(Arc::ptr_eq(
                        &event.value::<ScopedProbe>().unwrap(),
                        &c.make::<ScopedProbe>()?
                    ));
                    c.instance_named("hook-result", Arc::new(String::from("hooked")))
                        .unwrap();
                    Ok(())
                },
            )?;
            app.container()
                .bind_if::<Greeting, _>(|_| Ok(Arc::new(Greeting("from provider".into()))))
                .unwrap();
            let key = ServiceKey::typed::<Greeting>();
            assert!(!app.container().is_shared(key.clone()));
            assert!(!app.container().resolved(key.clone())?);
            app.container()
                .instance(Arc::new(Greeting("temporary override".into())))
                .unwrap();
            assert_eq!(app.container().make::<Greeting>()?.0, "temporary override");
            app.container().forget_instance(key.clone());
            assert_eq!(app.container().make::<Greeting>()?.0, "from provider");
            assert!(app.container().resolved(key)?);
            app.container()
                .alias(ServiceKey::typed::<Greeting>(), "greeting")?;
            app.container()
                .bind::<ContextProbe, _>(|c| Ok(Arc::new(ContextProbe(c.make()?))))
                .unwrap();
            app.container()
                .when::<ContextProbe>()?
                .needs::<Greeting>()
                .give(|_| Ok(Arc::new(Greeting("contextual".into()))))?;
            Ok(())
        })
    }
}
fn routes() -> Result<(), ConsoleError> {
    Artisan::command_with(
        "status:probe {value}",
        |input: &Input, output: &mut Output| {
            let status: i32 = input
                .argument("value")
                .unwrap()
                .as_str()
                .unwrap()
                .parse()
                .unwrap();
            let mut io = input.io(output);
            io.line(format!("raw={status}"));
            io.info("diagnostic");
            Ok(status)
        },
    )?;
    Artisan::command("context:probe", |output| {
        let contextual = ContextProbes::get_facade_root().unwrap();
        output.stdout.push_str(&contextual.0.0);
        assert_eq!(Greetings::get_facade_root().unwrap().0, "from provider");
    })?;
    Artisan::command("rebind:probe", |output| {
        output
            .stdout
            .push_str(&ReboundResults::get_facade_root().unwrap().to_string());
    })?;
    Artisan::command("extend:probe", |output| {
        output
            .stdout
            .push_str(&ExtendedProbes::get_facade_root().unwrap().0.to_string());
    })?;
    Artisan::command("hooks:probe", |output| {
        ScopedProbes::get_facade_root().unwrap();
        output
            .stdout
            .push_str(&HookResults::get_facade_root().unwrap());
    })?;
    Artisan::command("scope:probe", |output: &mut Output| {
        let first = ScopedProbes::get_facade_root().unwrap();
        let second = ScopedProbes::get_facade_root().unwrap();
        assert!(Arc::ptr_eq(&first, &second));
        output.stdout.push_str("scoped");
    })?;
    Artisan::command("probe", |output: &mut Output| {
        let first = Greetings::get_facade_root().unwrap();
        let second = Greetings::get_facade_root().unwrap();
        assert!(Arc::ptr_eq(&first, &second));
        output.stdout.push_str(&first.0);
    })?;
    Ok(())
}
fn create() -> Result<Application, Box<dyn Error + Send + Sync>> {
    Ok(Application::configure_at(env!("CARGO_MANIFEST_DIR").into())
        .with_config(|_, _| Ok(BTreeMap::new()))
        .with_providers(vec![Box::new(Provider)])
        .with_artisan_commands(|artisan| {
            artisan.add_command(Box::new(EnvironmentCommand(CommandDefinition::new(
                clap::Command::new("environment:probe"),
            ))))?;
            artisan.add_command(Box::new(DirectoryCommand(CommandDefinition::new(
                clap::Command::new("directory:probe"),
            ))))?;
            artisan.add_command(Box::new(LazyCommand(CommandDefinition::new(
                clap::Command::new("lazy:probe"),
            ))))?;
            artisan.add_command(Box::new(MethodCommand(CommandDefinition::new(
                clap::Command::new("method:probe"),
            ))))?;
            artisan.add_command(Box::new(VariadicCommand(CommandDefinition::new(
                clap::Command::new("variadic:probe"),
            ))))?;
            artisan.add_command(Box::new(ConstructionCommand(CommandDefinition::new(
                clap::Command::new("construction:probe"),
            ))))?;
            artisan.add_command(Box::new(ParametersProbeCommand(CommandDefinition::new(
                clap::Command::new("parameters:probe"),
            ))))?;
            artisan.add_command(Box::new(AsyncProbeCommand(CommandDefinition::new(
                clap::Command::new("async:probe"),
            ))))
        })
        .with_route_files(Routing::default().commands(routes))
        .try_create()?)
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    if std::env::var_os("TEST_CONTAINER_CHILD").is_some() {
        return openrust::foundation::run_application(create).await;
    }
    let executable = std::env::current_exe().unwrap();
    let mut app = openrust::testing::TestApp::create(|builder| {
        builder.with_route_files(Routing::default().commands(routes))
    })
    .unwrap();
    for (raw, code) in [
        (i32::MIN, 1),
        (-1, 1),
        (0, 0),
        (255, 255),
        (256, 1),
        (i32::MAX, 1),
    ] {
        let value = raw.to_string();
        let args = ["status:probe", "--", &value];
        let captured = app.artisan(args).await;
        assert_eq!(captured.status, raw);
        captured.assert_exit_code(code);
        assert_eq!(captured.stdout, format!("raw={raw}\n"));
        assert_eq!(captured.stderr, "diagnostic\n");
        let output = Command::new(&executable)
            .arg("artisan")
            .args(args)
            .env("TEST_CONTAINER_CHILD", "1")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(i32::from(code)), "{output:?}");
        assert_eq!(output.stdout, captured.stdout.as_bytes());
        assert_eq!(output.stderr, captured.stderr.as_bytes());
    }
    for (args, expected) in [
        (vec!["artisan", "probe"], 0),
        (vec!["artisan", "scope:probe"], 0),
        (vec!["artisan", "context:probe"], 0),
        (vec!["artisan", "hooks:probe"], 0),
        (vec!["artisan", "extend:probe"], 0),
        (vec!["artisan", "rebind:probe"], 0),
        (vec!["artisan", "async:probe"], 0),
        (vec!["artisan", "parameters:probe"], 0),
        (vec!["artisan", "construction:probe"], 0),
        (vec!["artisan", "variadic:probe"], 0),
        (vec!["artisan", "method:probe"], 0),
        (vec!["artisan", "lazy:probe"], 0),
        (vec!["artisan", "directory:probe"], 0),
        (vec!["artisan", "environment:probe"], 0),
        (vec!["artisan", "unknown-command"], 1),
        (vec!["wrong-mode"], 2),
    ] {
        let output = Command::new(&executable)
            .args(&args)
            .env("TEST_CONTAINER_CHILD", "1")
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(expected),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        if expected == 0 {
            assert_eq!(
                output.stdout,
                if args.last() == Some(&"scope:probe") {
                    b"scoped".as_slice()
                } else if args.last() == Some(&"context:probe") {
                    b"contextual".as_slice()
                } else if args.last() == Some(&"hooks:probe") {
                    b"hooked".as_slice()
                } else if args.last() == Some(&"extend:probe") {
                    b"11".as_slice()
                } else if args.last() == Some(&"rebind:probe") {
                    b"2".as_slice()
                } else if args.last() == Some(&"environment:probe") {
                    b"environment:local:true".as_slice()
                } else if args.last() == Some(&"directory:probe") {
                    b"directory:from provider:2".as_slice()
                } else if args.last() == Some(&"lazy:probe") {
                    b"lazy:from provider:from provider".as_slice()
                } else if args.last() == Some(&"method:probe") {
                    b"called:attribute:from provider:from provider".as_slice()
                } else if args.last() == Some(&"variadic:probe") {
                    b"first,second".as_slice()
                } else if args.last() == Some(&"construction:probe") {
                    b"constructed:attribute:from provider".as_slice()
                } else if args.last() == Some(&"parameters:probe") {
                    b"12:0".as_slice()
                } else if args.last() == Some(&"async:probe") {
                    b"7".as_slice()
                } else {
                    b"from provider".as_slice()
                }
            );
            assert!(output.stderr.is_empty());
        } else {
            assert!(!output.stderr.is_empty());
        }
    }
    println!("容器与 Artisan 的 22 组进程检查通过");
    ExitCode::SUCCESS
}
