use std::{
    fs, io,
    path::{Path, PathBuf},
};

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, LitStr};

pub(super) fn expand(directory: LitStr) -> syn::Result<TokenStream> {
    let manifest = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .ok_or_else(|| Error::new(directory.span(), "找不到 Cargo 清单目录"))?;
    let root = manifest.join(directory.value());
    let diagnostic = |error: io::Error| {
        Error::new(
            directory.span(),
            format!("无法嵌入目录 {}：{error}", root.display()),
        )
    };
    let mut files = Vec::new();
    collect(&root, "", &mut files).map_err(diagnostic)?;
    files.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
    let as_literal = |path: &Path| {
        path.to_str()
            .map(|value| LitStr::new(value, directory.span()))
            .ok_or_else(|| Error::new(directory.span(), "嵌入资源的路径需要 UTF-8"))
    };
    let entries = files
        .iter()
        .map(|(name, file)| {
            let file = as_literal(file)?;
            Ok(quote!((#name, ::core::include_bytes!(#file).as_slice())))
        })
        .collect::<syn::Result<Vec<_>>>()?;
    let root = as_literal(&root)?;
    Ok(quote!({
        static FILES: &[(&str, &[u8])] = &[#(#entries),*];
        ::openrust::embed::Embedded::__new(#root, FILES)
    }))
}

fn collect(path: &Path, prefix: &str, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for item in fs::read_dir(path)? {
        let item = item?;
        let name = item
            .file_name()
            .into_string()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "文件名需要 UTF-8"))?;
        if name.starts_with('.') {
            continue;
        }
        let relative = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let kind = item.file_type()?;
        if kind.is_dir() {
            collect(&item.path(), &relative, files)?;
        } else if kind.is_file() {
            files.push((relative, item.path()));
        }
    }
    Ok(())
}
