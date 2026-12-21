use std::{collections::BTreeSet, fs, path::Path, process::Stdio};

use toml_edit::{Array, DocumentMut, Item};

use crate::{
    console::{
        Application as Artisan, ArtisanCommand as Command, CommandDefinition, ConsoleError,
        ConsoleFuture, Input, Output,
    },
    contracts::foundation::Application as _,
    foundation::Application,
};

pub(super) const PACKAGES: &[&str] = &[
    "activitylog",
    "admin",
    "sms",
    "search",
    "redis",
    "s3",
    "sqs",
    "sesv2",
    "ses",
    "dynamodb",
    "image",
    "avif",
    "bedrock",
    "ai",
    "ai-gateway",
    "cashier",
    "chat",
    "content-moderation",
    "evm-wallet-vanity",
    "horizon",
    "localization-database",
    "minijinja",
    "new-relic",
    "opentelemetry",
    "pail",
    "pay",
    "pennant",
    "pulse",
    "scout",
    "settings",
    "telescope",
    "tinker",
    "translate",
    "web3",
];

mod modules;
mod quiescence;

// 业务模块可独立安装，不属于整套官方扩展预设。
const MODULES: [&str; 3] = ["blog", "cms", "forum"];

pub(super) fn features() -> impl Iterator<Item = &'static str> {
    [
        "admin-api",
        "sanctum",
        "grpc",
        "inertia",
        "reverb",
        "passport",
        "fortify",
        "socialite",
        "oidc",
        "webhook-client",
        "webhook-server",
    ]
    .into_iter()
    .chain(PACKAGES.iter().copied())
}

pub(super) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    modules::register(artisan)?;
    artisan.add_command(Box::new(List(CommandDefinition::new(
        clap::Command::new("install:list").about("查看官方扩展的安装与编译状态"),
    ))))?;
    for feature in features().chain(MODULES) {
        for (operation, namespace, verb) in [
            (Operation::Install, "install", "启用"),
            (Operation::Uninstall, "uninstall", "停用"),
        ] {
            let mut syntax = clap::Command::new(format!("{namespace}:{feature}"))
                .about(format!("在现有应用中{verb} {feature}"))
                .arg(
                    clap::Arg::new("dry-run")
                        .long("dry-run")
                        .action(clap::ArgAction::SetTrue)
                        .help("只读查看计划"),
                );
            if operation == Operation::Uninstall {
                syntax = quiescence::arguments(syntax);
            }
            if feature == "admin" {
                syntax = syntax.arg(
                    clap::Arg::new("api-only")
                        .long("api-only")
                        .action(clap::ArgAction::SetTrue)
                        .help("保留相同的框架能力和管理 API，不包含后台界面"),
                );
            }
            if operation == Operation::Install && feature == "grpc" {
                super::install_routes_command::register_grpc(artisan, syntax)?;
                continue;
            }
            artisan.add_command(Box::new(Manage {
                definition: CommandDefinition::new(syntax),
                feature,
                operation,
                verb,
            }))?;
        }
    }
    Ok(())
}

/// 安装清单与当前进程是两个独立状态。只公开登记的功能名，不返回清单源码。
pub struct ExtensionStatus {
    pub name: &'static str,
    pub module: bool,
    pub compiled: bool,
    pub selected: Option<bool>,
    pub requires: Vec<&'static str>,
}

/// 供安装命令和管理面板共用。独立二进制可在没有源码时只查询编译结果。
pub fn extension_statuses(
    packages: crate::foundation::PackageManifest,
    source: Option<&str>,
) -> Result<Vec<ExtensionStatus>, ConsoleError> {
    let manifest = source.map(parse_manifest).transpose()?;
    let selected = manifest.as_ref().map(default_features).transpose()?;
    let compiled = packages.application_features();
    let mut names = features().chain(MODULES).collect::<Vec<_>>();
    names.sort_unstable();
    names
        .iter()
        .map(|&name| {
            let mut requires = vec![];
            if let Some(manifest) = manifest.as_ref() {
                let closure = feature_closure(manifest, name)?;
                requires.extend(
                    names
                        .iter()
                        .copied()
                        .filter(|&other| other != name && closure.contains(other)),
                );
            }
            Ok(ExtensionStatus {
                name,
                module: MODULES.contains(&name),
                compiled: compiled.contains(&name),
                selected: selected.as_ref().map(|s| s.contains(name)),
                requires,
            })
        })
        .collect()
}

struct List(CommandDefinition);

impl Command for List {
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
            let source = super::source_edit::read(&app.base_path().join("Cargo.toml"))?;
            for entry in extension_statuses(app.package_manifest(), Some(&source))? {
                let name = entry.name;
                let selected = entry
                    .selected
                    .ok_or_else(|| ConsoleError::new("无法确认默认特性"))?;
                let status = match (selected, entry.compiled) {
                    (false, false) => "未启用",
                    (true, true) => "已启用，当前二进制已编译",
                    (true, false) => "已启用，待重编译",
                    (false, true) => "未在默认特性启用，当前二进制仍包含",
                };
                output.info(&format!("{name}: {status}\n"));
            }
            Ok(0)
        })
    }
}

fn default_features(manifest: &DocumentMut) -> Result<BTreeSet<&str>, ConsoleError> {
    feature_closure(manifest, "default")
}

pub(super) fn feature_closure<'a>(
    manifest: &'a DocumentMut,
    start: &'a str,
) -> Result<BTreeSet<&'a str>, ConsoleError> {
    let Some(features) = manifest.get("features").and_then(Item::as_table_like) else {
        return Ok(BTreeSet::new());
    };
    let mut pending = vec![start];
    let mut seen = BTreeSet::new();
    while let Some(feature) = pending.pop() {
        if !seen.insert(feature) {
            continue;
        }
        if let Some(definition) = features.get(feature) {
            let definition: &Array = definition.as_array().ok_or_else(|| {
                ConsoleError::new(format!("Cargo.toml 的 features.{feature} 必须是数组"))
            })?;
            pending.extend(
                definition
                    .iter()
                    .filter_map(toml_edit::Value::as_str)
                    .filter(|entry| !entry.contains('/') && !entry.starts_with("dep:")),
            );
        }
    }
    Ok(seen)
}

fn parse_manifest(source: &str) -> Result<DocumentMut, ConsoleError> {
    source
        .parse::<DocumentMut>()
        .map_err(|error| ConsoleError::new(format!("无法解析 Cargo.toml：{error}")))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
    Install,
    Uninstall,
}

struct Manage {
    definition: CommandDefinition,
    feature: &'static str,
    operation: Operation,
    verb: &'static str,
}

impl Command for Manage {
    fn definition(&self) -> &CommandDefinition {
        &self.definition
    }

    fn handle<'a>(
        &'a self,
        app: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let dry_run = input.matches().get_flag("dry-run");
            let name;
            let feature = if self.feature.is_empty() {
                name = super::source_edit::module_name(
                    input.matches().get_one::<String>("name").unwrap(),
                )?;
                super::source_edit::module_source(app.base_path(), &name)?;
                name.as_str()
            } else if self.feature == "admin" && input.matches().get_flag("api-only") {
                "admin-api"
            } else {
                self.feature
            };
            let root = app.base_path();
            let path = root.join("Cargo.toml");
            let _lock = (!dry_run)
                .then(|| super::source_edit::lock_manifest(root))
                .transpose()?;
            let source = super::source_edit::read(&path)?;
            if feature == "admin-api"
                && self.operation == Operation::Install
                && default_features(&parse_manifest(&source)?)?.contains("admin")
            {
                return Err(ConsoleError::new(
                    "完整后台已启用，请先停用 admin，再安装纯 API 模式",
                ));
            }
            let change = match self.operation {
                Operation::Install => {
                    super::install_routes_command::enable_feature(&source, feature)
                }
                Operation::Uninstall => disable_feature(&source, feature),
            }?;
            let Some(updated) = change else {
                output.info(&format!("清单已{} {}。\n", self.verb, feature));
                self.admin_next_steps(feature, output);
                return Ok(0);
            };
            if self.operation == Operation::Uninstall {
                quiescence::check_selected_driver(app, feature)?;
            }
            if dry_run {
                self.report_plan(&source, &updated, feature, output)?;
            } else {
                // 应用作业也可能间接调用渲染或编解码等扩展。
                let inspect = self.operation == Operation::Uninstall;
                if inspect {
                    quiescence::check(app, input).await?;
                }
                check_candidate(
                    root,
                    &updated,
                    (self.operation == Operation::Uninstall).then_some(feature),
                )
                .await?;
                if inspect {
                    quiescence::check(app, input).await?;
                }
                super::source_edit::replace(&path, &source, &updated)?;
                output.info(&format!(
                    "已在清单{} {}。重新编译并按需调整配置，然后重启应用和常驻 Worker。\n",
                    self.verb, feature
                ));
                self.admin_next_steps(feature, output);
            }
            Ok(0)
        })
    }
}

impl Manage {
    fn admin_next_steps(&self, feature: &str, output: &mut Output) {
        if self.operation == Operation::Install && matches!(feature, "admin" | "admin-api") {
            output.info("后台和资源框架位于 vendor/openrust-admin。依次运行 cargo build --locked、./artisan migrate、./artisan admin:user --create（已有用户请改用 ./artisan admin:user 用户编号）。\n");
            output.info("业务开发：./artisan make:module Catalog。外部服务按需配置连接和凭据。\n");
        }
    }

    fn report_plan(
        &self,
        source: &str,
        updated: &str,
        feature: &str,
        output: &mut Output,
    ) -> Result<(), ConsoleError> {
        let old = parse_manifest(source)?;
        let next = parse_manifest(updated)?;
        let active = default_features(&old)?;
        let planned = default_features(&next)?;
        let changed = match self.operation {
            Operation::Install => planned.difference(&active),
            Operation::Uninstall => active.difference(&planned),
        }
        .copied()
        .filter(|name| *name != "default")
        .collect::<Vec<_>>();
        if changed.is_empty() {
            output.info(&format!("将显式{} {}。\n", self.verb, feature));
        } else {
            output.info(&format!("将{} {}。\n", self.verb, changed.join("、")));
        }
        Ok(())
    }
}

fn disable_feature(source: &str, feature: &str) -> Result<Option<String>, ConsoleError> {
    let mut manifest = parse_manifest(source)?;
    // 同一特性还可能由应用预设或另一个扩展传递启用。
    default_features(&manifest)?;
    let removed = manifest
        .get_mut("features")
        .and_then(|features| features.get_mut("default"))
        .and_then(Item::as_array_mut)
        .is_some_and(|defaults| {
            let previous = defaults.len();
            defaults.retain(|entry| entry.as_str() != Some(feature));
            defaults.len() != previous
        });
    if let Some(chain) = dependency_path(&manifest, feature) {
        return Err(ConsoleError::new(format!(
            "{} 仍由 {} 启用，请先调整依赖方",
            feature,
            chain.join(" → ")
        )));
    }
    Ok(removed.then(|| {
        let updated = manifest.to_string();
        if source.contains("\r\n") {
            updated.replace("\r\n", "\n").replace('\n', "\r\n")
        } else {
            updated
        }
    }))
}

fn dependency_path<'a>(manifest: &'a DocumentMut, target: &str) -> Option<Vec<&'a str>> {
    let features = manifest.get("features")?.as_table_like()?;
    let mut pending = vec![vec!["default"]];
    let mut seen = BTreeSet::new();
    while let Some(path) = pending.pop() {
        let name = *path.last()?;
        if name == target {
            return Some(path);
        }
        if seen.insert(name)
            && let Some(entries) = features.get(name).and_then(Item::as_array)
        {
            for child in entries.iter().filter_map(toml_edit::Value::as_str) {
                if features.contains_key(child) {
                    let mut next = path.clone();
                    next.push(child);
                    pending.push(next);
                }
            }
        }
    }
    None
}

async fn check_candidate(
    root: &Path,
    manifest: &str,
    disabled: Option<&str>,
) -> Result<(), ConsoleError> {
    compile_candidate(root, manifest, disabled, |_| Ok(())).await
}

pub(super) async fn compile_candidate(
    root: &Path,
    manifest: &str,
    disabled: Option<&str>,
    prepare: impl FnOnce(&Path) -> Result<(), ConsoleError> + Send + 'static,
) -> Result<(), ConsoleError> {
    let manifest_doc = parse_manifest(manifest)?;
    let app_package = manifest_doc
        .get("package")
        .and_then(|package| package.get("name"))
        .and_then(Item::as_str)
        .ok_or_else(|| ConsoleError::new("Cargo.toml 缺少当前应用的 package.name"))?;
    let root = root.to_owned();
    let manifest = manifest.to_owned();
    let (candidate, temporary) = tokio::task::spawn_blocking(move || {
        let staging_error = |error| ConsoleError::new(format!("无法创建隔离源码：{error}"));
        let temporary = root.join("target/tmp");
        fs::create_dir_all(&temporary).map_err(staging_error)?;
        let candidate = match tempfile::Builder::new()
            .prefix("extension-preflight-source")
            .rand_bytes(0)
            .tempdir_in(&temporary)
        {
            Ok(candidate) => candidate,
            // 非正常退出后换用新的隔离目录，不覆盖旧进程可能仍在读取的文件。
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                tempfile::Builder::new()
                    .prefix("extension-preflight-retry-")
                    .tempdir_in(&temporary)
                    .map_err(staging_error)?
            }
            Err(error) => return Err(staging_error(error)),
        };
        copy_sources(&root, candidate.path(), true).map_err(staging_error)?;
        fs::write(candidate.path().join("Cargo.toml"), manifest).map_err(staging_error)?;
        prepare(candidate.path())?;
        Ok::<_, ConsoleError>((candidate, temporary))
    })
    .await
    .map_err(|error| ConsoleError::new(format!("无法创建隔离源码：{error}")))??;

    let target = temporary.join("extension-preflight-target");
    let scratch = candidate.path().join("target/tmp");
    tokio::fs::create_dir_all(&scratch)
        .await
        .map_err(|error| ConsoleError::new(format!("无法创建编译临时目录：{error}")))?;
    let cargo = || {
        let mut command = tokio::process::Command::new(
            std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()),
        );
        command
            .current_dir(candidate.path())
            .env("TMPDIR", &scratch)
            .env("TEMP", &scratch)
            .env("TMP", &scratch)
            .env("CARGO_TARGET_DIR", &target)
            .env("CARGO_BUILD_BUILD_DIR", &target)
            .env_remove("APP_BASE_PATH")
            .stdin(Stdio::null())
            .kill_on_drop(true);
        command
    };
    if let Some(feature) = disabled {
        // Cargo 也能从依赖表或其他包的转发特性启用同一个实现。
        let tree = cargo()
            .args([
                "tree", "--locked", "-e", "normal", "--prefix", "depth", "--format", "|{p}|{f}",
            ])
            .args(["--package", app_package])
            .env("CARGO_TERM_COLOR", "never")
            .output()
            .await
            .map_err(|error| ConsoleError::new(format!("无法核对隔离应用的依赖树：{error}")))?;
        if !tree.status.success() {
            return Err(ConsoleError::new(format!(
                "无法解析停用后的依赖：{}",
                String::from_utf8_lossy(&tree.stderr).trim()
            )));
        }
        check_resolved_dependencies(
            &manifest_doc,
            feature,
            &String::from_utf8_lossy(&tree.stdout),
        )?;
    }
    // 开发依赖可能给普通依赖追加特性，先独立核对生产目标。
    for targets in [None, Some("--all-targets")] {
        let status = cargo()
            .args(["check", "--locked", "--package", app_package])
            .args(targets)
            .status()
            .await
            .map_err(|error| ConsoleError::new(format!("无法运行隔离编译：{error}")))?;
        if !status.success() {
            return Err(ConsoleError::new(format!(
                "隔离编译失败（{status}）。请根据以上诊断处理依赖或业务引用后重试"
            )));
        }
    }
    Ok(())
}

fn check_resolved_dependencies(
    manifest: &DocumentMut,
    feature: &str,
    tree: &str,
) -> Result<(), ConsoleError> {
    let definitions = manifest
        .get("features")
        .and_then(|features| features.get(feature))
        .and_then(Item::as_array)
        .ok_or_else(|| ConsoleError::new(format!("Cargo.toml 的 features.{feature} 必须是数组")))?;
    let implementations = definitions
        .iter()
        .filter_map(toml_edit::Value::as_str)
        .filter_map(|entry| {
            if let Some(dependency) = entry.strip_prefix("dep:") {
                Some((dependency, None))
            } else {
                entry.split_once('/').and_then(|(dependency, enabled)| {
                    (!dependency.ends_with('?')).then_some((dependency, Some(enabled)))
                })
            }
        })
        .map(|(alias, enabled)| {
            let package = manifest
                .get("dependencies")
                .and_then(|dependencies| dependencies.get(alias))
                .and_then(|dependency| dependency.get("package"))
                .and_then(Item::as_str)
                .unwrap_or(alias);
            (package, enabled)
        })
        .collect::<Vec<_>>();
    let mut path = Vec::new();
    let mut root = false;
    let main_package = manifest
        .get("package")
        .and_then(|package| package.get("name"))
        .and_then(Item::as_str);
    let invalid_tree = || ConsoleError::new("无法确认停用候选应用的 Cargo 正常依赖树");
    for line in tree.lines().filter(|line| !line.trim().is_empty()) {
        let (depth, record) = line.split_once('|').ok_or_else(invalid_tree)?;
        let (entry, active) = record.rsplit_once('|').ok_or_else(invalid_tree)?;
        let depth = depth.parse::<usize>().map_err(|_| invalid_tree())?;
        let package = entry.split_whitespace().next().ok_or_else(invalid_tree)?;
        if depth == 0 {
            root |= main_package == Some(package);
        } else if depth > path.len() {
            return Err(invalid_tree());
        }
        let active = active.strip_suffix(" (*)").unwrap_or(active);
        path.truncate(depth);
        path.push(package);
        if implementations.iter().any(|(name, enabled)| {
            *name == package
                && enabled
                    .is_none_or(|enabled| active.split(',').any(|actual| actual.trim() == enabled))
        }) {
            return Err(ConsoleError::new(format!(
                "{feature} 仍由 Cargo 依赖链 {} 启用，请先调整依赖方",
                path.join(" → ")
            )));
        }
    }
    if root { Ok(()) } else { Err(invalid_tree()) }
}

fn copy_sources(from: &Path, to: &Path, root: bool) -> std::io::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if matches!(
            name.as_ref(),
            ".git" | "node_modules" | "target" | ".DS_Store"
        ) || (root && (matches!(name.as_ref(), "tmp" | "storage") || name.starts_with(".env")))
        {
            continue;
        }
        let kind = entry.file_type()?;
        let destination = to.join(entry.file_name());
        if kind.is_dir() {
            fs::create_dir(&destination)?;
            copy_sources(&entry.path(), &destination, false)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), destination)?;
        } else if kind.is_symlink() {
            return Err(std::io::Error::other(format!(
                "隔离编译无法确定源码链接的归属：{}",
                entry.path().display()
            )));
        }
    }
    Ok(())
}
