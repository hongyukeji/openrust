use super::super::source_edit;
use super::*;
use clap::{Arg, ArgAction, Command as Syntax};

pub(super) fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
    for (command, operation, verb) in [
        ("module:install", Operation::Install, "启用"),
        ("module:enable", Operation::Install, "启用"),
        ("module:disable", Operation::Uninstall, "停用"),
    ] {
        let mut syntax = Syntax::new(command)
            .about(format!("{verb}本地模块"))
            .arg(Arg::new("name").required(true))
            .arg(
                Arg::new("dry-run")
                    .long("dry-run")
                    .action(ArgAction::SetTrue),
            );
        if operation == Operation::Uninstall {
            syntax = quiescence::arguments(syntax);
        }
        artisan.add_command(Box::new(Manage {
            definition: CommandDefinition::new(syntax),
            feature: "",
            operation,
            verb,
        }))?;
    }
    for (command, about) in [
        ("module:list", "查看本地模块"),
        ("make:module", "生成可选管理模块"),
        ("module:migrate", "运行模块迁移"),
        ("module:seed", "运行模块填充器"),
    ] {
        let mut syntax = Syntax::new(command).about(about);
        if command != "module:list" {
            syntax = syntax.arg(Arg::new("name").required(true));
        }
        if matches!(command, "module:migrate" | "module:seed") {
            syntax = syntax.arg(Arg::new("force").long("force").action(ArgAction::SetTrue));
        }
        artisan.add_command(Box::new(Module(CommandDefinition::new(syntax), command)))?;
    }
    Ok(())
}
struct Module(CommandDefinition, &'static str);
impl Command for Module {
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
            let root = app.base_path();
            let compiled = app.package_manifest().application_features();
            if self.1 == "module:list" {
                let manifest = parse_manifest(&source_edit::read(&root.join("Cargo.toml"))?)?;
                let selected = default_features(&manifest)?;
                if let Some(deps) = manifest.get("dependencies").and_then(Item::as_table_like) {
                    for name in deps
                        .iter()
                        .filter_map(|(key, _)| key.strip_prefix("module-"))
                    {
                        source_edit::module_source(root, name)?;
                        output.info(&format!(
                            "{name}: 默认启用={} 已编译={}\n",
                            selected.contains(name),
                            compiled.contains(&name)
                        ));
                    }
                }
                return Ok(0);
            }
            let name =
                source_edit::module_name(input.matches().get_one::<String>("name").unwrap())?;
            if self.1 == "make:module" {
                create(root, &name)?;
                output.info(&format!("已创建 modules/{name}。运行 cargo tree --features {name} 更新锁文件，再运行 module:enable {name}。"));
                return Ok(0);
            }
            if !compiled.contains(&name.as_str()) {
                return Err(ConsoleError::new("请先启用模块并重新编译"));
            }
            let (command, option) = if self.1 == "module:migrate" {
                (
                    "migrate",
                    format!("--path=modules/{name}/database/migrations"),
                )
            } else {
                ("db:seed", format!("--module={name}"))
            };
            if !app
                .package_manifest()
                .packages()
                .iter()
                .any(|p| p.name == format!("module-{name}"))
            {
                return Err(ConsoleError::new("未发现已启用的模块"));
            }
            let mut args = vec![std::ffi::OsString::from(option)];
            if input.matches().get_flag("force") {
                args.push("--force".into());
            }
            crate::support::facades::Artisan::call_exact(command, &args, output).await
        })
    }
}

fn create(root: &Path, name: &str) -> Result<(), ConsoleError> {
    let _lock = source_edit::lock_manifest(root)?;
    let file = root.join("Cargo.toml");
    let old = source_edit::read(&file)?;
    let mut manifest = parse_manifest(&old)?;
    let package = format!("module-{name}");
    let modules = root.join("modules");
    let dir = modules.join(name);
    if name == "default"
        || modules.is_symlink()
        || manifest
            .get("features")
            .is_none_or(|f| f.get(name).is_some() || f.get("admin-api").is_none())
        || manifest
            .get("dependencies")
            .is_none_or(|d| d.get(&package).is_some())
    {
        return Err(ConsoleError::new("请检查模块目录、宿主依赖和特性冲突"));
    }
    let mut dep = toml_edit::InlineTable::new();
    dep.insert("path", format!("modules/{name}").into());
    dep.insert("optional", true.into());
    manifest["dependencies"][&package] = toml_edit::value(dep);
    let mut feature = Array::new();
    feature.push("admin-api");
    feature.push(format!("dep:{package}"));
    manifest["features"][name] = toml_edit::value(feature);
    fs::create_dir_all(&modules).map_err(ConsoleError::from_source)?;
    let temp = tempfile::tempdir_in(&modules).map_err(ConsoleError::from_source)?;
    for path in ["src/providers", "database/migrations"] {
        fs::create_dir_all(temp.path().join(path)).map_err(ConsoleError::from_source)?;
    }
    for (path, template) in [
        (
            "src/providers/mod.rs",
            include_str!("module_provider.rs.stub"),
        ),
        ("build.rs", include_str!("module_build.rs.stub")),
        // 空模块也要随 Git 保留迁移目录，编译期发现会读取它。
        ("database/migrations/.gitkeep", ""),
    ] {
        fs::write(temp.path().join(path), template.replace("{{name}}", name))
            .map_err(ConsoleError::from_source)?;
    }
    fs::write(
        temp.path().join("Cargo.toml"),
        include_str!("module.toml.stub").replace("{{package}}", &package),
    )
    .map_err(ConsoleError::from_source)?;
    fs::write(
        temp.path().join("src/lib.rs"),
        include_str!("module.rs.stub"),
    )
    .map_err(ConsoleError::from_source)?;
    if dir.try_exists().map_err(ConsoleError::from_source)? || dir.is_symlink() {
        return Err(ConsoleError::new("模块目录已存在"));
    }
    fs::rename(temp.path(), &dir).map_err(ConsoleError::from_source)?;
    if let Err(error) = source_edit::replace(&file, &old, &manifest.to_string()) {
        let _ = fs::rename(dir, temp.path());
        return Err(error);
    }
    Ok(())
}
