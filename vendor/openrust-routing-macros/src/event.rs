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
    let is_function = matches!(&item, Item::Fn(_));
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
            let listener = super::generated_type("__Listener", &ident);
            let cfg = attributes.iter().filter(|attr| attr.path().is_ident("cfg"));
            let declaration = quote! {
                #(#type_attributes)*
                #[derive(Debug, Clone, Copy, Default)]
                #visibility struct #listener;
                #(#cfg)*
                #visibility use #listener as #ident;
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
    // 事件发现按声明路径排序，不能让生成的类型名改变监听顺序。
    let discovery_name = if is_function {
        let original = ident.to_string();
        let original = original.trim_start_matches("r#");
        quote!(|| concat!(module_path!(), "::", #original))
    } else {
        quote!(::std::any::type_name::<#ty>)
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
                name: #discovery_name,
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
    let mut broadcast = None;
    for attribute in event
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("event"))
    {
        attribute.parse_nested_meta(|meta| {
            if meta.path.is_ident("at_dispatch") && !at_dispatch {
                at_dispatch = true;
            } else if meta.path.is_ident("broadcast") && broadcast.is_none() {
                broadcast = Some(BroadcastOptions::parse(meta)?);
            } else {
                return Err(meta.error("event 支持单个 at_dispatch 选项和单个 broadcast 选项"));
            }
            Ok(())
        })?;
    }
    let broadcast = if let Some(options) = broadcast {
        options.expand(&event)?
    } else {
        if let syn::Data::Struct(data) = &event.data {
            for field in &data.fields {
                if let Some(attribute) = field
                    .attrs
                    .iter()
                    .find(|attribute| attribute.path().is_ident("event"))
                {
                    return Err(Error::new_spanned(attribute, "字段事件选项需要 broadcast"));
                }
            }
        }
        TokenStream::new()
    };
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
        #broadcast
    })
}

#[derive(Default)]
struct BroadcastOptions {
    immediately: bool,
    channels: Vec<(Ident, LitStr)>,
    name: Option<LitStr>,
}

impl BroadcastOptions {
    fn parse(meta: syn::meta::ParseNestedMeta<'_>) -> syn::Result<Self> {
        let mut options = Self::default();
        if meta.input.peek(syn::token::Paren) {
            meta.parse_nested_meta(|item| {
                if item.path.is_ident("immediately") && !options.immediately {
                    options.immediately = true;
                } else if item.path.is_ident("name") && options.name.is_none() {
                    options.name = Some(item.value()?.parse()?);
                } else if item.path.is_ident("public")
                    || item.path.is_ident("private")
                    || item.path.is_ident("presence")
                {
                    options.channels.push((
                        item.path.get_ident().unwrap().clone(),
                        item.value()?.parse()?,
                    ));
                } else {
                    return Err(item.error("广播选项无效或重复"));
                }
                Ok(())
            })?;
        }
        if options.channels.is_empty() && options.name.is_some() {
            return Err(meta.error("广播名称需要至少一个频道"));
        }
        Ok(options)
    }

    fn expand(&self, event: &DeriveInput) -> syn::Result<TokenStream> {
        use syn::{Data, Fields, Visibility, ext::IdentExt};
        if !event.generics.params.is_empty() || event.generics.where_clause.is_some() {
            return Err(Error::new_spanned(&event.generics, "广播事件不接受泛型"));
        }
        let fields = match &event.data {
            Data::Struct(data) if matches!(data.fields, Fields::Named(_) | Fields::Unit) => {
                &data.fields
            }
            _ => {
                return Err(Error::new_spanned(
                    event,
                    "广播事件需要具名字段或单元结构体",
                ));
            }
        };
        let mut payload = Vec::new();
        let mut keys = std::collections::HashSet::new();
        for field in fields {
            let mut skip = false;
            let mut rename: Option<LitStr> = None;
            for attribute in field
                .attrs
                .iter()
                .filter(|attribute| attribute.path().is_ident("event"))
            {
                attribute.parse_nested_meta(|meta| {
                    if meta.path.is_ident("skip") && !skip {
                        skip = true;
                    } else if meta.path.is_ident("rename") && rename.is_none() {
                        rename = Some(meta.value()?.parse()?);
                    } else {
                        return Err(meta.error("广播字段选项无效或重复"));
                    }
                    Ok(())
                })?;
            }
            if skip && rename.is_some() {
                return Err(Error::new_spanned(field, "skip 和 rename 不能同时使用"));
            }
            if skip || !matches!(field.vis, Visibility::Public(_)) {
                continue;
            }
            let ident = field.ident.as_ref().unwrap();
            let key =
                rename.unwrap_or_else(|| LitStr::new(&ident.unraw().to_string(), ident.span()));
            if !keys.insert(key.value()) {
                return Err(Error::new_spanned(key, "重复的广播载荷字段"));
            }
            payload.push(quote!(payload.insert(#key.to_owned(), ::openrust::broadcast::__serde_json::to_value(&self.#ident)?);));
        }
        let mutable = (!payload.is_empty()).then(|| quote!(mut));
        let ident = &event.ident;
        let name = self
            .name
            .clone()
            .unwrap_or_else(|| LitStr::new(&ident.unraw().to_string(), ident.span()));
        let immediately = self.immediately;
        let channels = self
            .channels
            .iter()
            .map(|(kind, template)| {
                let expression = channel_template(template, fields)?;
                Ok(quote!(::openrust::broadcast::Channel::#kind(#expression)?))
            })
            .collect::<syn::Result<Vec<_>>>()?;
        let implementation = (!channels.is_empty()).then(|| quote! {
            impl ::openrust::broadcast::Broadcast for #ident {
                fn broadcast_on(&self) -> ::openrust::Result<Vec<::openrust::broadcast::Channel>> { Ok(vec![#(#channels),*]) }
            }
        });
        Ok(quote! {
            impl ::openrust::broadcast::__Event for #ident {
                const __NAME: &'static str = #name;
                fn __payload(&self) -> ::openrust::Result<::openrust::broadcast::__serde_json::Value> {
                    let #mutable payload = ::openrust::broadcast::__serde_json::Map::new();
                    #(#payload)*
                    Ok(::openrust::broadcast::__serde_json::Value::Object(payload))
                }
            }
            #implementation
            ::openrust::broadcast::__inventory::submit! { ::openrust::broadcast::__Registration::new::<#ident>(#immediately) }
        })
    }
}

fn channel_template(template: &LitStr, fields: &syn::Fields) -> syn::Result<TokenStream> {
    use syn::ext::IdentExt;
    let value = template.value();
    let mut chars = value.chars().peekable();
    let mut format = String::new();
    let mut arguments = Vec::new();
    while let Some(character) = chars.next() {
        match character {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                format.push_str("{{");
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                format.push_str("}}");
            }
            '{' => {
                let mut field_name = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some('{') | None => {
                            return Err(Error::new_spanned(template, "未闭合的广播频道字段"));
                        }
                        Some(character) => field_name.push(character),
                    }
                }
                let field = fields
                    .iter()
                    .filter_map(|field| field.ident.as_ref())
                    .find(|ident| ident.unraw() == field_name)
                    .ok_or_else(|| {
                        Error::new_spanned(template, format!("未知广播频道字段 {field_name}"))
                    })?;
                format.push_str("{}");
                arguments.push(
                    quote!((&&::openrust::broadcast::__placeholder::Part(&self.#field)).part()),
                );
            }
            '}' => {
                return Err(Error::new_spanned(
                    template,
                    "广播频道模板中存在未匹配的右括号",
                ));
            }
            character => format.push(character),
        }
    }
    let format = LitStr::new(&format, template.span());
    Ok(quote!({
        #[allow(unused_imports)]
        use ::openrust::broadcast::__placeholder::{
            DisplayPart as _, ModelRoutePart as _, RoutePart as _,
        };
        ::std::format!(#format #(, #arguments)*)
    }))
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

    #[test]
    fn event_derive_rejects_invalid_broadcast_declarations() {
        for (input, message) in [
            (
                "#[event(broadcast(public = \"{missing}\"))] struct Example { id: i64 }",
                "未知广播频道字段",
            ),
            (
                "#[event(broadcast(public = \"{id:?}\"))] struct Example { id: i64 }",
                "未知广播频道字段",
            ),
            (
                "#[event(broadcast(public = \"{id\"))] struct Example { id: i64 }",
                "未闭合",
            ),
            (
                "#[event(broadcast(public = \"id}\"))] struct Example { id: i64 }",
                "未匹配",
            ),
            (
                "#[event(broadcast(name = \"example\"))] struct Example;",
                "至少一个频道",
            ),
            ("#[event(broadcast)] struct Example(i64);", "具名字段"),
            (
                "#[event(broadcast(public = \"news\"))] struct Example { #[event(skip, rename = \"ignored\")] pub id: i64 }",
                "不能同时使用",
            ),
            (
                "#[event(broadcast(public = \"news\"))] struct Example { #[event(rename = \"id\")] pub other: i64, pub id: i64 }",
                "重复的广播载荷字段",
            ),
        ] {
            let error = derive(syn::parse_str(input).unwrap()).unwrap_err();
            assert!(error.to_string().contains(message), "{input}: {error}");
        }
    }
}
