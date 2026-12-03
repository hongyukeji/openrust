use proc_macro2::TokenStream;
use quote::quote;
use syn::{
    Error, Ident, ItemFn, ReturnType, Token, ext::IdentExt as _, parse::Parser,
    punctuated::Punctuated,
};

pub(super) fn expand(args: TokenStream, function: ItemFn) -> syn::Result<TokenStream> {
    let mut default = false;
    let mut without_events = false;
    for argument in Punctuated::<Ident, Token![,]>::parse_terminated.parse2(args)? {
        let setting = match argument.to_string().as_str() {
            "default" => &mut default,
            "without_events" => &mut without_events,
            _ => {
                return Err(Error::new_spanned(
                    argument,
                    "seeder 仅接受 default 或 without_events",
                ));
            }
        };
        if std::mem::replace(setting, true) {
            return Err(Error::new_spanned(argument, "seeder 选项重复"));
        }
    }

    let ItemFn {
        attrs,
        vis,
        sig,
        block,
    } = function;
    if !super::plain_async_handler(&sig) || !sig.inputs.is_empty() {
        return Err(Error::new_spanned(
            sig,
            "seeder 需要无参数、无泛型的安全异步函数",
        ));
    }
    if matches!(sig.output, ReturnType::Default) {
        return Err(Error::new_spanned(
            &sig.ident,
            "seeder 需要返回 Result<(), E>",
        ));
    }

    let name = &sig.ident;
    let registered_name = name.unraw().to_string();
    let cfg = attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("cfg"));
    Ok(quote! {
        #(#attrs)*
        #vis #sig {
            ::openrust::database::seeder::__run_compiled(
                ::core::concat!(::core::module_path!(), "::", #registered_name),
                #without_events,
                ::std::boxed::Box::pin(async move #block),
            ).await
        }

        #(#cfg)*
        ::openrust::database::seeder::__inventory::submit! {
            ::openrust::database::seeder::__CompiledSeeder {
                crate_name: ::core::env!("CARGO_CRATE_NAME"),
                name: #registered_name,
                path: || ::std::any::type_name_of_val(&#name),
                default: #default,
                run: || ::std::boxed::Box::pin(async {
                    #name().await.map_err(::core::convert::Into::into)
                }),
            }
        }
    })
}
