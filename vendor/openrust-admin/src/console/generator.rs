use openrust::{
    console::{
        ArtisanCommand, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output,
        generator_command::{snake_case, source_name_parts, write_generated},
    },
    contracts::foundation::Application as _,
    database::schema::Column,
    foundation::{
        Application,
        console::source_edit::{self, declare_module, file_error},
    },
    support::facades::{Artisan, Schema},
};
use serde_json::Value;
use std::{fs, path::Path};

struct Make(CommandDefinition);

struct Component {
    definition: CommandDefinition,
    directory: &'static str,
    suffix: &'static str,
    template: &'static str,
}

fn options(command: clap::Command) -> clap::Command {
    command
        .arg(
            clap::Arg::new("module")
                .long("module")
                .help("生成到指定业务模块"),
        )
        .arg(
            clap::Arg::new("dry-run")
                .long("dry-run")
                .action(clap::ArgAction::SetTrue)
                .help("预览源码、模块登记与冲突，不写入文件"),
        )
}

pub fn commands() -> Result<(), ConsoleError> {
    let syntax = clap::Command::new("make:admin-resource")
        .about("根据已编译的模型创建管理资源")
        .arg(clap::Arg::new("model").required(true))
        .arg(
            clap::Arg::new("json")
                .long("json")
                .action(clap::ArgAction::SetTrue)
                .requires("dry-run")
                .help("以 JSON 返回预览和首处差异，不输出宿主原文件"),
        )
        .arg(
            clap::Arg::new("exclude")
                .long("exclude")
                .action(clap::ArgAction::Append)
                .value_delimiter(',')
                .requires("generate")
                .help("从生成结果排除指定列，可用逗号分隔；保留主键"),
        )
        .arg(
            clap::Arg::new("search")
                .long("search")
                .action(clap::ArgAction::Append)
                .value_delimiter(',')
                .requires("generate")
                .conflicts_with("no-search")
                .help("指定可搜索文本列，可用逗号分隔。默认使用已生成的 title 和 name"),
        )
        .arg(
            clap::Arg::new("no-search")
                .long("no-search")
                .action(clap::ArgAction::SetTrue)
                .requires("generate")
                .help("不生成搜索列"),
        )
        .arg(
            clap::Arg::new("global")
                .long("global")
                .action(clap::ArgAction::SetTrue)
                .help("明确允许有相应操作权限的用户访问全表，默认拒绝直至实现 scope"),
        )
        .arg(
            clap::Arg::new("generate")
                .long("generate")
                .action(clap::ArgAction::SetTrue)
                .help("结合实际数据库列生成字段和表单规则"),
        );
    Artisan::add(Box::new(Make(CommandDefinition::new(options(syntax)))))?;
    for (command, about, directory, suffix, template) in [
        (
            "make:admin-page",
            "创建管理页面",
            "pages",
            "Page",
            include_str!("page.stub"),
        ),
        (
            "make:admin-widget",
            "创建工作台区块",
            "widgets",
            "Widget",
            include_str!("page.stub"),
        ),
        (
            "make:admin-action",
            "创建待绑定的资源动作",
            "actions",
            "Action",
            include_str!("action.stub"),
        ),
    ] {
        let syntax = options(
            clap::Command::new(command).about(about).arg(
                clap::Arg::new("name")
                    .required(true)
                    .help("顶层 PascalCase 名称"),
            ),
        );
        Artisan::add(Box::new(Component {
            definition: CommandDefinition::new(syntax),
            directory,
            suffix,
            template,
        }))?;
    }
    Ok(())
}

impl ArtisanCommand for Component {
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
            let raw = input.matches().get_one::<String>("name").expect("必填名称");
            let name = raw.strip_suffix(self.suffix).unwrap_or(raw);
            let mut parts = source_name_parts(name, "请使用 PascalCase 名称")?;
            if parts.next() != Some(name) || parts.next().is_some() {
                return Err(ConsoleError::new("请提供单个顶层名称"));
            }
            let class = format!("{name}{}", self.suffix);
            let module = snake_case(&class);
            let key = snake_case(name);
            if self.directory == "actions" && crate::resources::reserved_action(&key) {
                return Err(ConsoleError::new("请更换名称，不能使用资源内置动作名"));
            }
            let slug = module.replace('_', "-");
            if slug.len() > 100 || !crate::resources::valid_path(&slug) {
                return Err(ConsoleError::new(
                    "请检查后台组件名称，生成路径不能超过 100 个字符",
                ));
            }
            let order = if self.directory == "widgets" {
                "    const DASHBOARD_ORDER: Option<u16> = Some(100);\n"
            } else {
                ""
            };
            let source = self
                .template
                .replace("{{order}}", order)
                .replace("{{class}}", &class)
                .replace("{{name}}", name)
                .replace("{{path}}", &slug)
                .replace("{{key}}", &key);
            let preview = input.matches().get_flag("dry-run");
            let path = install(
                app.base_path(),
                input.matches().get_one::<String>("module"),
                self.directory,
                &module,
                &source,
                preview,
                output,
            )?;
            if !preview {
                let next = if self.directory == "actions" {
                    format!(
                        "请实现处理逻辑并将 actions::{module}::ACTION 加入目标 Resource::ACTIONS，重新编译后授权。"
                    )
                } else {
                    format!("请定制区块内容，重新编译后授予 admin.pages.{slug}.view 权限。")
                };
                output.info(&format!(
                    "已生成 {}。{next}",
                    path.strip_prefix(app.base_path())
                        .unwrap_or(&path)
                        .display()
                ));
            }
            Ok(0)
        })
    }
}

impl ArtisanCommand for Make {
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
            let model = input
                .matches()
                .get_one::<String>("model")
                .expect("必填模型名");
            let mut parts = source_name_parts(model, "请使用 PascalCase 模型名称")?;
            let class = parts.next().expect("已验证名称");
            if parts.next().is_some() || class != model {
                return Err(ConsoleError::new("请输入 models 下的顶层模型名称"));
            }
            let name = snake_case(class);
            let mut description = Output::default();
            let mut arguments = vec![std::ffi::OsString::from(model), "--json".into()];
            let target = input.matches().get_one::<String>("module");
            let ability = if let Some(module) = target {
                arguments.push(format!("--module={module}").into());
                format!("{}.{name}", source_edit::module_name(module)?)
            } else {
                name.clone()
            };
            if Artisan::call_exact("model:show", &arguments, &mut description).await? != 0 {
                return Err(ConsoleError::new("请先编译应用模型"));
            }
            let meta: Value = serde_json::from_str(&description.stdout)
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            let table = meta["table"].as_str().unwrap_or_default();
            if !crate::resources::valid_path(table)
                || ability == "admin"
                || ability.starts_with("admin.")
                || meta["primary_key"] != "id"
                || meta["incrementing"] != true
                || !meta["connection"].is_null()
                || !meta["deleted_at"].is_null()
                || meta["global_scopes"] != serde_json::json!([])
            {
                return Err(ConsoleError::new(
                    "请为自定义连接、主键、作用域、软删除或保留路径手写 Resource::scope",
                ));
            }
            let mut fields =
                vec!["Field::new(\"id\", \"编号\").kind(FieldType::Integer).sortable()".to_owned()];
            let mut search = Vec::new();
            let structured = input.matches().get_flag("json");
            let mut mapped = Vec::new();
            let generate = input.matches().get_flag("generate");
            let global = input.matches().get_flag("global");
            if generate || global {
                let columns = Schema::get_columns(table)
                    .await
                    .map_err(|e| ConsoleError::new(e.to_string()))?;
                // 行读写都按 id 定位。复合主键中仅有一列叫 id 不能保证只命中一行。
                let mut primary = columns.iter().filter(|c| c.primary);
                if !primary.next().is_some_and(|c| {
                    c.name == "id"
                        && c.auto_increment
                        && matches!(
                            c.type_name.to_ascii_lowercase().as_str(),
                            "integer"
                                | "int"
                                | "tinyint"
                                | "smallint"
                                | "mediumint"
                                | "bigint"
                                | "int2"
                                | "int4"
                                | "int8"
                        )
                }) || primary.next().is_some()
                {
                    return Err(ConsoleError::new(
                        "请先迁移模型表并确认唯一主键列为自增整数 id。其他主键请手写资源并核对记录定位方式",
                    ));
                }
                if generate {
                    let excluded = input
                        .matches()
                        .get_many::<String>("exclude")
                        .into_iter()
                        .flatten()
                        .map(String::as_str)
                        .collect::<std::collections::BTreeSet<_>>();
                    if excluded
                        .iter()
                        .any(|name| *name == "id" || !columns.iter().any(|c| c.name == *name))
                    {
                        return Err(ConsoleError::new(
                            "请检查 --exclude 中的列名，不能排除主键或指定不存在的列",
                        ));
                    }
                    // 关系可能用自然键或复合键，不一定以 _id 结尾。
                    let foreign_columns = Schema::get_foreign_keys(table)
                        .await
                        .map_err(|e| ConsoleError::new(e.to_string()))?
                        .into_iter()
                        .flat_map(|key| key.columns)
                        .map(|column| column.to_ascii_lowercase())
                        .collect::<std::collections::BTreeSet<_>>();
                    let mut text_columns = std::collections::BTreeSet::new();
                    for column in &columns {
                        let name = column.name.as_str();
                        if let Some((source, searchable)) = field(&meta, column, &foreign_columns) {
                            if structured {
                                mapped.push(serde_json::json!({"name":name,"searchable":searchable,"excluded":excluded.contains(name)}));
                            }
                            if excluded.contains(name) {
                                continue;
                            }
                            fields.push(source);
                            if searchable {
                                text_columns.insert(name);
                            }
                        }
                    }
                    // 只允许从最终会写入 FIELDS 的文本列生成搜索条件。
                    if let Some(names) = input.matches().get_many::<String>("search") {
                        for name in names {
                            if !text_columns.remove(name.as_str()) {
                                return Err(ConsoleError::new(
                                    "请检查 --search，仅可指定已生成的文本列，不能重复",
                                ));
                            }
                            search.push(name.as_str());
                        }
                    } else if !input.matches().get_flag("no-search") {
                        search.extend(
                            ["title", "name"]
                                .into_iter()
                                .filter(|name| text_columns.contains(name)),
                        );
                    }
                }
            }
            let scope = if global {
                format!("Ok(openrust::support::facades::Db::table({table:?})?)")
            } else {
                "Err(openrust::abort(403).into())".to_owned()
            };
            let source = include_str!("resource.stub")
                .replace("{{scope}}", &scope)
                .replace("{{class}}", class)
                .replace("{{name}}", &ability)
                .replace("{{table}}", table)
                .replace("{{search}}", &format!("{search:?}"))
                .replace("{{fields}}", &fields.join(",\n        "));
            let preview = input.matches().get_flag("dry-run");
            if structured {
                // 结构化预览只输出相对路径和生成结果，不把已存在的定制代码传给客户端。
                let root = app.base_path();
                let Plan { path, changes } =
                    plan(root, target, "resources", &format!("{name}_resource"))?;
                let (status, line) = if path.exists() {
                    match first_difference(&source_edit::read(&path)?, &source) {
                        Some(n) => ("conflict", Some(n)),
                        None => ("identical", None),
                    }
                } else {
                    ("new", None)
                };
                let relative = |p: &Path| {
                    p.strip_prefix(root)
                        .map(|v| v.to_string_lossy().replace('\\', "/"))
                        .map_err(|_| ConsoleError::new("请检查资源目录"))
                };
                let declarations = changes
                    .iter()
                    .map(|(file, _, _)| relative(file))
                    .collect::<Result<Vec<_>, _>>()?;
                let data = serde_json::json!({
                    "model":model,"table":table,"connection":"default","ability":ability,
                    "relations":meta["relations"],"fields":mapped,"search":search,
                    "source":source,"path":relative(&path)?,"declarations":declarations,
                    "status":status,"line":line
                });
                output
                    .write_raw(&data.to_string())
                    .map_err(|e| ConsoleError::new(e.to_string()))?;
                return Ok(0);
            }
            let path = install(
                app.base_path(),
                target,
                "resources",
                &format!("{name}_resource"),
                &source,
                preview,
                output,
            )?;
            if preview {
                return Ok(0);
            }
            output.info(&format!(
                "已生成 {}。请检查字段、数据范围和创建规则，重新编译后授予资源权限。",
                path.strip_prefix(app.base_path())
                    .unwrap_or(&path)
                    .display()
            ));
            Ok(0)
        })
    }
}

fn field(
    meta: &Value,
    column: &Column,
    foreign_columns: &std::collections::BTreeSet<String>,
) -> Option<(String, bool)> {
    let name = column.name.as_str();
    let key = name.to_ascii_lowercase();
    let listed = |list: &str| {
        meta[list]
            .as_array()
            .is_some_and(|values| values.iter().any(|v| v == name))
    };
    if name.is_empty()
        || name == "id"
        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || column.generation.is_some()
        || !listed("columns")
        || listed("hidden")
        || (meta["visible"].as_array().is_some_and(|v| !v.is_empty()) && !listed("visible"))
        || [
            "password",
            "passwd",
            "token",
            "secret",
            "key",
            "recovery",
            "credential",
            "salt",
            "hash",
            "two_factor",
            "otp",
        ]
        .iter()
        .any(|s| key.contains(s))
        || meta["casts"][name]
            .as_str()
            .is_some_and(|cast| !matches!(cast, "integer" | "boolean" | "string"))
    {
        return None;
    }
    let (kind, rule) = match column.type_name.to_ascii_lowercase().as_str() {
        "integer" | "int" | "int4" | "int8" | "bigint" | "smallint" => ("Integer", "integer"),
        "bool" | "boolean" => ("Boolean", "boolean"),
        "char" | "varchar" | "character varying" => ("Text", "string"),
        "text" | "longtext" | "mediumtext" => ("Textarea", "string"),
        _ => return None,
    };
    let label = column
        .comment
        .as_deref()
        .map(str::trim)
        .filter(|value| {
            !value.is_empty() && value.chars().count() <= 80 && !value.chars().any(char::is_control)
        })
        .unwrap_or(name);
    let mut field = format!("Field::new({name:?}, {label:?}).kind(FieldType::{kind})");
    if listed("fillable")
        && !listed("guarded")
        && !foreign_columns.contains(&key)
        && !key.ends_with("_id")
        && !matches!(
            key.as_str(),
            "status" | "role" | "is_admin" | "permissions" | "abilities"
        )
    {
        let presence = if column.nullable {
            "sometimes|nullable"
        } else if column.default.is_some() {
            "sometimes"
        } else {
            "required"
        };
        let mut rules = format!("{presence}|{rule}");
        if kind == "Text"
            && let Some((_, size)) = column.full_type.split_once('(')
            && let Some(size) = size.strip_suffix(')').and_then(|s| s.parse::<u32>().ok())
        {
            rules.push_str(&format!("|max:{size}"));
        }
        field.push_str(&format!(".writable({rules:?})"));
    }
    Some((field, rule == "string"))
}

struct Plan {
    path: std::path::PathBuf,
    changes: Vec<(std::path::PathBuf, Option<String>, String)>,
}

fn plan(
    root: &Path,
    target: Option<&String>,
    directory: &str,
    module: &str,
) -> Result<Plan, ConsoleError> {
    let app = match target {
        Some(name) => source_edit::module_source(root, name)?,
        None => root.join("app"),
    };
    let admin = app.join("admin");
    let folder = admin.join(directory);
    let path = folder.join(format!("{module}.rs"));
    let mut changes = Vec::new();
    for (dir, name, feature) in [
        (&app, "admin", target.is_none().then_some("admin-api")),
        (&admin, directory, None),
        (&folder, module, None),
    ] {
        let file = dir.join(if target.is_some() && dir == &app {
            "lib.rs"
        } else {
            "mod.rs"
        });
        let flat = dir.join(format!("{name}.rs"));
        if dir.is_symlink()
            || file.is_symlink()
            || flat.is_symlink()
            || (flat.exists() && flat != path)
            || (flat == path && dir.join(name).exists())
            || (dir.exists() && !dir.is_dir())
            || (file.exists() && !file.is_file())
        {
            return Err(ConsoleError::new(format!(
                "请检查 {} 下的模块冲突或符号链接",
                dir.display()
            )));
        }
        let previous = if file.exists() || dir == &app {
            Some(source_edit::read(&file)?)
        } else {
            None
        };
        let updated = declare_module(previous.as_deref().unwrap_or_default(), name, feature)?;
        if previous.as_ref() != Some(&updated) {
            changes.push((file, previous, updated));
        }
    }
    let relative = path.strip_prefix(root).unwrap_or(&path).display();
    if path.exists() && !path.is_file() {
        return Err(ConsoleError::new(format!("{relative} 不是普通文件")));
    }
    Ok(Plan { path, changes })
}

fn first_difference(existing: &str, source: &str) -> Option<usize> {
    (existing != source).then(|| {
        existing
            .split_inclusive('\n')
            .zip(source.split_inclusive('\n'))
            .take_while(|(a, b)| a == b)
            .count()
            + 1
    })
}

fn install(
    root: &Path,
    target: Option<&String>,
    directory: &str,
    module: &str,
    source: &str,
    preview: bool,
    output: &mut Output,
) -> Result<std::path::PathBuf, ConsoleError> {
    let _lock = (!preview)
        .then(|| source_edit::lock_source(root))
        .transpose()?;
    let Plan { path, mut changes } = plan(root, target, directory, module)?;
    let relative = path.strip_prefix(root).unwrap_or(&path).display();
    if preview {
        let mut report = String::new();
        for (file, previous, updated) in &changes {
            let line = updated
                .strip_prefix(previous.as_deref().unwrap_or_default())
                .unwrap_or(updated);
            report.push_str(&format!(
                "登记 {}\n+ {}\n",
                file.strip_prefix(root).unwrap_or(file).display(),
                line.trim()
            ));
        }
        if path.exists() {
            let existing = source_edit::read(&path)?;
            if let Some(line) = first_difference(&existing, source) {
                report.push_str(&format!("冲突 {relative}，第 {line} 行起有差异。保留现有文件，请手动合并下方候选源码。\n{source}"));
            } else {
                report.push_str(&format!("内容相同 {relative}\n"));
            }
        } else {
            report.push_str(&format!("新建 {relative}\n{source}"));
        }
        output
            .write_raw(&report)
            .map_err(|e| ConsoleError::new(e.to_string()))?;
        return Ok(path);
    }
    if path.exists() {
        return Err(ConsoleError::new(format!(
            "{relative} 已存在。使用 --dry-run 对比候选源码并手动合并"
        )));
    }
    write_generated(&path, source.as_bytes(), false).map_err(|e| file_error(&path, e))?;
    // 从叶模块向入口登记，失败时仅撤回本次写入且内容未变化的文件。
    changes.reverse();
    for (index, (file, previous, updated)) in changes.iter().enumerate() {
        let result = match previous {
            Some(old) => source_edit::replace(file, old, updated),
            None => {
                write_generated(file, updated.as_bytes(), false).map_err(|e| file_error(file, e))
            }
        };
        if let Err(error) = result {
            for (file, old, new) in changes[..index].iter().rev() {
                if let Some(old) = old {
                    let _ = source_edit::replace(file, new, old);
                } else if fs::read_to_string(file).as_ref().ok() == Some(new) {
                    let _ = fs::remove_file(file);
                }
            }
            if fs::read_to_string(&path).as_deref().ok() == Some(source) {
                let _ = fs::remove_file(path);
            }
            return Err(error);
        }
    }
    Ok(path)
}
