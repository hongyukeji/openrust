use std::{fs, path::PathBuf};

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
        Ok(Self {
            visibility,
            name,
            directory: input.parse()?,
        })
    }
}

pub(super) fn expand(declaration: Declaration) -> Result<TokenStream> {
    let Declaration {
        visibility,
        name,
        directory,
    } = declaration;
    let requested = directory.value();
    let manifest = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| Error::new(directory.span(), "找不到 Cargo 清单目录"))?;
    let path = manifest.join(&requested);
    let diagnostic = |error| {
        Error::new(
            directory.span(),
            format!("无法读取迁移目录 {}：{error}", path.display()),
        )
    };
    let mut files = Vec::new();
    for entry in fs::read_dir(&path).map_err(diagnostic)? {
        let entry = entry.map_err(diagnostic)?;
        let file = entry.path();
        if file.extension().is_none_or(|extension| extension != "rs") || !file.is_file() {
            continue;
        }
        let name = entry.file_name().into_string().map_err(|_| {
            Error::new(
                directory.span(),
                format!("迁移文件名需要 UTF-8：{}", file.display()),
            )
        })?;
        if name != "mod.rs" && !name.starts_with('.') {
            files.push(name);
        }
    }
    files.sort_unstable();

    let path = path
        .to_str()
        .ok_or_else(|| Error::new(directory.span(), "迁移目录路径需要 UTF-8"))?;
    let mut modules = Vec::new();
    let mut entries = Vec::new();
    for (index, file) in files.iter().enumerate() {
        let module = format_ident!("migration_{index}");
        let source = PathBuf::from(&requested).join(file);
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
