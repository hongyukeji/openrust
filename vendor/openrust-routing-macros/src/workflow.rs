use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::{
    Error, FnArg, ImplItem, ImplItemFn, ItemImpl, LitStr, ReturnType, Type, parse::Parser,
    spanned::Spanned,
};

pub(super) fn expand(args: TokenStream, item: ItemImpl) -> syn::Result<TokenStream> {
    let mut name = None::<LitStr>;
    let mut queue = None::<LitStr>;
    syn::meta::parser(|meta| {
        let slot = if meta.path.is_ident("name") {
            &mut name
        } else if meta.path.is_ident("queue") {
            &mut queue
        } else {
            return Err(meta.error("工作流仅支持 name 和 queue"));
        };
        if slot.is_some() {
            return Err(meta.error("重复的工作流选项"));
        }
        *slot = Some(meta.value()?.parse()?);
        Ok(())
    })
    .parse2(args)?;
    if item.trait_.is_some()
        || !item.generics.params.is_empty()
        || item.generics.where_clause.is_some()
    {
        return Err(Error::new_spanned(
            &item,
            "工作流属性须用于无泛型的固有 impl",
        ));
    }
    let ty = &item.self_ty;
    let Type::Path(path) = ty.as_ref() else {
        return Err(Error::new_spanned(ty, "工作流需要具名结构体"));
    };
    let ident = &path
        .path
        .segments
        .last()
        .ok_or_else(|| Error::new_spanned(ty, "工作流需要具名结构体"))?
        .ident;
    let name = name.map_or_else(
        || quote!(concat!(module_path!(), "::", stringify!(#ident))),
        |name| quote!(#name),
    );
    let queue = queue.map(|queue| quote!(fn queue() -> Option<&'static str> { Some(#queue) }));
    let handle = method(&item, "handle")?
        .ok_or_else(|| Error::new_spanned(ty, "工作流需要 async handle 方法"))?;
    let (resolve, values, locals) = arguments(handle, "Run", quote!(__workflow_run))?;
    let returned = match &handle.sig.output {
        ReturnType::Default => quote!(()),
        ReturnType::Type(_, ty) => quote!(#ty),
    };
    let failed = method(&item, "failed")?.map(|method| {
        let (resolve, values, _) = arguments(method, "Error", quote!(__workflow_error))?;
        Ok::<_, Error>(quote! {
            async fn failed(self, __workflow_error: &::openrust::Error) -> ::openrust::Result<()> {
                #(#resolve)*
                ::openrust::workflow::__WorkflowResult::into_result(<#ty>::failed(self, #(#values),*).await)
            }
        })
    }).transpose()?;
    Ok(quote! {
        #item
        impl ::openrust::workflow::Workflow for #ty {
            const NAME: &'static str = #name;
            type Output = <#returned as ::openrust::workflow::__WorkflowResult>::Output;
            #queue
            async fn handle(self, __workflow_run: &::openrust::workflow::Run) -> ::openrust::Result<Self::Output> {
                let (#(#locals,)*) = __workflow_run.__prepare(async {
                    #(#resolve)*
                    Ok((#(#locals,)*))
                }).await?;
                ::openrust::workflow::__WorkflowResult::into_result(<#ty>::handle(self, #(#values),*).await)
            }
            #failed
        }
        impl #ty {
            pub fn start(self) -> ::openrust::workflow::PendingStart<Self> {
                <Self as ::openrust::workflow::Workflow>::start(self)
            }
        }
        ::openrust::workflow::__inventory::submit! {
            ::openrust::workflow::__Registration::new::<#ty>()
        }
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
            "工作流方法须为无泛型且消费 self 的安全 async 方法",
        ));
    }
    Ok(Some(method))
}

fn arguments(
    method: &ImplItemFn,
    provided: &str,
    provided_value: TokenStream,
) -> syn::Result<(Vec<TokenStream>, Vec<TokenStream>, Vec<syn::Ident>)> {
    let mut resolve = Vec::new();
    let mut values = Vec::new();
    let mut locals = Vec::new();
    let mut found = false;
    for (index, argument) in method.sig.inputs.iter().skip(1).enumerate() {
        let FnArg::Typed(argument) = argument else {
            return Err(Error::new_spanned(
                argument,
                "工作流方法仅能有一个 self 参数",
            ));
        };
        let ty = argument.ty.as_ref();
        if matches!(ty, Type::Reference(reference) if reference.mutability.is_none()
            && matches!(reference.elem.as_ref(), Type::Path(path) if path.path.segments.last().is_some_and(|segment| segment.ident == provided)))
        {
            if found {
                return Err(Error::new_spanned(ty, format!("只能接收一个 &{provided}")));
            }
            found = true;
            values.push(provided_value.clone());
        } else if matches!(ty, Type::Path(path) if path.path.segments.last().is_some_and(|segment| segment.ident == "Inject" || segment.ident == "Section"))
        {
            let local = format_ident!("__workflow_dependency_{index}", span = Span::mixed_site());
            resolve.push(quote_spanned!(ty.span()=> let #local = ::openrust::workflow::__resolve_dependency::<#ty>().await?;));
            values.push(quote!(#local));
            locals.push(local);
        } else {
            return Err(Error::new_spanned(
                ty,
                format!("工作流方法仅支持 &{provided}、Inject<T> 与 Section<T>"),
            ));
        }
    }
    if !found {
        return Err(Error::new_spanned(
            &method.sig,
            format!("工作流方法需要 &{provided} 参数"),
        ));
    }
    Ok((resolve, values, locals))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_workflow_declarations() {
        for (options, implementation, expected) in [
            ("", "impl Example {}", "需要 async handle"),
            (
                "",
                "impl Example { async fn handle(&self, run: &Run) {} }",
                "消费 self",
            ),
            (
                "",
                "impl Example { async fn handle(self, id: u32) {} }",
                "仅支持 &Run",
            ),
            ("", "impl Example { async fn handle(self) {} }", "需要 &Run"),
            (
                "",
                "impl Example { async fn handle(self, a: &Run, b: &Run) {} }",
                "只能接收一个 &Run",
            ),
            ("", "impl Trait for Example {}", "固有 impl"),
            ("tries = 3", "impl Example {}", "仅支持 name 和 queue"),
            (
                "name = \"a\", name = \"b\"",
                "impl Example {}",
                "重复的工作流选项",
            ),
        ] {
            let error = expand(
                options.parse().unwrap(),
                syn::parse_str(implementation).unwrap(),
            )
            .unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
        }
    }
}
