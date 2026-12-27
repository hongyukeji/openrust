//! Application initialization through the existing installation and migration services.

#[path = "init_full.rs"]
mod full;

use super::{
    extension_command::PACKAGES,
    install_routes_command::{build_application, initialize_routes},
    source_edit::{lock_manifest, read, replace},
};
use crate::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output,
    },
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
};
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs,
    io::{self, IsTerminal as _},
    path::{Path, PathBuf},
    process::Command as Process,
};

/// 在路由装配前检查 API 前缀，按需准备首次启动使用的广播凭据。
pub(super) fn prepare_startup(
    app: &Application,
    arguments: &[OsString],
    selected_env: Option<&str>,
) -> Option<ConsoleError> {
    if !arguments
        .iter()
        .any(|argument| argument == "install:init" || argument == "install:full")
    {
        return None;
    }
    let mut artisan = Artisan::new();
    register(&mut artisan).ok()?;
    let matches = artisan
        .parsing_syntax(app.version())
        .try_get_matches_from(
            std::iter::once(OsStr::new("artisan")).chain(arguments.iter().map(OsString::as_os_str)),
        )
        .ok()?;
    let (command, matches) = matches.subcommand()?;
    let full = match command {
        "install:init" => false,
        "install:full" => true,
        _ => return None,
    };
    let extensions = Extensions::selected(matches, full).ok()?;
    let root = app.base_path();
    let env_path = init_environment_path(root, selected_env, full).ok()?;
    let source = read_init_environment(root, &env_path).ok()?;
    let mut values = parse_environment(&source).ok()?;
    full::process_overrides(&mut values).ok()?;
    if let Err(error) = extensions.validate_api_prefix(&values) {
        return Some(error);
    }
    if !full
        && extensions.has("reverb")
        && reverb_enabled(&values)
        && value(&values, "BROADCAST_CONNECTION", "") == "reverb"
        && !app.booting_started()
    {
        let missing = REVERB_CREDENTIALS
            .into_iter()
            .filter(|(key, _)| credential_missing(&values, key))
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            if let Err(error) = prepare_reverb(&mut values) {
                return Some(error);
            }
            let generated = missing
                .into_iter()
                .map(|(key, field)| (key, field, values[key].clone()))
                .collect::<Vec<_>>();
            // 只在本应用的 booting 阶段补齐空值，仍通过真正的广播驱动校验。
            // 安装预检通过后才把同一组凭据写入所选环境文件。
            use super::super::application::LifecycleCallback;
            app.shared.lifecycle.lock().expect("应用生命周期锁中毒")[1].push(
                LifecycleCallback::Sync(Box::new(move |app| {
                    let config = app.configuration_repository()?;
                    let mut pending = BTreeMap::new();
                    if config.get("broadcasting.default") == Some("reverb".into())
                        && config.get("broadcasting.connections.reverb.driver")
                            == Some("reverb".into())
                    {
                        for (key, field, secret) in generated {
                            let path = format!("broadcasting.connections.reverb.{field}");
                            if config
                                .get(&path)
                                .is_none_or(|v| v.is_null() || v.as_str() == Some(""))
                            {
                                config.set(&path, secret.clone().into())?;
                                pending.insert(key, secret);
                            }
                        }
                        app.container()
                            .instance(std::sync::Arc::new(PendingReverb(pending)))?;
                    }
                    Ok(())
                })),
            );
        }
    }
    None
}

pub(super) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    let mut syntax = clap::Command::new("install:init")
        .about("Configure, install and initialize the application");
    for (name, help) in [
        (
            "force",
            "Overwrite installable scaffolding and allow production migrations",
        ),
        (
            "dry-run",
            "Inspect initialization without writing, connecting or building",
        ),
        (
            "without-migration",
            "Prepare the application but leave database migrations pending",
        ),
    ] {
        syntax = syntax.arg(
            clap::Arg::new(name)
                .long(name)
                .action(clap::ArgAction::SetTrue)
                .help(help),
        );
    }
    syntax = syntax.arg(
        clap::Arg::new("extensions")
            .long("extensions")
            .value_name("LIST")
            .help("Comma-separated extensions: api,broadcasting,reverb,grpc,passport,fortify,passkeys,socialite,precognition,oidc,sso,webhook-client,webhook-server; all selects the standard profile"),
    );
    syntax = syntax.arg(
        clap::Arg::new("starter-kit")
            .long("starter-kit")
            .value_parser(["full", "api"])
            .help("安装用户套件：full 完整网页与用户 API，api 仅用户 API 和必要邮件落地页"),
    );
    artisan.add_command(Box::new(InitCommand(CommandDefinition::new(syntax), false)))?;
    let full = clap::Command::new("install:full")
        .about("使用已有 MySQL 和 Redis 非交互式初始化完整应用")
        .arg(
            clap::Arg::new("dry-run")
                .long("dry-run")
                .action(clap::ArgAction::SetTrue)
                .help("只读查看安装计划"),
        )
        .arg(
            clap::Arg::new("force")
                .long("force")
                .action(clap::ArgAction::SetTrue)
                .help("明确授权生产迁移，保留现有文件和数据"),
        );
    artisan.add_command(Box::new(InitCommand(CommandDefinition::new(full), true)))?;
    full::register(artisan)?;
    artisan.add_command(Box::new(ResourcesCommand(CommandDefinition::new(
        clap::Command::new("install:resources")
            .hide(true)
            .arg(
                clap::Arg::new("extensions")
                    .long("extensions")
                    .required(true),
            )
            .arg(
                clap::Arg::new("force")
                    .long("force")
                    .action(clap::ArgAction::SetTrue),
            ),
    ))))
}
struct InitCommand(CommandDefinition, bool);
impl Command for InitCommand {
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
            let root = app.base_path().to_owned();
            let matches = input.matches();
            let full = self.1;
            let authorize_migration = matches.get_flag("force");
            let force = !full && authorize_migration;
            let dry = matches.get_flag("dry-run");
            let without_migration = !full && matches.get_flag("without-migration");
            let starter = if full {
                None
            } else {
                matches.get_one::<String>("starter-kit").map(String::as_str)
            };
            let mut extensions = Extensions::selected(matches, full)?;
            let interactive =
                !full && !matches.get_flag("no-interaction") && io::stdin().is_terminal() && !dry;
            for file in [
                "Cargo.toml",
                "bootstrap/app.rs",
                "routes/mod.rs",
                "config/mod.rs",
            ] {
                read(&root.join(file))?;
            }
            read(&root.join("Cargo.toml"))?
                .parse::<toml_edit::DocumentMut>()
                .map_err(|_| ConsoleError::new("Invalid Cargo.toml."))?;
            let environment = matches
                .get_many::<String>("env")
                .and_then(|mut values| values.next())
                .cloned();
            let env_path = init_environment_path(&root, environment.as_deref(), full)?;
            let source = read_init_environment(&root, &env_path)?;
            let mut values = parse_environment(&source)?;
            let overrides = if full {
                full::configure(&mut values, env_path.exists())?
            } else {
                full::process_overrides(&mut values)?
            };
            if interactive && matches.get_one::<String>("extensions").is_none() && starter.is_none()
            {
                output.comment("用户套件：user-web 为完整网页与用户 API，user-api 为仅用户 API；也可输入其他扩展名称组成自定义配置，all 保留现有扩展组合。\n");
                let mut choice = BTreeMap::new();
                prompt(&mut choice, "EXTENSIONS", "all", false)?;
                extensions = Extensions::parse(choice.get("EXTENSIONS").map(String::as_str))?;
            }
            loop {
                if interactive {
                    configure(&mut values, extensions.has("reverb"), extensions.has("sms"))?;
                }
                match validate_choices(&values, extensions.has("sms"))
                    .and_then(|()| extensions.validate_application(&root, force, &values))
                {
                    Ok(()) => break,
                    Err(error) if interactive => {
                        eprintln!("{error}");
                        if !confirm("Correct configuration and retry?", true)? {
                            return Err(error);
                        }
                    }
                    Err(error) => return Err(error),
                }
            }
            extensions.validate(&values)?;
            output.info(&format!(
                "Selected extensions: {}.\n",
                extensions.names.join(",")
            ));
            output.info(&format!(
                "Initialization: database={}, cache={}, session={}, queue={}.\n",
                value(&values, "DB_CONNECTION", "sqlite"),
                value(&values, "CACHE_STORE", "database"),
                value(&values, "SESSION_DRIVER", "database"),
                value(&values, "QUEUE_CONNECTION", "database")
            ));
            if extensions.has("api") {
                output.info("API / Sanctum: install API routes and authentication.\n");
            }
            if extensions.has("broadcasting") {
                output.info("broadcasting channels: install channel registration.\n");
            }
            if extensions.has("grpc") {
                output.info("gRPC: install service registration.\n");
            }
            if extensions.has("reverb") {
                output.info("Reverb: install package; listener follows REVERB_ENABLED.\n");
            }
            extensions.report(output);
            if full {
                output.info("完整用户套件：应用 Provider、注册登录和账户页面及相关迁移。\n");
                output.info("官方包默认配置及编译迁移随包发现加载，外部支付、邮件、短信、机器翻译、APM 和身份服务按需提供凭据；无需再次安装。\n");
                if let Err(error) = full::require_connections(&values) {
                    if !dry {
                        return Err(error);
                    }
                    output.comment(&format!("待配置：{error}\n"));
                }
            }
            let manifest = read(&root.join("Cargo.toml"))?;
            for feature in extensions
                .features()
                .into_iter()
                .chain((uses_redis(&values) && !extensions.has("redis")).then_some("redis"))
            {
                super::install_routes_command::enable_feature(&manifest, feature)?;
            }
            let mut paths = vec![
                env_path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or(".env"),
                "Cargo.toml",
                "bootstrap/app.rs",
                "routes/mod.rs",
            ];
            if extensions.has("api") {
                paths.extend([
                    "routes/api.rs",
                    "config/api.rs",
                    "app/models/user.rs",
                    "app/providers/app_service_provider.rs",
                ]);
            }
            if extensions.has("broadcasting") {
                paths.push("routes/channels.rs");
            }
            if extensions.has("grpc") {
                paths.push("routes/grpc.rs");
            }
            for name in ["reverb", "oidc"] {
                if extensions.has(name) {
                    paths.push(if name == "reverb" {
                        "config/reverb.rs"
                    } else {
                        "config/oidc.rs"
                    });
                    paths.push("config/mod.rs");
                }
            }
            if extensions.has("passport") {
                paths.extend([
                    "config/passport.rs",
                    "config/auth.rs",
                    "storage/oauth-public.key",
                    "storage/oauth-private.key",
                ]);
            }
            if extensions.has("fortify") {
                paths.extend([
                    "config/fortify.rs",
                    "bootstrap/providers.rs",
                    "app/actions/fortify",
                    "app/providers/fortify_service_provider.rs",
                    "app/models/user.rs",
                ]);
            }
            if full {
                paths.extend([
                    "config/user.rs",
                    "app/providers/user_service_provider.rs",
                    "app/http/resources/user_resource.rs",
                    "app/actions/fortify/delete_user.rs",
                    "resources/views/user",
                    "database/migrations",
                ]);
            }
            if extensions.has("passport") || extensions.has("fortify") {
                output.info("Package migrations: publish missing migration identities; preserve every historical migration. Existing APP_KEY and Passport key pairs are always preserved.\n");
            }
            for path in paths {
                let action = if root.join(path).exists() {
                    if force
                        && (path == "routes/api.rs"
                            || path == "config/passport.rs"
                            || path == "config/fortify.rs"
                            || path == "config/reverb.rs"
                            || path == "config/oidc.rs"
                            || path.starts_with("app/actions/fortify")
                            || path == "app/providers/fortify_service_provider.rs")
                    {
                        "replace scaffolding"
                    } else {
                        "preserve existing values / integrate"
                    }
                } else {
                    "create / register"
                };
                output.info(&format!("  {path}: {action}\n"));
            }
            if dry {
                if full {
                    output.info(
                        "迁移计划：正式构建后核对 MySQL 迁移账本；按原安装器发布缺失的资源。\n",
                    );
                }
                output.info("Dry run: no files, keys, database connections, builds or migrations were changed.\n");
                return Ok(0);
            }
            let production = value(&values, "APP_ENV", "production") == "production";
            if (full && production && !authorize_migration)
                || (!full
                    && !without_migration
                    && !crate::console::confirm_production(production, matches)?)
            {
                return Err(ConsoleError::new(
                    "Initialization cancelled: production migrations require confirmation or --force. No changes were made.",
                ));
            }
            let migration_force = authorize_migration || production;
            if interactive
                && !confirm(
                    "Apply this configuration and initialize the application?",
                    true,
                )?
            {
                return Err(ConsoleError::new(
                    "Initialization cancelled; no changes were made.",
                ));
            }
            let mut source_lock = lock_manifest(&root)?;
            let database = loop {
                match verify_connections(app, &values, full).await {
                    Ok(database) => break database,
                    Err(error) if interactive => {
                        eprintln!("{error}");
                        if !confirm("Edit connection settings and retry?", true)? {
                            return Err(error);
                        }
                        configure(&mut values, extensions.has("reverb"), extensions.has("sms"))?;
                        validate_choices(&values, extensions.has("sms"))?;
                        extensions.validate(&values)?;
                        extensions.validate_application(&root, force, &values)?;
                    }
                    Err(error) => return Err(error),
                }
            };
            if extensions.has("reverb") {
                if reverb_enabled(&values) && app.container().bound::<PendingReverb>() {
                    let pending = app
                        .container()
                        .make::<PendingReverb>()
                        .map_err(|error| ConsoleError::new(error.to_string()))?;
                    for (&key, secret) in &pending.0 {
                        if credential_missing(&values, key) {
                            values.insert(key.to_owned(), secret.clone());
                        }
                    }
                }
                prepare_reverb(&mut values)?;
            }
            if extensions.has("passkeys") && !values.contains_key("APP_URL") {
                let origin = format!("http://localhost:{}", value(&values, "APP_PORT", "8000"));
                values.insert("APP_URL".to_owned(), origin);
            }
            let generate_key = key_missing(&values);
            let generated_key = if generate_key {
                if std::env::var_os("APP_KEY").is_some() {
                    return Err(ConsoleError::new(
                        "请先清除或修正进程环境中空的 APP_KEY，再重新初始化",
                    ));
                }
                let cipher = value(&values, "APP_CIPHER", "AES-256-CBC")
                    .parse::<crate::encryption::Cipher>()
                    .map_err(|_| ConsoleError::new("Unsupported APP_CIPHER."))?;
                Some(super::key_generate_command::generate_encoded_key(cipher)?)
            } else {
                None
            };
            for (key, previous) in overrides {
                if let Some(previous) = previous {
                    values.insert(key, previous);
                } else {
                    values.remove(&key);
                }
            }
            if let Some(key) = &generated_key {
                values.insert("APP_KEY".to_owned(), key.to_string());
            }
            let updated = update_environment(&source, &values)?;
            if env_path.exists() {
                let mut editor = crate::config::EnvironmentFile::open(&env_path)
                    .and_then(|file| file.edit())
                    .map_err(|e| ConsoleError::new(e.to_string()))?;
                if editor.original() != source {
                    return Err(ConsoleError::new("环境文件已在初始化期间变化，请重新执行"));
                }
                editor
                    .replace_content(updated)
                    .map_err(|e| ConsoleError::new(e.to_string()))?;
                editor
                    .save()
                    .map_err(|e| ConsoleError::new(e.to_string()))?;
            } else {
                create_environment(&env_path, &updated)?;
            }
            let manifest_path = root.join("Cargo.toml");
            for feature in extensions
                .features()
                .into_iter()
                .chain((uses_redis(&values) && !extensions.has("redis")).then_some("redis"))
            {
                let previous = read(&manifest_path)?;
                if let Some(updated) =
                    super::install_routes_command::enable_feature(&previous, feature)?
                {
                    replace(&manifest_path, &previous, &updated)?;
                }
            }
            let timestamp = super::vendor_publish_command::migration_publication_timestamp(app)?;
            for event in initialize_routes(&root, force, timestamp, &extensions.names)? {
                crate::support::facades::Event::dispatch(event)
                    .await
                    .map_err(|error| ConsoleError::new(error.to_string()))?;
            }
            // 已写入的连接可能依赖新启用的驱动，不能用旧二进制再次启动应用。
            let cache_path = app
                .container()
                .get::<PathBuf>("config.cache.path")
                .map_err(|error| ConsoleError::new(error.to_string()))?;
            crate::config::cache::ConfigurationCache::clear(&cache_path)
                .map_err(|error| ConsoleError::new(error.to_string()))?;
            let registry = app
                .make::<super::installation::ExtensionInstallers>()
                .await
                .map_err(|error| ConsoleError::new(error.to_string()))?;
            let services = extensions.services();
            if !services.is_empty() {
                if services.iter().all(|name| registry.get(name).is_some()) {
                    let installation =
                        super::installation::SourceInstallation::from_lock(app, source_lock);
                    install_resources(&installation, &extensions, force, output).await?;
                    source_lock = installation.into_lock();
                } else {
                    output.info("Loading selected package installers in one bootstrap build.\n");
                    let build_root = root.clone();
                    let bootstrap =
                        tokio::task::spawn_blocking(move || build_application(&build_root))
                            .await
                            .map_err(|error| ConsoleError::new(error.to_string()))??;
                    // The new process acquires the same fail-fast lock; no nested installer locks.
                    drop(source_lock);
                    let selection = if full {
                        "full".into()
                    } else {
                        extensions.names.join(",")
                    };
                    let mut args = vec![
                        "install:resources",
                        "--extensions",
                        &selection,
                        "--no-interaction",
                    ];
                    if force {
                        args.push("--force");
                    }
                    run(&bootstrap, &root, &args, environment.as_deref())?;
                    source_lock = lock_manifest(&root)?;
                }
            }
            let _source_lock = source_lock;
            // One final rebuild for all generated modules before the single migration pass.
            let build_root = root.clone();
            let executable = tokio::task::spawn_blocking(move || build_application(&build_root))
                .await
                .map_err(|e| ConsoleError::new(e.to_string()))??;
            let command_root = root.clone();
            let (executable, command_root, environment) = tokio::task::spawn_blocking(move || {
                // Cached configuration must not hide settings just confirmed by the developer.
                run(
                    &executable,
                    &command_root,
                    &["config:clear", "--no-interaction"],
                    environment.as_deref(),
                )?;
                if let Some(database) = database {
                    run(
                        &executable,
                        &command_root,
                        &[full::PROBE, "configuration", &database, "--no-interaction"],
                        environment.as_deref(),
                    )?;
                }
                if !without_migration {
                    let mut args = vec!["migrate"];
                    if migration_force {
                        args.push("--force");
                    }
                    if !interactive {
                        args.push("--no-interaction");
                    }
                    if full {
                        args.push("--isolated=12");
                    }
                    run(&executable, &command_root, &args, environment.as_deref())?;
                }
                Ok::<_, ConsoleError>((executable, command_root, environment))
            })
            .await
            .map_err(|e| ConsoleError::new(e.to_string()))??;
            if full {
                full::verify(&executable, &command_root, environment.as_deref()).await?;
                output.info("完整初始化通过 HTTP、Artisan 和 Redis Worker 自检。可用 cargo run 启动应用。\n");
            }
            if without_migration {
                output.comment("Configuration and installation prepared; migrations are pending. Initialization is not yet complete.\n");
            } else if !full {
                output.info(
                    "Application initialized for the selected profile. Start it with cargo run.\n",
                );
            }
            if extensions.has("sms") && value(&values, "SMS_DRIVER", "log") != "log" {
                output.comment("SMS credentials are configured; no SMS was sent. Provider account, sender identity, templates and handset delivery still require verification.\n");
            }
            Ok(0)
        })
    }
}

const DEFAULT_EXTENSIONS: &str = "api,broadcasting,reverb,grpc,inertia";
const AUTH_EXTENSIONS: &str = "passport,fortify,passkeys,socialite,precognition,oidc,sso";
const USER_EXTENSIONS: &str = "user-web,user-api";
const WEBHOOK_EXTENSIONS: &str = "webhook-client,webhook-server";

struct Extensions {
    names: Vec<String>,
}

impl Extensions {
    fn selected(matches: &clap::ArgMatches, full: bool) -> Result<Self, ConsoleError> {
        if full {
            return Self::complete();
        }
        let starter = matches.get_one::<String>("starter-kit").map(String::as_str);
        let selection = matches
            .get_one::<String>("extensions")
            .map(String::as_str)
            .or_else(|| starter.map(|_| "api,fortify"));
        let mut extensions = Self::parse(selection)?;
        if let Some(starter) = starter {
            let profile = if starter == "full" {
                "user-web"
            } else {
                "user-api"
            };
            extensions.names.push(profile.into());
            extensions = Self::parse(Some(&extensions.names.join(",")))?;
        }
        Ok(extensions)
    }

    fn complete() -> Result<Self, ConsoleError> {
        let mut extensions = Self::parse(Some("all"))?;
        extensions.names.push("user-web".into());
        extensions
            .names
            .extend(WEBHOOK_EXTENSIONS.split(',').map(str::to_owned));
        extensions
            .names
            .extend(PACKAGES.iter().map(|name| (*name).to_owned()));
        Ok(extensions)
    }

    fn parse(selection: Option<&str>) -> Result<Self, ConsoleError> {
        let selection = selection.unwrap_or("all");
        let mut names = Vec::new();
        for name in selection.split(',').map(str::trim) {
            if name == "all" {
                if selection.trim() != "all" {
                    return Err(ConsoleError::new("Use --extensions=all on its own."));
                }
                names.extend(DEFAULT_EXTENSIONS.split(',').map(str::to_owned));
                names.extend(AUTH_EXTENSIONS.split(',').map(str::to_owned));
                break;
            }
            if !DEFAULT_EXTENSIONS.split(',').any(|known| known == name)
                && !AUTH_EXTENSIONS.split(',').any(|known| known == name)
                && !USER_EXTENSIONS.split(',').any(|known| known == name)
                && !WEBHOOK_EXTENSIONS.split(',').any(|known| known == name)
                && !PACKAGES.contains(&name)
            {
                return Err(ConsoleError::new(format!(
                    "Unknown initialization extension `{name}`. Supported: {DEFAULT_EXTENSIONS},{AUTH_EXTENSIONS},{USER_EXTENSIONS},{WEBHOOK_EXTENSIONS},{}. No changes were made.",
                    PACKAGES.join(",")
                )));
            }
            if !names.iter().any(|known| known == name) {
                names.push(name.to_owned());
            }
        }
        for (extension, required) in [("chat", "reverb"), ("ai-gateway", "ai")] {
            if names.iter().any(|name| name == extension)
                && !names.iter().any(|name| name == required)
            {
                names.push(required.to_owned());
            }
        }
        if names.iter().any(|name| name == "reverb")
            && !names.iter().any(|name| name == "broadcasting")
        {
            names.push("broadcasting".to_owned());
        }
        for (extension, dependencies) in [
            ("passport", &["api"][..]),
            ("passkeys", &["fortify"][..]),
            ("sso", &["oidc", "fortify"][..]),
            ("user-web", &["api", "fortify"][..]),
            ("user-api", &["api", "fortify"][..]),
        ] {
            if names.iter().any(|name| name == extension) {
                for dependency in dependencies {
                    if !names.iter().any(|name| name == dependency) {
                        names.push((*dependency).to_owned());
                    }
                }
            }
        }
        if names.iter().any(|name| name == "user-web")
            && names.iter().any(|name| name == "user-api")
        {
            return Err(ConsoleError::new(
                "用户套件的 full 和 api 预设不能同时选择；尚未修改文件",
            ));
        }
        Ok(Self { names })
    }

    fn validate_api_prefix(&self, env: &BTreeMap<String, String>) -> Result<(), ConsoleError> {
        if self.has("user-web") || self.has("user-api") {
            let passkeys = self.has("passkeys")
                || matches!(
                    value(env, "USER_PASSKEYS", "false")
                        .to_ascii_lowercase()
                        .as_str(),
                    "true" | "(true)" | "1"
                );
            if (self.has("user-web") || passkeys)
                && value(env, "API_PREFIX", "api").trim_matches('/').is_empty()
            {
                return Err(ConsoleError::new(
                    "API_PREFIX 不能在网页或通行密钥用户套件中留空；尚未修改文件",
                ));
            }
        }
        Ok(())
    }

    fn validate_application(
        &self,
        root: &Path,
        force: bool,
        env: &BTreeMap<String, String>,
    ) -> Result<(), ConsoleError> {
        self.validate_api_prefix(env)?;
        if self.has("user-web") || self.has("user-api") {
            for key in [
                "USER_REGISTRATION",
                "USER_EMAIL_VERIFICATION",
                "USER_TWO_FACTOR",
                "USER_PASSKEYS",
            ] {
                if env.get(key).is_some_and(|value| {
                    !matches!(
                        value.to_ascii_lowercase().as_str(),
                        "true" | "false" | "(true)" | "(false)" | "1" | "0"
                    )
                }) {
                    return Err(ConsoleError::new(format!(
                        "{key} 必须是有效布尔值；尚未修改文件"
                    )));
                }
            }
            if let Some(days) = env.get("USER_TOKEN_EXPIRATION_DAYS")
                && !days.parse::<u64>().ok().is_some_and(|days| {
                    days > 0
                        && days
                            .checked_mul(86400)
                            .is_some_and(|seconds| seconds <= i64::MAX as u64)
                })
            {
                return Err(ConsoleError::new(
                    "USER_TOKEN_EXPIRATION_DAYS 必须是有效的正整数天数；尚未修改文件",
                ));
            }
            if env
                .get("USER_STARTER_PROFILE")
                .is_some_and(|profile| profile != if self.has("user-web") { "full" } else { "api" })
            {
                return Err(ConsoleError::new(
                    "USER_STARTER_PROFILE 与所选用户套件预设不一致；请调整环境配置或选择匹配的预设，尚未修改文件",
                ));
            }
            super::source_edit::enable_stateful_api(&read(&root.join("bootstrap/app.rs"))?)?;
            let provider_path = root.join("bootstrap/providers.rs");
            let providers = read(&provider_path)?;
            if !providers
                .contains("crate::app::providers::user_service_provider::UserServiceProvider")
            {
                super::provider_make_command::append_registration(
                    &providers,
                    &provider_path,
                    "#[cfg(feature = \"fortify\")]\nBox::new(crate::app::providers::user_service_provider::UserServiceProvider),",
                )?;
            }
            for relative in [
                "app/models/user.rs",
                "app/providers/mod.rs",
                "bootstrap/providers.rs",
            ] {
                let source = read(&root.join(relative))?;
                if relative == "app/models/user.rs" {
                    super::source_edit::UserModelSource::parse(&source)?;
                }
            }
        }
        if (self.has("passkeys")
            || (self.has("user-web") || self.has("user-api"))
                && env.get("USER_PASSKEYS").is_some_and(|value| {
                    matches!(value.to_ascii_lowercase().as_str(), "true" | "(true)" | "1")
                }))
            && (force || !root.join("config/fortify.rs").exists())
        {
            let fallback = format!("http://localhost:{}", value(env, "APP_PORT", "8000"));
            let origin = value(env, "APP_URL", &fallback);
            let valid = url::Url::parse(origin).is_ok_and(|url| {
                matches!(url.host(), Some(url::Host::Domain(host)) if !host.is_empty())
                    && (url.scheme() == "https"
                        || (url.scheme() == "http" && url.host_str() == Some("localhost")))
                    && url.origin().ascii_serialization() == origin
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.query().is_none()
                    && url.fragment().is_none()
            });
            if !valid {
                return Err(ConsoleError::new(
                    "Passkeys requires an exact HTTPS APP_URL origin with a domain name (no path); HTTP localhost is allowed for development, for example APP_URL=http://localhost:8000. Correct APP_URL or omit passkeys from --extensions. No changes were made.",
                ));
            }
        }
        Ok(())
    }

    fn features(&self) -> Vec<&str> {
        super::extension_command::features()
            .filter(|feature| {
                self.has(if *feature == "sanctum" {
                    "api"
                } else {
                    feature
                })
            })
            .collect()
    }
    fn services(&self) -> Vec<&str> {
        [
            "passport", "user-web", "user-api", "fortify", "oidc", "reverb",
        ]
        .into_iter()
        .filter(|name| self.has(name))
        .collect()
    }
    fn report(&self, output: &mut Output) {
        if self.has("webhook-client") {
            output.info("Webhook 接收：启用包发现及编译迁移。请按应用需要配置签名凭据、回调路由和处理任务。\n");
        }
        if self.has("webhook-server") {
            output.info("Webhook 发送：启用包发现及编译迁移。请按应用需要配置目标许可、签名凭据和 Worker。\n");
        }
        if self.has("user-web") || self.has("user-api") {
            output.info("用户认证套件：显式装配配置、应用 Provider、认证页面及安全用户资源；保留现有业务文件与凭据。邮件、可选身份供应商及生产部署须按实际环境验收。\n");
        }
        if self.has("passport") {
            output.info("Passport: install keys, migrations, User token support and the independent api guard; /user remains auth:sanctum. Register OAuth clients for your consumers.\n");
        }
        if self.has("fortify") && !self.has("user-web") && !self.has("user-api") {
            output.info("Fortify / Passkeys: install authentication actions, provider, configuration and migrations. New configuration uses views=false and email-verification; Passkeys is enabled when selected. Existing custom configuration is preserved. Configure the frontend password.reset route or ResetPassword::create_url_using. Verify mail delivery and HTTPS / exact WebAuthn origins before production use.\n");
        }
        if self.has("socialite") {
            output.comment("Socialite: enable package; external configuration pending: provider credentials, callbacks and explicit local account binding.\n");
        }
        if self.has("precognition") {
            output.info("Precognition middleware is available; apply precognitive to the routes you choose to validate.\n");
        }
        if self.has("oidc") || self.has("sso") {
            output.comment("OIDC / SSO: enable package; external configuration pending: issuer, client credentials, registered callbacks, local account binding and application routes. This does not configure a production identity provider or global logout.\n");
        }
    }

    fn has(&self, name: &str) -> bool {
        self.names.iter().any(|selected| selected == name)
    }

    fn validate(&self, env: &BTreeMap<String, String>) -> Result<(), ConsoleError> {
        if !self.has("reverb")
            && (reverb_enabled(env) || value(env, "BROADCAST_CONNECTION", "log") == "reverb")
        {
            return Err(ConsoleError::new(
                "Reverb is configured but was not selected. Include reverb in --extensions or disable its listener and broadcast connection. No changes were made.",
            ));
        }
        Ok(())
    }
}

fn value<'a>(env: &'a BTreeMap<String, String>, key: &str, default: &'a str) -> &'a str {
    env.get(key).map(String::as_str).unwrap_or(default)
}
fn init_environment_path(
    root: &Path,
    selected: Option<&str>,
    full: bool,
) -> Result<PathBuf, ConsoleError> {
    match selected {
        Some(name)
            if name.is_empty()
                || !name.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')
                }) =>
        {
            Err(ConsoleError::new("Invalid environment file suffix."))
        }
        Some(name) => Ok(root.join(format!(".env.{name}"))),
        None if full => {
            crate::foundation::bootstrap::LoadEnvironmentVariables::snapshot(root, None, false)
                .map(|snapshot| snapshot.file)
                .map_err(|_| ConsoleError::new("无法选择初始化环境文件，请检查 APP_ENV"))
        }
        None => Ok(root.join(".env")),
    }
}

fn read_init_environment(root: &Path, env_path: &Path) -> Result<String, ConsoleError> {
    if env_path.is_symlink() {
        return Err(ConsoleError::new(
            "Refusing to replace a symlinked .env file.",
        ));
    }
    if env_path.exists() {
        read(env_path)
    } else {
        read(&root.join(".env.example"))
    }
}

fn parse_environment(source: &str) -> Result<BTreeMap<String, String>, ConsoleError> {
    dotenvy::from_read_iter(source.trim_start_matches('\u{feff}').as_bytes())
        .map(|entry| {
            entry.map_err(|_| {
                ConsoleError::new("Invalid .env syntax; correct the configuration and retry.")
            })
        })
        .collect()
}
fn update_environment(
    source: &str,
    values: &BTreeMap<String, String>,
) -> Result<String, ConsoleError> {
    let original = parse_environment(source)?;
    crate::config::render_environment(
        source,
        values
            .iter()
            .filter(|(key, value)| {
                // 不改写未变更项，保留原文件中的变量引用与引号。
                original.get(*key) != Some(*value)
                    || (key.as_str() == "APP_KEY" && value.is_empty())
            })
            .map(|(key, value)| {
                (
                    key.as_str(),
                    value.as_str(),
                    key == "APP_KEY" && value.is_empty(),
                )
            }),
    )
    .map_err(|e| ConsoleError::new(e.to_string()))
}
fn create_environment(path: &Path, content: &str) -> Result<(), ConsoleError> {
    crate::config::EnvironmentFile::create(path, content)
        .map(|_| ())
        .map_err(|e| ConsoleError::new(e.to_string()))
}
fn prompt(
    env: &mut BTreeMap<String, String>,
    key: &str,
    default: &str,
    secret: bool,
) -> Result<(), ConsoleError> {
    let current = value(env, key, default).to_owned();
    let term = ::console::Term::stderr();
    let label = if secret {
        format!("{key} [Enter keeps existing value]: ")
    } else {
        format!("{key} [{current}]: ")
    };
    term.write_str(&label)
        .map_err(|e| ConsoleError::new(e.to_string()))?;
    let entered = if secret {
        term.read_secure_line()
    } else {
        term.read_line()
    }
    .map_err(|e| ConsoleError::new(e.to_string()))?;
    if entered.is_empty() && current.is_empty() && !env.contains_key(key) {
        return Ok(());
    }
    env.insert(
        key.to_owned(),
        if entered.is_empty() { current } else { entered },
    );
    Ok(())
}
fn confirm(question: &str, default: bool) -> Result<bool, ConsoleError> {
    let term = ::console::Term::stderr();
    term.write_str(&format!(
        "{question} {} ",
        if default { "[Y/n]" } else { "[y/N]" }
    ))
    .map_err(|e| ConsoleError::new(e.to_string()))?;
    let answer = term
        .read_line()
        .map_err(|e| ConsoleError::new(e.to_string()))?;
    Ok(if answer.trim().is_empty() {
        default
    } else {
        matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
    })
}
fn configure(
    env: &mut BTreeMap<String, String>,
    reverb: bool,
    sms: bool,
) -> Result<(), ConsoleError> {
    for (key, default) in [
        ("APP_NAME", "Application"),
        ("APP_URL", "http://127.0.0.1:8000"),
        ("APP_TIMEZONE", "Asia/Shanghai"),
        ("APP_LOCALE", "zh-Hans"),
        ("DB_CONNECTION", "mysql"),
    ] {
        prompt(env, key, default, false)?;
    }
    if value(env, "DB_CONNECTION", "sqlite") != "sqlite" {
        let port = if value(env, "DB_CONNECTION", "") == "pgsql" {
            "5432"
        } else {
            "3306"
        };
        for (key, default, secret) in [
            ("DB_HOST", "127.0.0.1", false),
            ("DB_PORT", port, false),
            ("DB_DATABASE", "openrust", false),
            ("DB_USERNAME", "root", false),
            ("DB_PASSWORD", "", true),
        ] {
            prompt(env, key, default, secret)?;
        }
    }
    for (key, default) in [
        ("CACHE_STORE", "database"),
        ("SESSION_DRIVER", "database"),
        ("QUEUE_CONNECTION", "database"),
        ("MAIL_MAILER", "log"),
        ("SMS_DRIVER", "log"),
    ] {
        if key == "SMS_DRIVER" && !sms {
            continue;
        }
        prompt(env, key, default, false)?;
    }
    if value(env, "MAIL_MAILER", "log") == "smtp" {
        for (key, default, secret) in [
            ("MAIL_HOST", "127.0.0.1", false),
            ("MAIL_PORT", "2525", false),
            ("MAIL_SCHEME", "smtp", false),
            ("MAIL_USERNAME", "null", false),
            ("MAIL_PASSWORD", "null", true),
            ("MAIL_FROM_ADDRESS", "hello@example.com", false),
        ] {
            prompt(env, key, default, secret)?;
        }
    }
    for key in sms_credential_keys(if sms {
        value(env, "SMS_DRIVER", "log")
    } else {
        "log"
    }) {
        let secret = key.contains("SECRET") || key.ends_with("KEY") || key.ends_with("PASSWORD");
        prompt(env, key, "", secret)?;
    }
    if reverb {
        prompt(env, "REVERB_ENABLED", "false", false)?;
    }
    if reverb && reverb_enabled(env) {
        for (key, default) in [
            ("REVERB_SERVER_HOST", "127.0.0.1"),
            ("REVERB_SERVER_PORT", "8080"),
            ("REVERB_HOST", "127.0.0.1"),
            ("REVERB_PORT", "8080"),
            ("REVERB_SCHEME", "http"),
            ("BROADCAST_CONNECTION", "reverb"),
        ] {
            prompt(env, key, default, false)?;
        }
    }
    if uses_redis(env) {
        for (key, default, secret) in [
            ("REDIS_HOST", "127.0.0.1", false),
            ("REDIS_PORT", "6379", false),
            ("REDIS_USERNAME", "", false),
            ("REDIS_PASSWORD", "", true),
            ("REDIS_DB", "0", false),
        ] {
            prompt(env, key, default, secret)?;
        }
    }
    Ok(())
}
fn validate_choices(env: &BTreeMap<String, String>, sms: bool) -> Result<(), ConsoleError> {
    let cipher = value(env, "APP_CIPHER", "AES-256-CBC");
    cipher
        .parse::<crate::encryption::Cipher>()
        .map_err(|_| ConsoleError::new("Unsupported APP_CIPHER."))?;
    if !key_missing(env) {
        let previous = value(env, "APP_PREVIOUS_KEYS", "")
            .split(',')
            .filter(|s| !s.trim().is_empty())
            .map(str::trim)
            .collect::<Vec<_>>();
        let repository = crate::config::Repository::new(BTreeMap::from([(
            "app".to_owned(),
            serde_json::json!({"key":value(env,"APP_KEY",""),"cipher":cipher,"previous_keys":previous}),
        )]));
        crate::encryption::resolve_encrypter(&repository).map_err(|_| ConsoleError::new("APP_KEY or APP_PREVIOUS_KEYS is invalid for APP_CIPHER. Existing keys were preserved; correct the configuration before initializing."))?;
    }
    for (key, default, allowed) in [
        (
            "DB_CONNECTION",
            "sqlite",
            &["sqlite", "mysql", "mariadb", "pgsql", "postgres"][..],
        ),
        (
            "CACHE_STORE",
            "database",
            &["database", "file", "redis", "array"][..],
        ),
        (
            "SESSION_DRIVER",
            "database",
            &["database", "file", "redis", "cookie", "array"][..],
        ),
        (
            "QUEUE_CONNECTION",
            "database",
            &["database", "redis", "sync"][..],
        ),
        ("MAIL_MAILER", "log", &["log", "smtp"][..]),
        (
            "SMS_DRIVER",
            "log",
            &[
                "log", "aliyun", "tencent", "twilio", "vonage", "smsbao", "yunpian",
            ][..],
        ),
    ] {
        if key == "SMS_DRIVER" && !sms {
            continue;
        }
        let driver = value(env, key, default);
        let supported = if key == "SESSION_DRIVER" {
            allowed.iter().any(|name| driver.eq_ignore_ascii_case(name))
        } else {
            allowed.contains(&driver)
        };
        if !supported {
            return Err(ConsoleError::new(format!(
                "{key}: this initialization profile does not support the configured driver. Existing configuration was preserved; configure it separately or choose a supported initialization driver."
            )));
        }
    }
    for key in sms_credential_keys(if sms {
        value(env, "SMS_DRIVER", "log")
    } else {
        "log"
    }) {
        if value(env, key, "").is_empty()
            || matches!(
                value(env, key, "").to_ascii_lowercase().as_str(),
                "null" | "(null)"
            )
        {
            return Err(ConsoleError::new(format!(
                "Missing {key} for the selected SMS driver; configure credentials or choose log."
            )));
        }
    }
    if !matches!(
        value(env, "REVERB_ENABLED", "false")
            .to_ascii_lowercase()
            .as_str(),
        "true" | "false" | "(true)" | "(false)" | "1" | "0"
    ) {
        return Err(ConsoleError::new("REVERB_ENABLED must be a boolean."));
    }
    Ok(())
}

fn sms_credential_keys(driver: &str) -> &'static [&'static str] {
    match driver {
        "aliyun" => &["SMS_ALIYUN_ACCESS_KEY_ID", "SMS_ALIYUN_ACCESS_KEY_SECRET"],
        "tencent" => &[
            "SMS_TENCENT_SECRET_ID",
            "SMS_TENCENT_SECRET_KEY",
            "SMS_TENCENT_SDK_APP_ID",
        ],
        "twilio" => &[
            "SMS_TWILIO_ACCOUNT_SID",
            "SMS_TWILIO_API_KEY_SID",
            "SMS_TWILIO_API_KEY_SECRET",
        ],
        "vonage" => &[
            "SMS_VONAGE_API_KEY",
            "SMS_VONAGE_API_SECRET",
            "SMS_VONAGE_FROM",
        ],
        "smsbao" => &["SMS_SMSBAO_USERNAME", "SMS_SMSBAO_API_KEY"],
        "yunpian" => &["SMS_YUNPIAN_API_KEY"],
        _ => &[],
    }
}
fn reverb_enabled(env: &BTreeMap<String, String>) -> bool {
    matches!(
        value(env, "REVERB_ENABLED", "false")
            .to_ascii_lowercase()
            .as_str(),
        "true" | "(true)" | "1"
    )
}
struct PendingReverb(BTreeMap<&'static str, String>);
const REVERB_CREDENTIALS: [(&str, &str); 3] = [
    ("REVERB_APP_ID", "app_id"),
    ("REVERB_APP_KEY", "key"),
    ("REVERB_APP_SECRET", "secret"),
];
fn credential_missing(env: &BTreeMap<String, String>, key: &str) -> bool {
    matches!(
        value(env, key, "").to_ascii_lowercase().as_str(),
        "" | "null" | "(null)"
    )
}
fn prepare_reverb(env: &mut BTreeMap<String, String>) -> Result<(), ConsoleError> {
    if reverb_enabled(env) {
        for (key, default) in [
            ("REVERB_MODE", "embedded"),
            ("REVERB_SERVER_HOST", "127.0.0.1"),
            ("REVERB_SERVER_PORT", "8080"),
            ("REVERB_HOST", "127.0.0.1"),
            ("REVERB_PORT", "8080"),
            ("REVERB_SCHEME", "http"),
        ] {
            env.entry(key.to_owned())
                .or_insert_with(|| default.to_owned());
        }
        for (key, _) in REVERB_CREDENTIALS {
            if credential_missing(env, key) {
                let bytes = crate::encryption::Encrypter::generate_key(
                    crate::encryption::Cipher::Aes256Cbc,
                )
                .map_err(|_| {
                    ConsoleError::new("Could not generate Reverb application credentials.")
                })?;
                let generated = bytes
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>();
                env.insert(key.to_owned(), generated);
            }
        }
    }
    Ok(())
}
fn key_missing(env: &BTreeMap<String, String>) -> bool {
    let key = value(env, "APP_KEY", "");
    key.is_empty() || matches!(key.to_ascii_lowercase().as_str(), "null" | "(null)")
}
fn uses_redis(env: &BTreeMap<String, String>) -> bool {
    uses_redis_sessions(env)
        || ["CACHE_STORE", "QUEUE_CONNECTION"]
            .into_iter()
            .any(|key| value(env, key, "") == "redis")
}
fn uses_redis_sessions(env: &BTreeMap<String, String>) -> bool {
    value(env, "SESSION_DRIVER", "").eq_ignore_ascii_case("redis")
}
async fn verify_connections(
    app: &Application,
    env: &BTreeMap<String, String>,
    full: bool,
) -> Result<Option<String>, ConsoleError> {
    let root = app.base_path();
    let connection_failed = "数据库连接预检失败，请检查 DB_* 配置、账号权限和服务端 TLS 要求";
    let query = async {
        // 使用待写入的配置验证写端点，不能沿用启动时的缓存或读副本。
        let environment = env
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        let repository = app.load_repository(&environment, None).map_err(|source| {
            InstallPreflightError::into_console("无法加载安装预检配置", source)
        })?;
        let has_url = ["DATABASE_URL", "DB_URL", "DB_WRITE_URL"]
            .iter()
            .any(|key| {
                env.get(*key)
                    .is_some_and(|url| !url.is_empty() && url != "null")
            });
        if value(env, "DB_CONNECTION", "sqlite") == "sqlite" && !has_url {
            let filename = value(env, "DB_DATABASE", "database/database.sqlite");
            if filename != ":memory:"
                && let Some(parent) = root.join(filename).parent()
            {
                fs::create_dir_all(parent).map_err(|source| {
                    InstallPreflightError::into_console("无法创建 SQLite 数据库目录", source)
                })?;
            }
            use crate::contracts::config::Repository as _;
            repository
                .set("database.connections.sqlite.create_if_missing", true.into())
                .map_err(|source| {
                    InstallPreflightError::into_console("无法配置 SQLite 建库", source)
                })?;
        }
        let manager = crate::database::DatabaseManager::new(std::sync::Arc::new(repository), root);
        let connection = manager
            .connection(None)
            .map_err(|source| InstallPreflightError::into_console(connection_failed, source))?;
        connection.use_write_connection_when_reading(true);
        if full && connection.get_driver_name() != "mysql" {
            return Err(ConsoleError::new("完整安装需要 MySQL 写连接"));
        }
        let sql = if full {
            "SELECT DATABASE()"
        } else {
            "SELECT 1"
        };
        let result = connection.scalar(sql, &[]).await;
        connection.close().await;
        match (
            full,
            result
                .map_err(|source| InstallPreflightError::into_console(connection_failed, source))?,
        ) {
            (true, crate::database::Value::Text(name)) if !name.is_empty() => Ok(Some(name)),
            (true, _) => Err(ConsoleError::new("MySQL 连接未选择数据库")),
            (false, _) => Ok(None),
        }
    };
    let database = tokio::time::timeout(std::time::Duration::from_secs(10), query)
        .await
        .map_err(|source| InstallPreflightError::into_console("数据库连接预检超时", source))??;
    if value(env, "MAIL_MAILER", "log") == "smtp" {
        let optional = |name: &str| {
            env.get(name)
                .filter(|s| !matches!(s.to_ascii_lowercase().as_str(), "null" | "(null)"))
                .map(|s| serde_json::json!(s))
                .unwrap_or_default()
        };
        let port = value(env, "MAIL_PORT", "2525")
            .parse::<u16>()
            .map_err(|_| ConsoleError::new("MAIL_PORT 必须是有效的端口号"))?;
        let settings = serde_json::json!({
            "scheme": optional("MAIL_SCHEME"),
            "url": optional("MAIL_URL"),
            "host": value(env, "MAIL_HOST", "127.0.0.1"),
            "port": port,
            "username": optional("MAIL_USERNAME"),
            "password": optional("MAIL_PASSWORD"),
            "timeout": 10,
            "local_domain": optional("MAIL_EHLO_DOMAIN"),
        });
        tokio::time::timeout(
            std::time::Duration::from_secs(15),
            crate::mail::transport::SmtpTransport::verify(settings),
        )
        .await
        .map_err(|source| InstallPreflightError::into_console("SMTP 连接预检超时", source))?
        .map_err(|source| {
            InstallPreflightError::into_console(
                "SMTP 连接预检失败，请检查 MAIL_HOST、MAIL_PORT、MAIL_SCHEME 和凭据。未发送测试邮件",
                source,
            )
        })?;
    }
    if uses_redis(env) {
        #[cfg(feature = "redis")]
        verify_redis(env, full).await?;
        #[cfg(not(feature = "redis"))]
        {
            // 仅在选择 Redis 时编译预检入口。连接参数经标准输入交给子进程，不写配置或命令行。
            use tokio::io::AsyncWriteExt;
            let values: BTreeMap<_, _> = env
                .iter()
                .filter(|(k, _)| {
                    k.starts_with("REDIS_")
                        || matches!(
                            k.as_str(),
                            "CACHE_STORE"
                                | "SESSION_DRIVER"
                                | "QUEUE_CONNECTION"
                                | "SESSION_CONNECTION"
                        )
                })
                .collect();
            let mut command = tokio::process::Command::new(
                std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()),
            );
            command
                .current_dir(root)
                .args(["run", "--locked", "--quiet", "--features", "redis"]);
            #[cfg(windows)]
            command
                .arg("--target-dir")
                .arg(super::install_routes_command::windows_rebuild_target(root)?);
            let mut child = command
                .args([
                    "--",
                    "artisan",
                    "install:verify",
                    "redis",
                    if full { "full" } else { "ping" },
                ])
                .stdin(std::process::Stdio::piped())
                .kill_on_drop(true)
                .spawn()
                .map_err(|_| ConsoleError::new("无法启动 Redis 预检"))?;
            let mut input = child
                .stdin
                .take()
                .ok_or_else(|| ConsoleError::new("无法打开 Redis 预检输入"))?;
            input
                .write_all(
                    &serde_json::to_vec(&values)
                        .map_err(|_| ConsoleError::new("无法编码 Redis 预检配置"))?,
                )
                .await
                .map_err(|_| ConsoleError::new("无法传递 Redis 预检配置"))?;
            drop(input);
            if !child.wait().await.is_ok_and(|status| status.success()) {
                return Err(ConsoleError::new(
                    "Redis 连接预检失败，请检查 REDIS_* 配置后重试",
                ));
            }
        }
    }
    Ok(database)
}

#[derive(Debug)]
struct InstallPreflightError {
    message: &'static str,
    source: Box<dyn std::error::Error + Send + Sync>,
}

impl InstallPreflightError {
    fn into_console(
        message: &'static str,
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> ConsoleError {
        ConsoleError::from_source(Self {
            message,
            source: Box::new(source),
        })
    }
}

impl std::fmt::Display for InstallPreflightError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.message)
    }
}

impl std::error::Error for InstallPreflightError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.source.as_ref())
    }
}

#[cfg(feature = "redis")]
pub(super) async fn verify_redis(
    env: &BTreeMap<String, String>,
    full: bool,
) -> Result<(), ConsoleError> {
    let port = value(env, "REDIS_PORT", "6379")
        .parse::<u16>()
        .map_err(|_| ConsoleError::new("REDIS_PORT 必须是有效的端口号"))?;
    let db = value(env, "REDIS_DB", "0")
        .parse::<i64>()
        .map_err(|_| ConsoleError::new("REDIS_DB 必须是有效的数据库编号"))?;
    let cache_db = value(env, "REDIS_CACHE_DB", value(env, "REDIS_DB", "0"))
        .parse::<i64>()
        .map_err(|_| ConsoleError::new("REDIS_CACHE_DB 必须是有效的缓存数据库编号"))?;
    let optional = |name: &str| {
        env.get(name)
            .filter(|s| !matches!(s.to_ascii_lowercase().as_str(), "null" | "(null)"))
            .map(|s| serde_json::json!(s))
            .unwrap_or_default()
    };
    let mut default = serde_json::json!({"host":value(env,"REDIS_HOST","127.0.0.1"),"port":port,"database":db,"url":optional("REDIS_URL"),"username":optional("REDIS_USERNAME"),"password":optional("REDIS_PASSWORD")});
    let mut cache = default.clone();
    cache["database"] = serde_json::json!(cache_db);
    let repository = crate::config::Repository::new(BTreeMap::from([(
        "database".to_owned(),
        serde_json::json!({"redis":{"options":{"prefix":value(env,"REDIS_PREFIX", "")},"default":default.take(),"cache":cache}}),
    )]));
    let manager = crate::redis::RedisManager::from_repository(std::sync::Arc::new(repository));
    let mut names = Vec::new();
    if value(env, "CACHE_STORE", "") == "redis" {
        names.push(value(env, "REDIS_CACHE_CONNECTION", "cache"));
        names.push(value(env, "REDIS_CACHE_LOCK_CONNECTION", "default"));
    }
    if value(env, "QUEUE_CONNECTION", "") == "redis" {
        names.push(value(env, "REDIS_QUEUE_CONNECTION", "default"));
    }
    if uses_redis_sessions(env) {
        let name = value(env, "SESSION_CONNECTION", "default");
        names.push(
            if matches!(name.to_ascii_lowercase().as_str(), "null" | "(null)") {
                "default"
            } else {
                name
            },
        );
    }
    for name in names {
        let connection = manager.raw_connection(Some(name)).map_err(|source| {
            InstallPreflightError::into_console(
                "Redis 连接配置无效，请检查连接名称和 REDIS_* 配置",
                source,
            )
        })?;
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            connection.command("PING", &[]).await?;
            if full {
                full::probe_redis(&connection).await?;
            }
            Ok::<(), crate::redis::RedisError>(())
        })
        .await
        .map_err(|source| InstallPreflightError::into_console("Redis 连接预检超时", source))?
        .map_err(|source| {
            InstallPreflightError::into_console(
                "Redis 连接预检失败，请检查 REDIS_* 配置后重试",
                source,
            )
        })?;
    }
    Ok(())
}
fn run(
    executable: &Path,
    root: &Path,
    args: &[&str],
    environment: Option<&str>,
) -> Result<(), ConsoleError> {
    let mut command = Process::new(executable);
    command.current_dir(root).arg("artisan").args(args);
    if let Some(environment) = environment {
        command.args(["--env", environment]);
    }
    let status = command
        .status()
        .map_err(|e| ConsoleError::new(format!("Could not start {}: {e}", args[0])))?;
    if !status.success() {
        return Err(ConsoleError::new(format!(
            "{} failed ({status}); correct the issue and retry initialization. Completed files were preserved.",
            args[0]
        )));
    }
    Ok(())
}

struct ResourcesCommand(CommandDefinition);
impl Command for ResourcesCommand {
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
            let selection = input
                .matches()
                .get_one::<String>("extensions")
                .map(String::as_str);
            let extensions = if selection == Some("full") {
                Extensions::complete()?
            } else {
                Extensions::parse(selection)?
            };
            let installation = super::installation::SourceInstallation::new(app)?;
            install_resources(
                &installation,
                &extensions,
                input.matches().get_flag("force"),
                output,
            )
            .await?;
            Ok(0)
        })
    }
}
async fn install_resources(
    installation: &super::installation::SourceInstallation<'_>,
    extensions: &Extensions,
    force: bool,
    output: &mut Output,
) -> Result<(), ConsoleError> {
    let registry = installation
        .application()
        .make::<super::installation::ExtensionInstallers>()
        .await
        .map_err(ConsoleError::from_source)?;
    // 发布文件前先确认所有扩展安装器均已注册。
    let services = extensions
        .services()
        .into_iter()
        .map(|name| {
            registry.get(name).ok_or_else(|| {
                ConsoleError::new(format!(
                    "扩展 {name} 的安装器未注册。请启用对应的 Cargo feature 和包发现后重试"
                ))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    for service in services {
        service(
            installation,
            super::installation::InstallationOptions {
                force,
                extensions: &extensions.names,
            },
            output,
        )
        .await?;
    }
    Ok(())
}
