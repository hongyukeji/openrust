use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, FnArg, ImplItem, ItemImpl, LitStr, Type, parse::Parser};

pub(super) fn expand(args: TokenStream, item: ItemImpl) -> syn::Result<TokenStream> {
    let mut name = None::<LitStr>;
    syn::meta::parser(|meta| {
        if !meta.path.is_ident("name") || name.is_some() {
            return Err(meta.error("通知渠道只接受一个 name 选项"));
        }
        name = Some(meta.value()?.parse()?);
        Ok(())
    })
    .parse2(args)?;
    if item.trait_.is_some()
        || !item.generics.params.is_empty()
        || item.generics.where_clause.is_some()
    {
        return Err(Error::new_spanned(&item, "通知渠道须使用无泛型的固有 impl"));
    }
    let ty = &item.self_ty;
    let Type::Path(path) = ty.as_ref() else {
        return Err(Error::new_spanned(ty, "通知渠道需要具名类型"));
    };
    let ident = &path.path.segments.last().expect("具名类型").ident;
    let name = name.map_or_else(
        || quote!(concat!(module_path!(), "::", stringify!(#ident))),
        |name| quote!(#name),
    );
    let method = |name: &str| {
        item.items.iter().find_map(|entry| match entry {
            ImplItem::Fn(f) if f.sig.ident == name => Some(f),
            _ => None,
        })
    };
    let usage = "渠道必须定义 async fn send(route: Route, message: Message)";
    let send = method("send").ok_or_else(|| Error::new_spanned(ty, usage))?;
    let mut inputs = send.sig.inputs.iter();
    let (Some(FnArg::Typed(route)), Some(FnArg::Typed(message)), None) =
        (inputs.next(), inputs.next(), inputs.next())
    else {
        return Err(Error::new_spanned(&send.sig, usage));
    };
    if send.sig.asyncness.is_none() || !send.sig.generics.params.is_empty() {
        return Err(Error::new_spanned(&send.sig, usage));
    }
    let (route, message) = (&route.ty, &message.ty);
    let check = method("check").map(|_| {
        quote! {
            fn check(message: &Self::Message) -> ::openrust::Result<()> {
                <#ty>::check(message)
            }
        }
    });
    Ok(quote! {
        #item
        impl ::openrust::notification::Channel for #ty {
            const NAME: &'static str = #name;
            type Route = #route;
            type Message = #message;
            async fn send(route: Self::Route, message: Self::Message) -> ::openrust::Result<()> {
                <#ty>::send(route, message).await
            }
            #check
        }
        ::openrust::queue::__inventory::submit! {
            ::openrust::queue::__Registration::new::<::openrust::notification::__Deliver<#ty>>()
        }
    })
}
