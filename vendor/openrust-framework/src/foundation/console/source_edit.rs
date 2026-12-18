mod generated_function;
pub use generated_function::{replace_generated_function, replace_generated_method};
mod middleware;
pub use middleware::enable_stateful_api;
mod user_model;
pub use super::provider_make_command::append_registration;
pub use user_model::UserModelSource;

pub(super) fn is_declarative_model(
    source: &str,
    name: &str,
) -> Result<bool, crate::console::ConsoleError> {
    let file = syn::parse_file(source).map_err(|error| {
        crate::console::ConsoleError::new(format!("模型源码语法解析失败：{error}"))
    })?;
    Ok(file.items.iter().any(|item| {
        matches!(item, syn::Item::Struct(model) if model.ident == name
        && model.attrs.iter().any(|attribute| user_model::model_attribute(&file, attribute)))
    }))
}

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write as _},
    path::{Path, PathBuf},
};

use crate::console::{ConsoleError, generator_command::write_generated};

pub fn module_name(raw: &str) -> Result<String, ConsoleError> {
    if !raw.starts_with(|c: char| c.is_ascii_alphabetic())
        || !raw.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(ConsoleError::new(
            "模块名须以英文字母开头，仅允许英文字母、数字和下划线",
        ));
    }
    Ok(crate::console::generator_command::snake_case(raw))
}

/// 仅允许操作宿主清单中按约定挂载的本地模块。
pub fn module_source(root: &Path, raw: &str) -> Result<PathBuf, ConsoleError> {
    let name = module_name(raw)?;
    let package = format!("module-{name}");
    let path = format!("modules/{name}");
    let dir = root.join(&path);
    let parse = |file: &Path| {
        read(file)?
            .parse::<toml_edit::DocumentMut>()
            .map_err(ConsoleError::from_source)
    };
    let manifest = parse(&root.join("Cargo.toml"))?;
    let dependency = format!("dep:{package}");
    let attached = super::extension_command::feature_closure(&manifest, &name)?
        .iter()
        .any(|feature| {
            manifest
                .get("features")
                .and_then(|f| f.get(*feature))
                .and_then(|f| f.as_array())
                .is_some_and(|entries| {
                    entries
                        .iter()
                        .any(|entry| entry.as_str() == Some(&dependency))
                })
        });
    if root.join("modules").is_symlink()
        || dir.is_symlink()
        || dir.join("src").is_symlink()
        || dir.join("Cargo.toml").is_symlink()
        || manifest
            .get("dependencies")
            .and_then(|d| d.get(&package))
            .and_then(|d| d.get("path"))
            .and_then(|p| p.as_str())
            != Some(&path)
        || !attached
        || parse(&dir.join("Cargo.toml"))?
            .get("package")
            .and_then(|p| p.get("name"))
            .and_then(|p| p.as_str())
            != Some(&package)
    {
        return Err(ConsoleError::new(format!(
            "请检查模块 {name} 的目录、包名及应用特性声明"
        )));
    }
    Ok(dir.join("src"))
}

pub fn lock_manifest(root: &Path) -> Result<File, ConsoleError> {
    let manifest_path = root.join("Cargo.toml");
    File::open(&manifest_path).map_err(|error| file_error(&manifest_path, error))?;
    lock_source(root)
}

pub fn lock_source(root: &Path) -> Result<File, ConsoleError> {
    // A separate inode keeps the lock valid when an installer replaces Cargo.toml.
    let directory = root.join("tmp");
    fs::create_dir_all(&directory).map_err(|error| file_error(&directory, error))?;
    let path = directory.join("artisan-source.lock");
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|error| file_error(&path, error))?;
    lock.try_lock().map_err(|error| {
        ConsoleError::new(format!(
            "Cannot acquire installation lock {}: {error}. Another source operation may be running; retry after it finishes.",
            path.display()
        ))
    })?;
    Ok(lock)
}

pub fn insert_before(
    source: &str,
    path: &Path,
    statement: &str,
    is_anchor: impl Fn(&str) -> bool,
) -> Result<String, ConsoleError> {
    let mut offset = 0;
    let mut found = None;
    for line in source.split_inclusive('\n') {
        if is_anchor(line) {
            let indent = &line[..line.len() - line.trim_start().len()];
            if found.replace((offset, indent)).is_some() {
                return Err(manual_registration(path, statement));
            }
        }
        offset += line.len();
    }
    let (offset, indent) = found.ok_or_else(|| manual_registration(path, statement))?;
    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut updated = source.to_owned();
    updated.insert_str(offset, &format!("{indent}{statement}{newline}"));
    Ok(updated)
}

fn manual_registration(path: &Path, statement: &str) -> ConsoleError {
    ConsoleError::new(format!(
        "Cannot locate the registration point in {}. Add `{statement}` manually.",
        path.display()
    ))
}

pub fn replace(path: &Path, previous: &str, updated: &str) -> Result<(), ConsoleError> {
    let current = read(path)?;
    if current == updated {
        return Ok(());
    }
    if current != previous {
        return Err(ConsoleError::new(format!(
            "{} changed during installation. Retry with the updated file.",
            path.display()
        )));
    }
    let temporary = path.with_extension(format!("openrust-{:016x}.tmp", fastrand::u64(..)));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|error| file_error(path, error))?;
    let result = (|| {
        file.set_permissions(fs::metadata(path)?.permissions())?;
        file.write_all(updated.as_bytes())?;
        drop(file);
        fs::rename(&temporary, path)
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(temporary);
        return Err(file_error(path, error));
    }
    Ok(())
}

pub fn read(path: &Path) -> Result<String, ConsoleError> {
    fs::read_to_string(path).map_err(|error| file_error(path, error))
}

pub fn file_error(path: &Path, error: io::Error) -> ConsoleError {
    ConsoleError::new(format!("{}: {error}", path.display()))
}

/// 追加独立文件模块；遇到内联模块或条件不匹配时要求手动接线，避免覆盖已有代码。
pub fn declare_module(
    source: &str,
    name: &str,
    feature: Option<&str>,
) -> Result<String, ConsoleError> {
    let ident =
        syn::parse_str::<syn::Ident>(name).map_err(|error| ConsoleError::new(error.to_string()))?;
    let file = syn::parse_file(source).map_err(|error| ConsoleError::new(error.to_string()))?;
    let registration = feature.map(|package| {
        format!("openrust::register_extension! {{ {package:?}, pub(crate) mod {name}; }}")
    });
    for item in file.items {
        // 按语法识别已注册的模块，允许开发者调整换行、注释和缩进。
        if let syn::Item::Macro(call) = &item
            && call.mac.path.segments.len() == 2
            && call.mac.path.segments[0].ident == "openrust"
            && call.mac.path.segments[1].ident == "register_extension"
            && let Ok((package, module)) =
                call.mac
                    .parse_body_with(|input: syn::parse::ParseStream<'_>| {
                        let package = input.parse::<syn::LitStr>()?;
                        input.parse::<syn::Token![,]>()?;
                        Ok((package, input.parse::<syn::ItemMod>()?))
                    })
            && module.ident == ident
        {
            if feature != Some(package.value().as_str())
                || !call.attrs.is_empty()
                || module.content.is_some()
            {
                return Err(ConsoleError::new(format!(
                    "模块{name}已有自定义扩展声明，请核对后重试"
                )));
            }
            return Ok(source.to_owned());
        }
        if let syn::Item::Mod(module) = item
            && module.ident == ident
        {
            let attrs_ok = if let Some(feature) = feature {
                module.attrs.len() == 1 && module.attrs[0].path().is_ident("cfg") &&
                module.attrs[0].parse_args::<syn::Meta>().ok().is_some_and(|meta| {
                    matches!(meta, syn::Meta::NameValue(value) if value.path.is_ident("feature") &&
                        matches!(&value.value, syn::Expr::Lit(literal) if matches!(&literal.lit, syn::Lit::Str(text) if text.value() == feature)))
                })
            } else {
                module.attrs.is_empty()
            };
            if module.content.is_some() || !attrs_ok {
                return Err(ConsoleError::new(format!(
                    "模块{name}使用内联或自定义条件；请先手动装配文件模块后重试"
                )));
            }
            return Ok(source.to_owned());
        }
    }
    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let declaration = registration.unwrap_or_else(|| format!("pub(crate) mod {name};"));
    Ok(format!("{source}{newline}{declaration}{newline}"))
}

pub(super) struct ModuleEdit {
    path: PathBuf,
    previous: Option<String>,
    updated: String,
}

impl ModuleEdit {
    pub(super) fn apply(self) -> Result<(), ConsoleError> {
        match self.previous {
            Some(previous) => replace(&self.path, &previous, &self.updated),
            None => write_generated(&self.path, self.updated.as_bytes(), false)
                .map_err(|error| file_error(&self.path, error)),
        }
    }
}

pub(super) fn module_declaration(
    path: &Path,
    module: &str,
    required: bool,
    exported: bool,
) -> Result<Option<ModuleEdit>, ConsoleError> {
    let previous = match fs::read_to_string(path) {
        Ok(source) => Some(source),
        Err(error) if !required && error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(file_error(path, error)),
    };
    let statement = if exported {
        format!("pub(crate) mod {module};")
    } else {
        format!("mod {module};")
    };
    let contents = previous.as_deref().unwrap_or_default();
    let parsed = syn::parse_file(contents)
        .map_err(|err| ConsoleError::new(format!("{}: {err}", path.display())))?;
    for item in parsed.items {
        let syn::Item::Mod(item) = item else { continue };
        if item.ident.to_string().trim_start_matches("r#") != module.trim_start_matches("r#") {
            continue;
        }
        if item.content.is_some()
            || item.attrs.iter().any(|attr| {
                ["path", "cfg", "cfg_attr"]
                    .iter()
                    .any(|key| attr.path().is_ident(key))
            })
            || (exported
                && !matches!(item.vis, syn::Visibility::Public(_))
                && !matches!(&item.vis,syn::Visibility::Restricted(vis) if vis.path.is_ident("crate")))
        {
            return Err(ConsoleError::new(format!(
                "{} 已有自定义模块 {module}，请先核对声明与可见性。",
                path.display()
            )));
        }
        return Ok(None);
    }
    let newline = if contents.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let separator = if contents.is_empty() || contents.ends_with('\n') {
        ""
    } else {
        newline
    };
    let updated = format!("{contents}{separator}{statement}{newline}");
    Ok(Some(ModuleEdit {
        path: path.to_owned(),
        previous,
        updated,
    }))
}

pub(super) fn module_identifier(module: &str) -> String {
    match module {
        "abstract" | "as" | "async" | "await" | "become" | "box" | "break" | "const"
        | "continue" | "do" | "dyn" | "else" | "enum" | "extern" | "false" | "final" | "fn"
        | "for" | "gen" | "if" | "impl" | "in" | "let" | "loop" | "macro" | "match" | "move"
        | "mut" | "override" | "priv" | "pub" | "ref" | "return" | "static" | "struct"
        | "trait" | "true" | "try" | "type" | "typeof" | "unsafe" | "unsized" | "use"
        | "virtual" | "where" | "while" | "yield" => format!("r#{module}"),
        _ => module.to_owned(),
    }
}
