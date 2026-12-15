use std::collections::HashSet;

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::{
    Error, FnArg, ImplItem, ImplItemFn, Item, ItemFn, ItemImpl, LitStr, Type, parse::Parser,
    spanned::Spanned,
};

pub(super) fn expand(args: TokenStream, item: Item) -> syn::Result<TokenStream> {
    let mut explicit_name = None::<LitStr>;
    let mut fail_missing = false;
    syn::meta::parser(|meta| {
        if meta.path.is_ident("name") && explicit_name.is_none() {
            explicit_name = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("fail_when_missing_models") && !fail_missing {
            fail_missing = true;
        } else {
            return Err(meta.error("未知或重复的队列回调选项"));
        }
        Ok(())
    })
    .parse2(args)?;
    match item {
        Item::Impl(item) => implementation(item, explicit_name, fail_missing),
        Item::Fn(function) => function_callback(function, explicit_name, fail_missing),
        item => Err(Error::new_spanned(
            item,
            "队列回调需要固有 impl 或 async 函数",
        )),
    }
}

fn implementation(
    item: ItemImpl,
    explicit_name: Option<LitStr>,
    fail_missing: bool,
) -> syn::Result<TokenStream> {
    if item.trait_.is_some()
        || !item.generics.params.is_empty()
        || item.generics.where_clause.is_some()
    {
        return Err(Error::new_spanned(&item, "队列回调须用于无泛型的固有 impl"));
    }
    let ty = &item.self_ty;
    let Type::Path(path) = ty.as_ref() else {
        return Err(Error::new_spanned(ty, "队列回调需要具名结构体"));
    };
    let ident = &path
        .path
        .segments
        .last()
        .ok_or_else(|| Error::new_spanned(ty, "队列回调需要具名结构体"))?
        .ident;
    let name = explicit_name.map_or_else(
        || quote!(concat!(module_path!(), "::", stringify!(#ident))),
        |name| quote!(#name),
    );
    let mut implementations = Vec::new();
    let mut registrations = Vec::new();
    for (method_name, trait_name) in [("then", "Then"), ("catch", "Catch"), ("finally", "Finally")]
    {
        let Some(method) = item.items.iter().find_map(|entry| match entry {
            ImplItem::Fn(method) if method.sig.ident == method_name => Some(method),
            _ => None,
        }) else {
            continue;
        };
        let (call, takes_batch) = call(ty, method, method_name == "catch")?;
        let method_ident = &method.sig.ident;
        let trait_ident = format_ident!("{trait_name}");
        let signature = if method_name == "catch" {
            if !takes_batch {
                implementations.push(quote!(impl ::openrust::queue::ChainCatch for #ty {}));
            }
            quote!(__callback_batch: Option<&::openrust::queue::Batch>, __callback_error: &::openrust::Error)
        } else {
            quote!(__callback_batch: &::openrust::queue::Batch)
        };
        implementations.push(quote! {
            impl ::openrust::queue::#trait_ident for #ty {
                async fn #method_ident(self, #signature) -> ::openrust::Result<()> { #call }
            }
        });
        registrations.push(quote!(.#method_ident::<#ty>()));
    }
    if implementations.is_empty() {
        return Err(Error::new_spanned(
            ty,
            "队列回调需要 async then、catch 或 finally 方法",
        ));
    }
    Ok(quote! {
        #item
        impl ::openrust::queue::Callback for #ty {
            const NAME: &'static str = #name;
            const FAIL_WHEN_MISSING_MODELS: bool = #fail_missing;
        }
        #(#implementations)*
        ::openrust::queue::__inventory::submit! { ::openrust::queue::__CallbackRegistration::new::<#ty>() #(#registrations)* }
    })
}

fn reference_to(ty: &Type, name: &str) -> bool {
    matches!(ty, Type::Reference(reference) if reference.mutability.is_none() && matches!(reference.elem.as_ref(), Type::Path(path) if path.path.segments.last().is_some_and(|segment| segment.ident == name)))
}

fn dependency(ty: &Type) -> bool {
    matches!(ty, Type::Path(path) if path.path.segments.last().is_some_and(|segment| segment.ident == "Inject" || segment.ident == "Section"))
}

fn call(ty: &Type, method: &ImplItemFn, catch: bool) -> syn::Result<(TokenStream, bool)> {
    let sig = &method.sig;
    if sig.asyncness.is_none()
        || sig.unsafety.is_some()
        || sig.abi.is_some()
        || !sig.generics.params.is_empty()
        || !matches!(sig.inputs.first(), Some(FnArg::Receiver(receiver)) if receiver.reference.is_none() && receiver.colon_token.is_none())
    {
        return Err(Error::new_spanned(
            sig,
            "回调方法须为无泛型且消费 self 的安全 async 方法",
        ));
    }
    let mut provided = HashSet::new();
    let mut resolve = Vec::new();
    let mut values = Vec::new();
    for (index, argument) in sig.inputs.iter().skip(1).enumerate() {
        let FnArg::Typed(argument) = argument else {
            return Err(Error::new_spanned(argument, "回调方法仅能有一个 self 参数"));
        };
        let ty = argument.ty.as_ref();
        if reference_to(ty, "Batch") || catch && reference_to(ty, "Error") {
            let name = if reference_to(ty, "Batch") {
                "Batch"
            } else {
                "Error"
            };
            if !provided.insert(name) {
                return Err(Error::new_spanned(ty, format!("只能接收一个 &{name}")));
            }
            values.push(if name == "Batch" {
                quote!(__callback_batch)
            } else {
                quote!(__callback_error)
            });
        } else if dependency(ty) {
            let local = format_ident!("__callback_dependency_{index}");
            resolve.push(quote_spanned!(ty.span()=> let #local = ::openrust::queue::__resolve_dependency::<#ty>().await?;));
            values.push(quote!(#local));
        } else {
            return Err(Error::new_spanned(
                ty,
                "回调参数须为 &Batch、Inject<T>、Section<T> 或 catch 的 &Error",
            ));
        }
    }
    let takes_batch = provided.contains("Batch");
    let unwrap_batch = (catch && takes_batch).then(|| quote!(let __callback_batch = __callback_batch.ok_or_else(|| ::openrust::fail("该队列回调需要批次"))?;));
    let name = &sig.ident;
    Ok((
        quote! {
            #unwrap_batch
            #(#resolve)*
            ::openrust::queue::__JobResult::into_result(<#ty>::#name(self, #(#values),*).await)
        },
        takes_batch,
    ))
}

fn function_callback(
    mut function: ItemFn,
    explicit_name: Option<LitStr>,
    fail_missing: bool,
) -> syn::Result<TokenStream> {
    let sig = &function.sig;
    if sig.asyncness.is_none()
        || sig.unsafety.is_some()
        || sig.abi.is_some()
        || !sig.generics.params.is_empty()
    {
        return Err(Error::new_spanned(
            sig,
            "队列回调须为无泛型的安全 async 函数",
        ));
    }
    let mut captures = Vec::new();
    let mut fields = Vec::new();
    let mut runtime = Vec::new();
    let mut arguments = Vec::new();
    let mut catch = false;
    for (index, input) in sig.inputs.iter().enumerate() {
        let FnArg::Typed(argument) = input else {
            return Err(Error::new_spanned(input, "回调函数不能接收 self"));
        };
        let ty = &argument.ty;
        let binding = format_ident!("__callback_argument_{index}");
        if reference_to(ty, "Batch") || reference_to(ty, "Error") || dependency(ty) {
            catch |= reference_to(ty, "Error");
            runtime.push(quote!(#binding: #ty));
        } else {
            if matches!(ty.as_ref(), Type::Reference(_)) {
                return Err(Error::new_spanned(ty, "回调捕获须为自有可序列化值"));
            }
            captures.push(ty.clone());
            fields.push(binding.clone());
        }
        arguments.push(binding);
    }
    let visibility = function.vis.clone();
    let name = sig.ident.clone();
    let callback = super::generated_type("__QueueCallback", &name);
    let output = sig.output.clone();
    function.vis = syn::Visibility::Inherited;
    function.sig.ident = format_ident!("__callback_call");
    let methods: Vec<_> = if catch {
        vec!["catch"]
    } else {
        vec!["then", "finally"]
    }
    .into_iter()
    .map(|method| {
        let method = format_ident!("{method}");
        quote! {
            async fn #method(self, #(#runtime),*) #output {
                let Self(#(#fields),*) = self;
                Self::__callback_call(#(#arguments),*).await
            }
        }
    })
    .collect();
    let implementation_item = syn::parse2(quote!(impl #name { #function #(#methods)* }))?;
    let expanded = implementation(implementation_item, explicit_name, fail_missing)?;
    Ok(quote! {
        #[derive(::openrust::queue::Queueable)]
        #visibility struct #callback(#(#visibility #captures),*);
        #visibility use #callback as #name;
        #expanded
    })
}
