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

pub fn commands() -> Result<(), ConsoleError> {
    let syntax = clap::Command::new("make:admin-resource")
        .about("根据已编译的模型创建管理资源")
        .arg(clap::Arg::new("model").required(true))
        .arg(clap::Arg::new("module").long("module"))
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
    Artisan::add(Box::new(Make(CommandDefinition::new(syntax))))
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
            if let Some(module) = input.matches().get_one::<String>("module") {
                arguments.push(format!("--module={module}").into());
            }
            if Artisan::call_exact("model:show", &arguments, &mut description).await? != 0 {
                return Err(ConsoleError::new("请先编译应用模型"));
            }
            let meta: Value = serde_json::from_str(&description.stdout)
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            let table = meta["table"].as_str().unwrap_or_default();
            if !crate::resources::valid_path(table)
                || name == "admin"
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
            if input.matches().get_flag("generate") {
                let columns = Schema::get_columns(table)
                    .await
                    .map_err(|e| ConsoleError::new(e.to_string()))?;
                if !columns.iter().any(|c| c.name == "id" && c.primary) {
                    return Err(ConsoleError::new("请先迁移模型表并检查 id 主键"));
                }
                fields.extend(columns.iter().filter_map(|c| field(&meta, c)));
            }
            let scope = if input.matches().get_flag("global") {
                format!("Ok(openrust::support::facades::Db::table({table:?})?)")
            } else {
                "Err(openrust::abort(403).into())".to_owned()
            };
            let source = include_str!("resource.stub")
                .replace("{{scope}}", &scope)
                .replace("{{class}}", class)
                .replace("{{name}}", &name)
                .replace("{{table}}", table)
                .replace("{{fields}}", &fields.join(",\n        "));
            let path = install(
                app.base_path(),
                input.matches().get_one::<String>("module"),
                &format!("{name}_resource"),
                &source,
            )?;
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

fn field(meta: &Value, column: &Column) -> Option<String> {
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
    let mut field = format!("Field::new({name:?}, {name:?}).kind(FieldType::{kind})");
    if listed("fillable")
        && !listed("guarded")
        && !key.ends_with("_id")
        && !matches!(
            key.as_str(),
            "status" | "role" | "is_admin" | "permissions" | "abilities"
        )
    {
        let presence = if column.nullable || column.default.is_some() {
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
    Some(field)
}

fn install(
    root: &Path,
    target: Option<&String>,
    module: &str,
    source: &str,
) -> Result<std::path::PathBuf, ConsoleError> {
    let _lock = source_edit::lock_source(root)?;
    let app = match target {
        Some(name) => source_edit::module_source(root, name)?,
        None => root.join("app"),
    };
    let admin = app.join("admin");
    let resources = admin.join("resources");
    let path = resources.join(format!("{module}.rs"));
    let mut changes = Vec::new();
    for (dir, name, feature) in [
        (&app, "admin", target.is_none().then_some("admin-api")),
        (&admin, "resources", None),
        (&resources, module, None),
    ] {
        let file = dir.join(if target.is_some() && dir == &app {
            "lib.rs"
        } else {
            "mod.rs"
        });
        if dir.is_symlink() || file.is_symlink() || dir.join(format!("{name}.rs")).exists() {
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
