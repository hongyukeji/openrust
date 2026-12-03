use std::{fs, io, path::PathBuf};

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, LitStr};

pub(super) fn expand(directory: LitStr) -> syn::Result<TokenStream> {
    let root = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| Error::new(directory.span(), "找不到 Cargo 清单目录"))?;
    let path = root.join(directory.value());
    let diagnostic = |error: io::Error| {
        Error::new(
            directory.span(),
            format!("无法读取 Schema 目录 {}：{error}", path.display()),
        )
    };
    let entries = match fs::read_dir(&path) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(quote!(::openrust::database::SchemaDumps::default()));
        }
        Err(error) => return Err(diagnostic(error)),
    };
    let mut dumps = Vec::new();
    for entry in entries {
        let entry = entry.map_err(diagnostic)?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if (name.ends_with("-schema.sql") || name.ends_with("-schema.dump"))
            && entry.path().is_file()
        {
            dumps.push((name, entry.path()));
        }
    }
    dumps.sort_unstable();
    let entries = dumps
        .iter()
        .map(|(name, file)| {
            let file = file.to_str().ok_or_else(|| {
                Error::new(
                    directory.span(),
                    format!("Schema 文件路径需要 UTF-8：{}", file.display()),
                )
            })?;
            Ok(quote!((#name, ::core::include_bytes!(#file).as_slice())))
        })
        .collect::<syn::Result<Vec<_>>>()?;
    Ok(quote!(::openrust::database::SchemaDumps::__from_files(&[#(#entries),*])))
}
