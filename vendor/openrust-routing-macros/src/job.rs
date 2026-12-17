use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use std::collections::HashSet;
use syn::{
    Error, Expr, FnArg, ImplItem, ImplItemFn, ItemImpl, LitStr, Type, parse::Parser,
    spanned::Spanned,
};

pub(super) struct Options {
    pub name: Option<LitStr>,
    pub setters: Vec<TokenStream>,
    pub debounce: bool,
    pub unique: bool,
}

pub(super) fn options(args: TokenStream) -> syn::Result<Options> {
    let mut seen = HashSet::new();
    let mut name = None::<LitStr>;
    let mut setters = Vec::new();
    syn::meta::parser(|meta| {
        let option = meta
            .path
            .get_ident()
            .map(ToString::to_string)
            .unwrap_or_default();
        if !seen.insert(option.clone()) {
            return Err(meta.error("重复的队列任务选项"));
        }
        match option.as_str() {
            "name" => name = Some(meta.value()?.parse()?),
            "queue" => {
                let value: LitStr = meta.value()?.parse()?;
                setters.push(quote!(.queue(#value)));
            }
            "tries" | "max_errors" => {
                let value: syn::LitInt = meta.value()?.parse()?;
                if value.base10_parse::<u32>()? == 0 {
                    return Err(meta.error("次数须大于零"));
                }
                let method = format_ident!("{option}");
                setters.push(quote!(.#method(#value)));
            }
            "backoff" => {
                let value: Expr = meta.value()?.parse()?;
                match value {
                    Expr::Array(array) => setters.push(quote!(.backoff(#array))),
                    value => setters.push(quote!(.backoff([#value]))),
                }
            }
            "unique" => setters.push(quote!(.unique())),
            "timeout" | "retry_for" | "debounce_for" | "max_wait" | "unique_for" => {
                let value: Expr = meta.value()?.parse()?;
                let method = format_ident!("{option}");
                setters.push(quote!(.#method(#value)));
            }
            "fail_when_missing_models" => setters.push(quote!(.fail_when_missing_models())),
            _ => return Err(meta.error("未知的队列任务选项")),
        }
        Ok(())
    })
    .parse2(args)?;
    if seen.contains("max_wait") && !seen.contains("debounce_for") {
        return Err(Error::new(
            proc_macro2::Span::call_site(),
            "max_wait 需要 debounce_for",
        ));
    }
    let unique = seen.contains("unique") || seen.contains("unique_for");
    if seen.contains("unique") && seen.contains("unique_for") {
        return Err(Error::new(
            proc_macro2::Span::call_site(),
            "unique 与 unique_for 只能选择一个",
        ));
    }
    if unique && seen.contains("debounce_for") {
        return Err(Error::new(
            proc_macro2::Span::call_site(),
            "唯一任务不能同时设置 debounce_for",
        ));
    }
    Ok(Options {
        unique,
        name,
        setters,
        debounce: seen.contains("debounce_for"),
    })
}

pub(super) fn slack_action(args: TokenStream, item: ItemImpl) -> syn::Result<TokenStream> {
    let Options { name, setters, .. } = options(args)?;
    if item.trait_.is_some()
        || !item.generics.params.is_empty()
        || item.generics.where_clause.is_some()
    {
        return Err(Error::new_spanned(&item, "Slack 动作需要无泛型的固有 impl"));
    }
    let ty = &item.self_ty;
    let Type::Path(path) = ty.as_ref() else {
        return Err(Error::new_spanned(ty, "Slack 动作需要具名类型"));
    };
    let ident = &path.path.segments.last().expect("具名类型").ident;
    let name = name.map_or_else(
        || quote!(concat!(module_path!(), "::", stringify!(#ident))),
        |name| quote!(#name),
    );
    let handle = method(&item, "handle")?
        .ok_or_else(|| Error::new_spanned(&item, "Slack 动作缺少 handle 方法"))?;
    let (resolve, values) = resolve_arguments(handle.sig.inputs.iter().skip(1), false, true)?;
    Ok(quote! {
        #item
        impl ::openrust::slack::Action for #ty {
            const NAME: &'static str = #name;
            fn options() -> ::openrust::queue::JobOptions {
                #[allow(unused_imports)] use ::openrust::time::ToSpan as _;
                ::openrust::queue::JobOptions::new() #(#setters)*
            }
            async fn handle(self, __interaction: &::openrust::slack::Interaction) -> ::openrust::Result<()> {
                #(#resolve)*
                ::openrust::queue::__JobResult::into_result(<#ty>::handle(self, #(#values),*).await)
            }
        }
        ::openrust::queue::__inventory::submit! {
            ::openrust::slack::__Registration::new::<#ty>()
        }
        ::openrust::queue::__inventory::submit! {
            ::openrust::queue::__Registration::new::<::openrust::slack::__Handle<#ty>>()
        }
    })
}

pub(super) fn expand(args: TokenStream, item: ItemImpl) -> syn::Result<TokenStream> {
    let Options {
        name,
        setters,
        debounce,
        unique,
    } = options(args)?;
    if item.trait_.is_some()
        || !item.generics.params.is_empty()
        || item.generics.where_clause.is_some()
    {
        return Err(Error::new_spanned(
            &item,
            "队列任务属性须用于无泛型的固有 impl",
        ));
    }
    let ty = &item.self_ty;
    let Type::Path(path) = ty.as_ref() else {
        return Err(Error::new_spanned(ty, "队列任务需要具名结构体"));
    };
    let ident = &path
        .path
        .segments
        .last()
        .ok_or_else(|| Error::new_spanned(ty, "队列任务需要具名结构体"))?
        .ident;
    let name = name.map_or_else(
        || quote!(concat!(module_path!(), "::", stringify!(#ident))),
        |name| quote!(#name),
    );
    let handle = method(&item, "handle")?
        .ok_or_else(|| Error::new_spanned(ty, "队列任务需要 async handle 方法"))?;
    let handle_call = call(ty, handle, false)?;
    let middleware = item.items.iter().find_map(|entry| match entry {
        ImplItem::Fn(method) if method.sig.ident == "middleware" => Some(method),
        _ => None,
    }).map(|method| {
        let sig = &method.sig;
        if sig.asyncness.is_some() || sig.unsafety.is_some() || sig.abi.is_some() || !sig.generics.params.is_empty() || sig.inputs.len() != 1 || !matches!(sig.inputs.first(), Some(FnArg::Receiver(receiver)) if receiver.reference.is_some() && receiver.mutability.is_none() && receiver.colon_token.is_none()) {
            return Err(Error::new_spanned(sig, "队列任务 middleware 方法须为同步 &self 方法"));
        }
        Ok(quote! {
            fn middleware(&self) -> ::openrust::queue::MiddlewareGroup {
                ::openrust::queue::IntoMiddleware::into_group(<#ty>::middleware(self))
            }
        })
    }).transpose()?;
    let debounce_id = item.items.iter().find_map(|entry| match entry {
        ImplItem::Fn(method) if method.sig.ident == "debounce_id" => Some(method),
        _ => None,
    }).map(|method| {
        let sig = &method.sig;
        if !debounce || sig.asyncness.is_some() || sig.unsafety.is_some() || sig.abi.is_some() || !sig.generics.params.is_empty() || sig.inputs.len() != 1 || !matches!(sig.inputs.first(), Some(FnArg::Receiver(receiver)) if receiver.reference.is_some() && receiver.mutability.is_none() && receiver.colon_token.is_none()) {
            return Err(Error::new_spanned(sig, "debounce_id 需要 debounce_for，且须为同步 &self 方法"));
        }
        Ok(quote! {
            fn debounce_id(&self) -> String {
                ::std::string::ToString::to_string(&<#ty>::debounce_id(self))
            }
        })
    }).transpose()?;
    let unique_id = item.items.iter().find_map(|entry| match entry {
        ImplItem::Fn(method) if method.sig.ident == "unique_id" => Some(&method.sig),
        _ => None,
    }).map(|sig| {
        if !unique || sig.asyncness.is_some() || sig.unsafety.is_some() || sig.abi.is_some() || !sig.generics.params.is_empty() || sig.inputs.len() != 1 || !matches!(sig.inputs.first(), Some(FnArg::Receiver(receiver)) if receiver.reference.is_some() && receiver.mutability.is_none() && receiver.colon_token.is_none()) {
            return Err(Error::new_spanned(sig, "unique_id 需要 unique 或 unique_for，且须为同步 &self 方法"));
        }
        Ok(quote! {
            fn unique_id(&self) -> String {
                ::std::string::ToString::to_string(&<#ty>::unique_id(self))
            }
        })
    }).transpose()?;
    let failed = method(&item, "failed")?.map(|method| {
        let call = call(ty, method, true)?;
        Ok::<_, Error>(quote! {
            async fn failed(self, __job_error: &::openrust::Error, __job_attempt: &::openrust::queue::Attempt) -> ::openrust::Result<()> { #call }
        })
    }).transpose()?;
    Ok(quote! {
        #item
        impl ::openrust::queue::Job for #ty {
            const NAME: &'static str = #name;
            fn options() -> ::openrust::queue::JobOptions {
                #[allow(unused_imports)] use ::openrust::time::ToSpan as _;
                ::openrust::queue::JobOptions::new() #(#setters)*
            }
            async fn handle(self, __job_attempt: &::openrust::queue::Attempt) -> ::openrust::Result<()> { #handle_call }
            #middleware
            #debounce_id
            #unique_id
            #failed
        }
        impl #ty {
            pub fn dispatch(self) -> ::openrust::queue::PendingDispatch<Self> {
                ::openrust::queue::dispatch(self)
            }
            pub fn dispatch_sync(self) -> impl ::std::future::Future<Output = ::openrust::Result<()>> + Send {
                ::openrust::queue::dispatch_sync(self)
            }
        }
        ::openrust::queue::__inventory::submit! { ::openrust::queue::__Registration::new::<#ty>() }
    })
}

fn method<'a>(item: &'a ItemImpl, name: &str) -> syn::Result<Option<&'a ImplItemFn>> {
    let Some(method) = item.items.iter().find_map(|item| match item {
        ImplItem::Fn(method) if method.sig.ident == name => Some(method),
        _ => None,
    }) else {
        return Ok(None);
    };
    let sig = &method.sig;
    if sig.asyncness.is_none()
        || sig.unsafety.is_some()
        || sig.abi.is_some()
        || !sig.generics.params.is_empty()
        || !matches!(sig.inputs.first(), Some(FnArg::Receiver(receiver)) if receiver.reference.is_none() && receiver.colon_token.is_none())
    {
        return Err(Error::new_spanned(
            sig,
            "队列任务方法须为无泛型且消费 self 的安全 async 方法",
        ));
    }
    Ok(Some(method))
}

fn call(ty: &Type, method: &ImplItemFn, failed: bool) -> syn::Result<TokenStream> {
    let (resolve, values) = arguments(method.sig.inputs.iter().skip(1), failed)?;
    let name = &method.sig.ident;
    Ok(quote! {
        #(#resolve)*
        ::openrust::queue::__JobResult::into_result(<#ty>::#name(self, #(#values),*).await)
    })
}

pub(super) fn arguments<'a>(
    arguments: impl Iterator<Item = &'a FnArg>,
    failed: bool,
) -> syn::Result<(Vec<TokenStream>, Vec<TokenStream>)> {
    resolve_arguments(arguments, failed, false)
}

fn resolve_arguments<'a>(
    arguments: impl Iterator<Item = &'a FnArg>,
    failed: bool,
    slack: bool,
) -> syn::Result<(Vec<TokenStream>, Vec<TokenStream>)> {
    let mut provided = HashSet::new();
    let mut resolve = Vec::new();
    let mut values = Vec::new();
    for (index, argument) in arguments.enumerate() {
        let FnArg::Typed(argument) = argument else {
            return Err(Error::new_spanned(
                argument,
                "队列任务方法仅能有一个 self 参数",
            ));
        };
        let ty = argument.ty.as_ref();
        if let Type::Reference(reference) = ty
            && reference.mutability.is_none()
            && let Type::Path(path) = reference.elem.as_ref()
        {
            let name = path
                .path
                .segments
                .last()
                .map(|segment| segment.ident.to_string())
                .unwrap_or_default();
            if (slack && name == "Interaction")
                || (!slack && name == "Attempt")
                || (failed && name == "Error")
            {
                if !provided.insert(name.clone()) {
                    return Err(Error::new_spanned(ty, format!("只能接收一个 &{name}")));
                }
                values.push(if slack {
                    quote!(__interaction)
                } else if name == "Attempt" {
                    quote!(__job_attempt)
                } else {
                    quote!(__job_error)
                });
                continue;
            }
        }
        if matches!(ty, Type::Path(path) if path.path.segments.last().is_some_and(|segment| segment.ident == "Inject" || segment.ident == "Section"))
        {
            let local = format_ident!("__job_dependency_{index}");
            resolve.push(quote_spanned!(ty.span()=> let #local = ::openrust::queue::__resolve_dependency::<#ty>().await?;));
            values.push(quote!(#local));
        } else {
            return Err(Error::new_spanned(
                ty,
                if slack {
                    "Slack 动作参数须为 Inject<T>、Section<T> 或 &Interaction"
                } else {
                    "队列任务方法参数须为 Inject<T>、Section<T>、&Attempt 或失败方法的 &Error"
                },
            ));
        }
    }
    Ok((resolve, values))
}
