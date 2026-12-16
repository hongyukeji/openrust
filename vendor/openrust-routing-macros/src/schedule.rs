use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, ItemFn, Result, ReturnType};

pub(crate) fn expand(function: ItemFn) -> Result<TokenStream> {
    let signature = &function.sig;
    if signature.asyncness.is_some()
        || signature.unsafety.is_some()
        || !signature.generics.params.is_empty()
        || !matches!(signature.output, ReturnType::Default)
    {
        return Err(Error::new_spanned(
            signature,
            "调度定义必须是同步、安全、无泛型且无返回值的函数",
        ));
    }
    let name = &signature.ident;
    let schedule = syn::Ident::new("schedule", proc_macro2::Span::mixed_site());
    let config = syn::Ident::new("config", proc_macro2::Span::mixed_site());
    let call = match signature.inputs.len() {
        1 => quote!(#name(#schedule)),
        2 => quote!(#name(#schedule, #config)),
        _ => {
            return Err(Error::new_spanned(
                signature,
                "调度定义接收 &mut Schedule，可再接收 &dyn Repository",
            ));
        }
    };
    let cfg = function
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("cfg"));
    Ok(quote! {
        #function

        #(#cfg)*
        ::openrust::schedule::__inventory::submit! {
            ::openrust::schedule::__Registration {
                crate_name: ::core::env!("CARGO_CRATE_NAME"),
                name: || ::std::any::type_name_of_val(&#name),
                define: |#schedule, #config| #call,
            }
        }
    })
}
