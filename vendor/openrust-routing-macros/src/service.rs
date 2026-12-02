use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, GenericArgument, ItemFn, PathArguments, ReturnType, Type, parse::Parser};

pub(super) fn expand(args: TokenStream, item: ItemFn, singleton: bool) -> syn::Result<TokenStream> {
    let mut contracts = Vec::<Type>::new();
    syn::meta::parser(|meta| {
        if meta.path.is_ident("as") {
            contracts.push(meta.value()?.parse()?);
            Ok(())
        } else {
            Err(meta.error("仅支持 as = dyn Trait"))
        }
    })
    .parse2(args)?;
    let sig = &item.sig;
    if sig.asyncness.is_none()
        || sig.unsafety.is_some()
        || sig.abi.is_some()
        || sig.variadic.is_some()
        || !sig.generics.params.is_empty()
        || sig.generics.where_clause.is_some()
    {
        return Err(Error::new_spanned(
            sig,
            "服务工厂须为无泛型参数的安全 async 函数",
        ));
    }
    let service_type = (|| {
        let ReturnType::Type(_, output) = &sig.output else {
            return None;
        };
        let Type::Path(output) = output.as_ref() else {
            return None;
        };
        let PathArguments::AngleBracketed(args) = &output.path.segments.last()?.arguments else {
            return None;
        };
        let GenericArgument::Type(service) = args.args.first()? else {
            return None;
        };
        Some(service)
    })()
    .ok_or_else(|| {
        Error::new_spanned(
            &sig.output,
            "服务工厂须返回 Result<T, BindingResolutionError>",
        )
    })?;
    let name = &sig.ident;
    let dependencies = sig
        .inputs
        .iter()
        .map(|_| quote!(container.make_async().await?));
    let method = if singleton {
        quote!(singleton_async)
    } else {
        quote!(bind_async)
    };
    let cfg = item.attrs.iter().filter(|attr| attr.path().is_ident("cfg"));
    Ok(quote! {
        #item
        #(#cfg)*
        const _: () = {
            use ::openrust::contracts::container::Container as _;
            ::openrust::container::__inventory::submit! {
                ::openrust::container::__ServiceRegistration {
                    crate_name: ::core::env!("CARGO_CRATE_NAME"),
                    name: ::core::concat!(::core::module_path!(), "::", ::core::stringify!(#name)),
                    keys: || ::std::vec![
                        ::std::any::TypeId::of::<#service_type>(),
                        #(::std::any::TypeId::of::<#contracts>()),*
                    ],
                    register: |container| ::std::boxed::Box::pin(async move {
                        container.#method::<#service_type, _>(|container| ::std::boxed::Box::pin(async move {
                            let service = #name(#(#dependencies),*).await?;
                            ::core::result::Result::Ok(::std::sync::Arc::new(service))
                        })).await?;
                        #(container.#method::<#contracts, _>(|container| ::std::boxed::Box::pin(async move {
                            let service: ::std::sync::Arc<#contracts> =
                                container.make_async::<#service_type>().await?;
                            ::core::result::Result::Ok(service)
                        })).await?;)*
                        ::core::result::Result::Ok(())
                    }),
                }
            }
        };
    })
}
