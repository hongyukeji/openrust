use proc_macro2::TokenStream;
use quote::quote;
use syn::{DeriveInput, Error, Ident, ItemFn, Token, parse::Parser, punctuated::Punctuated};

pub(super) fn listener(args: TokenStream, function: ItemFn) -> syn::Result<TokenStream> {
    let options = Punctuated::<Ident, Token![,]>::parse_terminated.parse2(args)?;
    let mut at_dispatch = false;
    for option in options {
        if option != "at_dispatch" || at_dispatch {
            return Err(Error::new_spanned(
                option,
                "listener 支持单个 at_dispatch 选项",
            ));
        }
        at_dispatch = true;
    }
    if !super::plain_async_handler(&function.sig) || function.sig.inputs.is_empty() {
        return Err(Error::new_spanned(
            &function.sig,
            "listener 需要以 Event<T> 开始的安全异步函数",
        ));
    }
    let register = if at_dispatch {
        quote!(listen_at_dispatch)
    } else {
        quote!(listen)
    };
    let name = &function.sig.ident;
    let cfg = function
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("cfg"));
    Ok(quote! {
        #function
        #(#cfg)*
        ::openrust::event::__inventory::submit! {
            ::openrust::event::__Registration {
                crate_name: ::core::env!("CARGO_CRATE_NAME"),
                name: || ::std::any::type_name_of_val(&#name),
                register: |events| { events.#register(#name); },
            }
        }
    })
}

pub(super) fn derive(event: DeriveInput) -> syn::Result<TokenStream> {
    let mut at_dispatch = false;
    for attribute in event
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("event"))
    {
        attribute.parse_nested_meta(|meta| {
            if !meta.path.is_ident("at_dispatch") || at_dispatch {
                return Err(meta.error("event 支持单个 at_dispatch 选项"));
            }
            at_dispatch = true;
            Ok(())
        })?;
    }
    if at_dispatch && !event.generics.params.is_empty() {
        return Err(Error::new_spanned(
            &event.generics,
            "event(at_dispatch) 不接受泛型事件",
        ));
    }
    let name = &event.ident;
    let (implementation, types, where_clause) = event.generics.split_for_impl();
    let predicates = where_clause.map(|clause| &clause.predicates);
    let marker = at_dispatch.then(|| {
        quote! {
            ::openrust::event::__inventory::submit! {
                ::openrust::event::__AtDispatch { type_id: || ::std::any::TypeId::of::<#name>() }
            }
        }
    });
    Ok(quote! {
        impl #implementation #name #types where Self: Send + Sync + 'static, #predicates {
            pub fn dispatch(self) -> impl ::std::future::Future<Output=::openrust::Result<()>> + Send {
                ::openrust::event::dispatch(self)
            }
        }
        #marker
    })
}
