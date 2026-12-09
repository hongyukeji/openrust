use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::{Error, Ident, Result, UseTree, ext::IdentExt};

const ACTIONS: [(&str, &str); 7] = [
    ("index", "Index"),
    ("create", "Create"),
    ("store", "Store"),
    ("show", "Show"),
    ("edit", "Edit"),
    ("update", "Update"),
    ("destroy", "Destroy"),
];

pub(crate) fn expand(mut tree: &UseTree) -> Result<TokenStream> {
    let mut module = Vec::new();
    let handlers = loop {
        match tree {
            UseTree::Path(path) => {
                module.push(&path.ident);
                tree = &path.tree;
            }
            UseTree::Name(name) => {
                module.push(&name.ident);
                break None;
            }
            UseTree::Group(group) if !module.is_empty() => {
                let handlers = group
                    .items
                    .iter()
                    .map(|item| match item {
                        UseTree::Name(name) => Ok(&name.ident),
                        _ => Err(Error::new_spanned(
                            item,
                            "请按动作名列出模块处理器，例如 photos::{index, show}",
                        )),
                    })
                    .collect::<Result<Vec<_>>>()?;
                break Some(handlers);
            }
            _ => {
                return Err(Error::new_spanned(
                    tree,
                    "请指定资源模块或模块中的动作，例如 photos 或 photos::{index, show}",
                ));
            }
        }
    };
    let name = resource_name(&module)
        .ok_or_else(|| Error::new_spanned(tree, "资源名称必须包含处理器模块"))?;
    let resource = match handlers {
        Some(handlers) => selected_actions(&module, handlers)?,
        None => discover_actions(&module),
    };
    let route = Ident::new("route", Span::call_site());
    Ok(quote!(#route.resource(#name, #resource)))
}

fn resource_name(module: &[&Ident]) -> Option<String> {
    let segments: Vec<_> = module
        .iter()
        .map(|segment| segment.unraw().to_string())
        .collect();
    let start = segments
        .iter()
        .rposition(|segment| segment == "handlers")
        .map_or(0, |index| index + 1);
    let is_path_prefix = |segment: &String| matches!(segment.as_str(), "crate" | "self" | "super");
    let names: Vec<_> = segments[start..]
        .iter()
        .skip_while(|segment| is_path_prefix(segment))
        .collect();
    if names.is_empty() || names.iter().any(|segment| is_path_prefix(segment)) {
        return None;
    }
    Some(
        names
            .into_iter()
            .map(|part| part.replace('_', "-"))
            .collect::<Vec<_>>()
            .join("."),
    )
}

fn selected_actions(module: &[&Ident], handlers: Vec<&Ident>) -> Result<TokenStream> {
    let mut seen = Vec::new();
    let mut actions = Vec::new();
    for handler in handlers {
        let name = handler.unraw().to_string();
        if !ACTIONS.iter().any(|(action, _)| *action == name) {
            return Err(Error::new_spanned(
                handler,
                format!("`{name}` 不是资源动作"),
            ));
        }
        if seen.contains(&name) {
            return Err(Error::new_spanned(
                handler,
                format!("资源动作 `{name}` 重复"),
            ));
        }
        seen.push(name);
        actions.push(quote_spanned!(handler.span()=> .#handler(#(#module::)*#handler)));
    }
    Ok(quote!(::openrust::routing::Resource::new() #(#actions)*))
}

fn discover_actions(module: &[&Ident]) -> TokenStream {
    let names = ACTIONS.map(|(name, _)| format_ident!("{name}"));
    let variants = ACTIONS.map(|(_, variant)| format_ident!("{variant}"));
    quote! {
        {
            #(
                #[allow(non_upper_case_globals, dead_code)]
                const #names: ::openrust::routing::__MissingResourceAction =
                    ::openrust::routing::__MissingResourceAction;
            )*
            {
                #[allow(unused_imports)]
                use #(#module)::*::*;
                #[allow(unused_imports)]
                use ::openrust::routing::{__AddResourceAction as _, __SkipResourceAction as _};
                let resource = ::openrust::routing::Resource::new();
                #(
                    let resource = (&&::openrust::routing::__ResourceAction(#names))
                        .add(resource, ::openrust::routing::Action::#variants);
                )*
                resource
            }
        }
    }
}
