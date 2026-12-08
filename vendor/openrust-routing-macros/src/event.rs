use proc_macro2::TokenStream;
use quote::quote;
use syn::{
    DeriveInput, Error, Expr, FnArg, GenericArgument, Ident, ImplItem, Item, ItemFn, ItemImpl,
    LitStr, Meta, PathArguments, Signature, Token, Type, parse::Parser, punctuated::Punctuated,
};

pub(super) fn listener(args: TokenStream, item: Item) -> syn::Result<TokenStream> {
    let options = Punctuated::<Meta, Token![,]>::parse_terminated.parse2(args)?;
    let mut at_dispatch = false;
    let mut queued = false;
    let mut connection = None::<LitStr>;
    let mut delay = None::<Expr>;
    let mut job_options = Vec::new();
    for option in options {
        let duplicate = match &option {
            Meta::Path(path) if path.is_ident("at_dispatch") => {
                std::mem::replace(&mut at_dispatch, true)
            }
            Meta::Path(path) if path.is_ident("queued") => std::mem::replace(&mut queued, true),
            Meta::NameValue(meta) if meta.path.is_ident("connection") => {
                let Expr::Lit(value) = &meta.value else {
                    return Err(Error::new_spanned(meta, "connection 需要字符串"));
                };
                let syn::Lit::Str(value) = &value.lit else {
                    return Err(Error::new_spanned(meta, "connection 需要字符串"));
                };
                connection.replace(value.clone()).is_some()
            }
            Meta::NameValue(meta) if meta.path.is_ident("delay") => {
                delay.replace(meta.value.clone()).is_some()
            }
            Meta::Path(path) if path.is_ident("fail_when_missing_models") => {
                job_options.push(option.clone());
                false
            }
            Meta::NameValue(meta)
                if meta.path.get_ident().is_some_and(|ident| {
                    matches!(
                        ident.to_string().as_str(),
                        "name"
                            | "queue"
                            | "tries"
                            | "max_errors"
                            | "backoff"
                            | "timeout"
                            | "retry_for"
                            | "debounce_for"
                            | "max_wait"
                    )
                }) =>
            {
                job_options.push(option.clone());
                false
            }
            _ => return Err(Error::new_spanned(option, "未知的事件监听器选项")),
        };
        if duplicate {
            return Err(Error::new_spanned(option, "重复的事件监听器选项"));
        }
    }
    if queued {
        if at_dispatch {
            return Err(Error::new_spanned(
                item,
                "queued 与 at_dispatch 不能同时使用",
            ));
        }
        let options = super::job::options(quote!(#(#job_options),*))?;
        return queued_listener(item, options, connection, delay);
    }
    if connection.is_some() || delay.is_some() || !job_options.is_empty() {
        return Err(Error::new_spanned(item, "队列监听器选项需要 queued"));
    }
    let Item::Fn(function) = item else {
        return Err(Error::new_spanned(item, "监听器 impl 需要 queued"));
    };
    sync_listener(function, at_dispatch)
}

fn sync_listener(function: ItemFn, at_dispatch: bool) -> syn::Result<TokenStream> {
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

fn event_type(signature: &Signature) -> syn::Result<&Type> {
    if let Some(FnArg::Typed(argument)) = signature.inputs.first()
        && let Type::Path(path) = &*argument.ty
        && let Some(segment) = path.path.segments.last()
        && segment.ident == "Event"
        && let PathArguments::AngleBracketed(arguments) = &segment.arguments
        && arguments.args.len() == 1
        && let Some(GenericArgument::Type(event)) = arguments.args.first()
    {
        return Ok(event);
    }
    Err(Error::new_spanned(
        signature,
        "队列监听器需要 Event<T> 作为首个参数",
    ))
}

fn queued_call(
    signature: &Signature,
    target: TokenStream,
    failed: bool,
) -> syn::Result<TokenStream> {
    if !super::plain_async_handler(signature) {
        return Err(Error::new_spanned(
            signature,
            "队列监听器需要安全的无泛型异步函数",
        ));
    }
    event_type(signature)?;
    let (resolve, values) = super::job::arguments(signature.inputs.iter().skip(1), failed)?;
    Ok(quote! {
        #(#resolve)*
        ::openrust::queue::__JobResult::into_result(#target(__listener_event, #(#values),*).await)
    })
}

fn queued_listener(
    item: Item,
    options: super::job::Options,
    connection: Option<LitStr>,
    delay: Option<Expr>,
) -> syn::Result<TokenStream> {
    let (declaration, ty, ident, event, methods, attributes) = match item {
        Item::Fn(mut function) => {
            let ident = function.sig.ident.clone();
            let event = event_type(&function.sig)?.clone();
            let call = queued_call(&function.sig, quote!(#ident), false)?;
            let visibility = std::mem::replace(&mut function.vis, syn::Visibility::Inherited);
            let attributes = function.attrs.clone();
            let type_attributes = attributes.iter().filter(|attribute| {
                attribute.path().is_ident("doc") || attribute.path().is_ident("cfg")
            });
            function.attrs.retain(|attr| !attr.path().is_ident("doc"));
            let declaration = quote! {
                #(#type_attributes)*
                #[allow(non_camel_case_types)]
                #[derive(Debug, Clone, Copy, Default)]
                #visibility struct #ident;
            };
            let methods = quote! {
                async fn handle(__listener_event: ::openrust::event::Event<Self::Event>, __job_attempt: &::openrust::queue::Attempt) -> ::openrust::Result<()> {
                    #function
                    #call
                }
            };
            (
                declaration,
                syn::parse_quote!(#ident),
                ident,
                event,
                methods,
                attributes,
            )
        }
        Item::Impl(implementation) => queued_impl(implementation, options.debounce)?,
        item => return Err(Error::new_spanned(item, "queued 需要函数或固有 impl")),
    };
    let name = options.name.map_or_else(
        || quote!(concat!(module_path!(), "::", stringify!(#ident))),
        |name| quote!(#name),
    );
    let setters = options.setters;
    let connection =
        connection.map(|value| quote!(fn connection() -> Option<&'static str> { Some(#value) }));
    let delay = delay.map(|value| quote!(fn delay() -> Option<::openrust::time::Moment> { #[allow(unused_imports)] use ::openrust::time::ToSpan as _; Some((#value).into()) }));
    let cfg: Vec<_> = attributes
        .iter()
        .filter(|attr| attr.path().is_ident("cfg"))
        .collect();
    Ok(quote! {
        #declaration
        #(#cfg)*
        impl ::openrust::event::QueuedListener for #ty {
            type Event = #event;
            const NAME: &'static str = #name;
            fn options() -> ::openrust::queue::JobOptions {
                #[allow(unused_imports)] use ::openrust::time::ToSpan as _;
                ::openrust::queue::JobOptions::new() #(#setters)*
            }
            #connection
            #delay
            #methods
        }
        #(#cfg)*
        ::openrust::queue::__inventory::submit! { ::openrust::queue::__Registration::new::<::openrust::event::Queued<#ty>>() }
        #(#cfg)*
        ::openrust::event::__inventory::submit! {
            ::openrust::event::__Registration {
                crate_name: ::core::env!("CARGO_CRATE_NAME"),
                name: ::std::any::type_name::<#ty>,
                register: |events| { events.__listen_queued::<#ty>(); },
            }
        }
    })
}

type QueuedImpl = (
    TokenStream,
    Type,
    Ident,
    Type,
    TokenStream,
    Vec<syn::Attribute>,
);

fn queued_impl(implementation: ItemImpl, debounce: bool) -> syn::Result<QueuedImpl> {
    if implementation.trait_.is_some()
        || !implementation.generics.params.is_empty()
        || implementation.generics.where_clause.is_some()
    {
        return Err(Error::new_spanned(
            implementation,
            "队列监听器需要无泛型的固有 impl",
        ));
    }
    let ty = *implementation.self_ty.clone();
    let Type::Path(path) = &ty else {
        return Err(Error::new_spanned(ty, "队列监听器需要具名结构体"));
    };
    let ident = path.path.segments.last().unwrap().ident.clone();
    let method = |name: &str| {
        implementation.items.iter().find_map(|item| match item {
            ImplItem::Fn(function) if function.sig.ident == name => Some(function),
            _ => None,
        })
    };
    let handle = method("handle")
        .ok_or_else(|| Error::new_spanned(&ty, "队列监听器需要 async handle 方法"))?;
    let event = event_type(&handle.sig)?.clone();
    let call = queued_call(&handle.sig, quote!(<#ty>::handle), false)?;
    let mut methods = quote! {
        async fn handle(__listener_event: ::openrust::event::Event<Self::Event>, __job_attempt: &::openrust::queue::Attempt) -> ::openrust::Result<()> { #call }
    };
    if let Some(failed) = method("failed") {
        let call = queued_call(&failed.sig, quote!(<#ty>::failed), true)?;
        methods.extend(quote! {
            async fn failed(__listener_event: ::openrust::event::Event<Self::Event>, __job_error: &::openrust::Error, __job_attempt: &::openrust::queue::Attempt) -> ::openrust::Result<()> { #call }
        });
    }
    for name in ["should_queue", "middleware", "debounce_id"] {
        let Some(function) = method(name) else {
            continue;
        };
        let sig = &function.sig;
        if !super::plain_function(sig) || sig.asyncness.is_some() || sig.inputs.len() != 1 {
            return Err(Error::new_spanned(
                sig,
                "队列监听器选项方法需要同步的事件引用参数",
            ));
        }
        methods.extend(match name {
            "should_queue" => quote!(fn should_queue(event: &Self::Event) -> bool { <#ty>::should_queue(event) }),
            "middleware" => quote!(fn middleware(event: &Self::Event) -> ::openrust::queue::MiddlewareGroup { ::openrust::queue::IntoMiddleware::into_group(<#ty>::middleware(event)) }),
            _ if debounce => quote!(fn debounce_id(event: &Self::Event) -> String { ::std::string::ToString::to_string(&<#ty>::debounce_id(event)) }),
            _ => return Err(Error::new_spanned(sig, "debounce_id 需要 debounce_for")),
        });
    }
    Ok((
        quote!(#implementation),
        ty,
        ident,
        event,
        methods,
        implementation.attrs,
    ))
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
    if at_dispatch && (!event.generics.params.is_empty() || event.generics.where_clause.is_some()) {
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
            pub fn dispatch_background(self) -> ::openrust::Result<()> {
                ::openrust::event::dispatch_background(self)
            }
        }
        #marker
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listener_rejects_invalid_signatures_and_options() {
        for (args, input, message) in [
            ("", "fn example() {}", "安全异步"),
            ("", "async unsafe fn example(e: Event<E>) {}", "安全异步"),
            ("", "async fn example<T>(e: Event<T>) {}", "安全异步"),
            ("", "async fn example() {}", "Event<T>"),
            ("queued", "async fn example(e: E) {}", "Event<T>"),
            (
                "queued",
                "async fn example(e: Event<E>, id: i64) {}",
                "Inject<T>",
            ),
            (
                "queued",
                "async fn example(e: Event<E>, a: &Attempt, b: &Attempt) {}",
                "只能接收一个 &Attempt",
            ),
            (
                "queued",
                "async fn example(e: Event<E>, error: &Error) {}",
                "Inject<T>",
            ),
            ("", "impl Example {}", "impl 需要 queued"),
            ("queued", "impl Example {}", "async handle"),
            (
                "queued",
                "impl Example { fn handle(e: Event<E>) {} }",
                "异步函数",
            ),
            (
                "queued",
                "impl Example { async fn handle(self) {} }",
                "Event<T>",
            ),
            (
                "queued",
                "impl<T> Example<T> { async fn handle(e: Event<E>) {} }",
                "无泛型",
            ),
            (
                "queued",
                "impl Example { async fn handle(e: Event<E>) {} async fn should_queue(e: &E) -> bool { true } }",
                "同步",
            ),
            (
                "queued",
                "impl Example { async fn handle(e: Event<E>) {} fn middleware(e: &E, f: &F) {} }",
                "同步的事件引用参数",
            ),
            (
                "queued",
                "impl Example { async fn handle(e: Event<E>) {} async fn failed(e: Event<E>, a: &Error, b: &Error) {} }",
                "只能接收一个 &Error",
            ),
            (
                "queued",
                "impl Example { async fn handle(e: Event<E>) {} fn debounce_id(e: &E) -> i64 { 1 } }",
                "debounce_id 需要 debounce_for",
            ),
            (
                "queued, max_wait = 2.minutes()",
                "async fn example(e: Event<E>) {}",
                "max_wait 需要 debounce_for",
            ),
            (
                "tries = 3",
                "async fn example(e: Event<E>) {}",
                "需要 queued",
            ),
            (
                "connection = \"redis\"",
                "async fn example(e: Event<E>) {}",
                "需要 queued",
            ),
            (
                "queued, at_dispatch",
                "async fn example(e: Event<E>) {}",
                "不能同时使用",
            ),
            ("queued, queued", "async fn example(e: Event<E>) {}", "重复"),
            (
                "queued, delay = 1, delay = 2",
                "async fn example(e: Event<E>) {}",
                "重复",
            ),
            (
                "queued, retries = 3",
                "async fn example(e: Event<E>) {}",
                "未知",
            ),
            ("after", "async fn example(e: Event<E>) {}", "未知"),
            (
                "at_dispatch = true",
                "async fn example(e: Event<E>) {}",
                "未知",
            ),
            (
                "queued, connection = redis",
                "async fn example(e: Event<E>) {}",
                "需要字符串",
            ),
            (
                "queued, tries = 0",
                "async fn example(e: Event<E>) {}",
                "大于零",
            ),
        ] {
            let error =
                listener(args.parse().unwrap(), syn::parse_str(input).unwrap()).unwrap_err();
            assert!(
                error.to_string().contains(message),
                "{args} {input}: {error}"
            );
        }
    }

    #[test]
    fn event_derive_rejects_invalid_dispatch_attributes() {
        for (input, message) in [
            ("#[event(at_dispatch)] struct Example<T>(T);", "不接受泛型"),
            (
                "#[event(at_dispatch)] struct Example<'a>(&'a str);",
                "不接受泛型",
            ),
            (
                "#[event(at_dispatch, at_dispatch)] struct Example;",
                "单个 at_dispatch",
            ),
            ("#[event(unknown)] struct Example;", "单个 at_dispatch"),
        ] {
            let error = derive(syn::parse_str(input).unwrap()).unwrap_err();
            assert!(error.to_string().contains(message), "{input}: {error}");
        }
    }
}
