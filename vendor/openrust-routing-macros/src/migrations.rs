use std::{
    fs,
    path::{Path, PathBuf},
};

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{
    Error, Ident, LitStr, Result, Token, Visibility,
    ext::IdentExt as _,
    parse::{Parse, ParseStream},
};

pub(super) struct Declaration {
    visibility: Visibility,
    name: Ident,
    directory: LitStr,
    prefix: Option<LitStr>,
}

fn validate_relative(path: &LitStr) -> Result<()> {
    if path
        .value()
        .split('/')
        .any(|part| matches!(part, "" | "." | "..") || part.contains(['\\', ':']))
    {
        return Err(Error::new(path.span(), "模块迁移路径须为相对目录"));
    }
    Ok(())
}

impl Parse for Declaration {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        if input.peek(LitStr) {
            return Err(input.error(
                "请在模块级声明迁移，例如 migrations!(fn entries = \"database/migrations\")",
            ));
        }
        let visibility = input.parse()?;
        input.parse::<Token![fn]>()?;
        let name = input.parse()?;
        input.parse::<Token![=]>()?;
        let directory: LitStr = input.parse()?;
        let prefix = if input.is_empty() {
            None
        } else {
            input.parse::<Token![,]>()?;
            let key: Ident = input.parse()?;
            if key != "prefix" {
                return Err(Error::new(key.span(), "迁移路径选项应为 prefix"));
            }
            input.parse::<Token![=]>()?;
            let prefix: LitStr = input.parse()?;
            validate_relative(&prefix)?;
            validate_relative(&directory)?;
            Some(prefix)
        };
        Ok(Self {
            visibility,
            name,
            directory,
            prefix,
        })
    }
}

pub(super) fn expand(declaration: Declaration) -> Result<TokenStream> {
    let Declaration {
        visibility,
        name,
        directory,
        prefix,
    } = declaration;
    let requested = directory.value();
    // 发现文件相对于 crate，迁移器按宿主项目下的路径选择模块。
    let mut source_root = PathBuf::new();
    if let Some(prefix) = prefix {
        source_root.push(prefix.value());
    }
    source_root.push(&requested);
    let path = manifest_directory(&directory)?.join(&requested);
    let files = migration_files(&path, &directory)?;
    let path = utf8_path(&path, &directory)?;
    let mut modules = Vec::new();
    let mut entries = Vec::new();
    for (index, file) in files.iter().enumerate() {
        let module = format_ident!("migration_{index}");
        let source = source_root.join(file);
        let source = source.to_string_lossy().replace('\\', "/");
        modules.push(quote! { #[path = #file] mod #module; });
        entries.push(quote! {
            ::openrust::database::migrations::MigrationEntry::new(#source, &#module::Definition)
                .__with_build(BUILD)
        });
    }
    let container = format_ident!("__{}_migrations", name.unraw());
    Ok(quote! {
        #[doc(hidden)]
        #[path = #path]
        mod #container {
            #(#modules)*
            const BUILD: u64 = ::openrust::database::migrations::__migration_build!();
            pub(super) static ENTRIES: &[::openrust::database::migrations::MigrationEntry] = &[
                #(#entries),*
            ];
        }

        #visibility const fn #name() -> &'static [::openrust::database::migrations::MigrationEntry] {
            #container::ENTRIES
        }
    })
}

pub(super) fn expand_package(package: LitStr) -> Result<TokenStream> {
    let package_name = package.value();
    let path = manifest_directory(&package)?.join("database/migrations");
    let files = migration_files(&path, &package)?;
    let mut modules = Vec::new();
    let mut entries = Vec::new();
    let mut sources = Vec::new();
    for (index, file) in files.iter().enumerate() {
        let module = format_ident!("migration_{index}");
        let destination = format!("database/migrations/{file}");
        let entry = format!("vendor/openrust-{package_name}/{destination}");
        let file_path = path.join(file);
        let file_path = utf8_path(&file_path, &package)?;
        modules.push(quote! { #[path = #file] mod #module; });
        entries.push(quote! {
            ::openrust::database::migrations::MigrationEntry::new(#entry, &#module::MIGRATION)
                .__with_build(BUILD)
        });
        sources.push(quote! {
            (#destination, concat!(
                include_str!(#file_path),
                "\npub(crate) use self::MIGRATION as Definition;\n",
            ).as_bytes())
        });
    }
    let path = utf8_path(&path, &package)?;
    Ok(quote! {
        #[doc(hidden)]
        #[path = #path]
        mod __package_migrations {
            #(#modules)*
            const BUILD: u64 = ::openrust::database::migrations::__migration_build!();
            pub(super) const MIGRATION_ENTRIES: &[::openrust::database::migrations::MigrationEntry] = &[
                #(#entries),*
            ];
            pub(super) const MIGRATION_SOURCES: &[(&str, &[u8])] = &[
                #(#sources),*
            ];
        }
        use self::__package_migrations::{MIGRATION_ENTRIES, MIGRATION_SOURCES};
    })
}

fn manifest_directory(input: &LitStr) -> Result<PathBuf> {
    std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| Error::new(input.span(), "找不到 Cargo 清单目录"))
}

fn utf8_path<'a>(path: &'a Path, input: &LitStr) -> Result<&'a str> {
    path.to_str()
        .ok_or_else(|| Error::new(input.span(), "迁移路径需要 UTF-8"))
}

fn migration_files(path: &Path, input: &LitStr) -> Result<Vec<String>> {
    let diagnostic = |error| {
        Error::new(
            input.span(),
            format!("无法读取迁移目录 {}：{error}", path.display()),
        )
    };
    let mut files = Vec::new();
    for entry in fs::read_dir(path).map_err(diagnostic)? {
        let entry = entry.map_err(diagnostic)?;
        let file = entry.path();
        if file.extension().is_none_or(|extension| extension != "rs") || !file.is_file() {
            continue;
        }
        let name = entry.file_name().into_string().map_err(|_| {
            Error::new(
                input.span(),
                format!("迁移文件名需要 UTF-8：{}", file.display()),
            )
        })?;
        if name != "mod.rs" && !name.starts_with('.') {
            files.push(name);
        }
    }
    files.sort_unstable();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::Declaration;

    #[test]
    fn module_paths_stay_under_the_host_root() {
        for path in [
            "",
            "/root",
            "../escape",
            "C:/windows",
            "a\\b",
            "./here",
            "a//b",
        ] {
            for args in [
                format!(r#""database/migrations", prefix = {path:?}"#),
                format!(r#"{path:?}, prefix = "modules/shop""#),
            ] {
                assert!(syn::parse_str::<Declaration>(&format!("fn entries = {args}")).is_err());
            }
        }
        for args in [
            r#""database/migrations""#,
            r#""database/migrations", prefix = "modules/shop""#,
        ] {
            assert!(syn::parse_str::<Declaration>(&format!("fn entries = {args}")).is_ok());
        }
    }
}
