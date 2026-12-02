use proc_macro2::TokenStream;
use quote::quote;
use syn::{Attribute, Data, DeriveInput, Error, Expr, Fields, Lit};

pub(super) fn expand(input: DeriveInput) -> syn::Result<TokenStream> {
    let name = &input.ident;
    if !input.generics.params.is_empty() || input.generics.where_clause.is_some() {
        return Err(Error::new_spanned(name, "Status 不支持泛型类型"));
    }
    let default = read_status(&input.attrs)?;
    let body = match &input.data {
        Data::Struct(_) => {
            let status = default.ok_or_else(|| Error::new_spanned(name, "需要 #[status(...)]"))?;
            quote!(::core::option::Option::Some(#status))
        }
        Data::Enum(data) => {
            let mut arms = Vec::new();
            let mut has_status = default.is_some();
            for variant in &data.variants {
                let ident = &variant.ident;
                let pattern = match variant.fields {
                    Fields::Named(_) => quote!(#name::#ident { .. }),
                    Fields::Unnamed(_) => quote!(#name::#ident(..)),
                    Fields::Unit => quote!(#name::#ident),
                };
                let status = read_status(&variant.attrs)?.or_else(|| default.clone());
                has_status |= status.is_some();
                let value = status.map_or_else(
                    || quote!(::core::option::Option::None),
                    |status| quote!(::core::option::Option::Some(#status)),
                );
                let cfg = variant
                    .attrs
                    .iter()
                    .filter(|attr| attr.path().is_ident("cfg"));
                arms.push(quote!(#(#cfg)* #pattern => #value,));
            }
            if !has_status {
                return Err(Error::new_spanned(
                    name,
                    "枚举或至少一个变体需要 #[status(...)]",
                ));
            }
            quote!(match error { #(#arms)* })
        }
        Data::Union(_) => return Err(Error::new_spanned(name, "Status 仅用于错误结构体或枚举")),
    };
    Ok(quote! {
        ::openrust::errors::__inventory::submit! {
            ::openrust::errors::__Status {
                of: |source| {
                    #[allow(unused_variables)]
                    let error = source.downcast_ref::<#name>()?;
                    #body
                },
            }
        }
    })
}

fn read_status(attributes: &[Attribute]) -> syn::Result<Option<TokenStream>> {
    let mut found = None;
    for attr in attributes
        .iter()
        .filter(|attr| attr.path().is_ident("status"))
    {
        if found.is_some() {
            return Err(Error::new_spanned(attr, "每处仅接受一个 #[status(...)]"));
        }
        let expr = attr.parse_args::<Expr>()?;
        found = Some(match &expr {
            Expr::Lit(literal) => {
                let Lit::Int(number) = &literal.lit else {
                    return Err(Error::new_spanned(literal, "状态须为数字或 StatusCode"));
                };
                let code: u16 = number.base10_parse()?;
                if !(100..=999).contains(&code) {
                    return Err(Error::new_spanned(number, "HTTP 状态须在 100 到 999 之间"));
                }
                quote!(::openrust::http::StatusCode::from_u16(#code).expect("valid status"))
            }
            _ => quote!(#expr),
        });
    }
    Ok(found)
}
