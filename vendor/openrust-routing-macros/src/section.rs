use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Error, Fields, LitStr, Path};

pub(super) fn expand(input: DeriveInput) -> syn::Result<TokenStream> {
    if !matches!(&input.data, Data::Struct(data) if matches!(data.fields, Fields::Named(_)))
        || !input.generics.params.is_empty()
        || input.generics.where_clause.is_some()
    {
        return Err(Error::new_spanned(
            &input.ident,
            "配置段须为非泛型具名结构体",
        ));
    }
    let mut key: Option<LitStr> = None;
    let mut loader: Option<Path> = None;
    for attr in input
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("section"))
    {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("key") && key.is_none() {
                key = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("load") && loader.is_none() {
                loader = Some(meta.value()?.parse()?);
            } else {
                return Err(meta.error("配置段仅接受各一次 key 和 load"));
            }
            Ok(())
        })?;
    }
    let key = key
        .ok_or_else(|| Error::new_spanned(&input.ident, "配置段需要 #[section(key = \"...\")]"))?;
    let name = &input.ident;
    let registration = loader.map(|loader| {
        quote! {
            ::openrust::config::__inventory::submit! {
                ::openrust::config::__SectionRegistration {
                    crate_name: ::core::env!("CARGO_CRATE_NAME"),
                    key: #key,
                    load: |environment| {
                        let section: #name = #loader(environment)?;
                        ::openrust::config::__serialize_section(#key, section)
                    },
                }
            }
        }
    });
    Ok(quote! {
        impl ::openrust::config::ConfigSection for #name {
            const KEY: &'static str = #key;
        }
        #registration
    })
}
