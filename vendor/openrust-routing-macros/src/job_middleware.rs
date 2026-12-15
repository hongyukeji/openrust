use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::{Error, FnArg, ItemFn, ReturnType, Type, Visibility, spanned::Spanned};

fn named(ty: &Type, name: &str) -> bool {
    matches!(ty, Type::Path(path) if path.path.segments.last().is_some_and(|segment| segment.ident == name))
}

pub(super) fn expand(mut function: ItemFn) -> syn::Result<TokenStream> {
    if !super::plain_async_handler(&function.sig) {
        return Err(Error::new_spanned(
            &function.sig,
            "队列中间件须为无泛型的安全异步函数",
        ));
    }
    let visibility = std::mem::replace(&mut function.vis, Visibility::Inherited);
    let mut documentation = Vec::new();
    function.attrs.retain(|attribute| {
        if attribute.path().is_ident("doc") {
            documentation.push(attribute.clone());
            false
        } else {
            true
        }
    });
    let sig = &function.sig;
    let types = sig
        .inputs
        .iter()
        .map(|input| match input {
            FnArg::Typed(argument) => &*argument.ty,
            FnArg::Receiver(_) => unreachable!("已校验函数签名"),
        })
        .collect::<Vec<_>>();
    let position = types
        .iter()
        .position(|ty| named(ty, "Next"))
        .ok_or_else(|| Error::new_spanned(&sig.inputs, "队列中间件必须接收 Next 参数"))?;
    let (resolved, parameters) = (&types[..position], &types[position + 1..]);
    if let Some(borrowed) = parameters.iter().find(|ty| matches!(ty, Type::Reference(reference) if reference.lifetime.as_ref().is_none_or(|lifetime| lifetime.ident != "static"))) {
        return Err(Error::new_spanned(borrowed, "Next 后的中间件参数须为拥有所有权的类型或静态引用"));
    }
    let ReturnType::Type(_, output) = &sig.output else {
        return Err(Error::new_spanned(
            sig,
            "队列中间件必须返回 openrust::Result<()>",
        ));
    };
    let mut resolve = Vec::new();
    let mut values = Vec::new();
    let mut attempt = false;
    for (index, ty) in resolved.iter().enumerate() {
        if matches!(ty, Type::Reference(reference) if reference.mutability.is_none() && named(&reference.elem, "Attempt"))
        {
            if attempt {
                return Err(Error::new_spanned(ty, "只能接收一个 &Attempt"));
            }
            attempt = true;
            values.push(quote!(__queue_attempt));
        } else if named(ty, "Inject") || named(ty, "Section") {
            let local = format_ident!("__queue_dependency_{index}");
            resolve.push(quote_spanned!(ty.span()=> let #local = ::openrust::queue::__resolve_dependency::<#ty>().await?;));
            values.push(quote!(#local));
        } else {
            return Err(Error::new_spanned(
                ty,
                "Next 前仅支持 Inject<T>、Section<T> 和 &Attempt，请将中间件参数放在 Next 后",
            ));
        }
    }
    let name = &sig.ident;
    let middleware = super::generated_type("__JobMiddleware", name);
    let fields = (0..parameters.len())
        .map(|index| format_ident!("__queue_parameter_{index}"))
        .collect::<Vec<_>>();
    let (definition, destructure) = if parameters.is_empty() {
        (
            quote!(#[derive(Debug, Clone, Copy, Default)] #visibility struct #middleware;),
            quote!(),
        )
    } else {
        (
            quote!(#visibility struct #middleware(#(#visibility #parameters),*);),
            quote!(let Self(#(#fields),*) = self;),
        )
    };
    let call = quote_spanned!(output.span()=> let __queue_output: ::openrust::Result<()> = #name(#(#values,)* __queue_next, #(#fields),*).await;);
    Ok(quote! {
        #(#documentation)*
        #definition
        #visibility use #middleware as #name;
        impl ::openrust::queue::Middleware for #name {
            async fn handle(self, __queue_attempt: &::openrust::queue::Attempt, __queue_next: ::openrust::queue::Next) -> ::openrust::Result<()> {
                #function
                #destructure
                #(#resolve)*
                #call
                __queue_output
            }
        }
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_invalid_queue_middleware() {
        for (input, expected) in [
            ("fn check(next: Next) -> Result<()> {}", "安全异步"),
            ("async fn check<T>(next: Next) -> Result<()> {}", "无泛型"),
            ("async fn check(attempt: &Attempt) -> Result<()> {}", "Next"),
            ("async fn check(next: Next) {}", "必须返回"),
            (
                "async fn check(id: i64, next: Next) -> Result<()> {}",
                "Next 后",
            ),
            (
                "async fn check(a: &Attempt, b: &Attempt, next: Next) -> Result<()> {}",
                "只能接收一个",
            ),
            (
                "async fn check(next: Next, key: &str) -> Result<()> {}",
                "所有权",
            ),
        ] {
            let result = super::expand(syn::parse_str(input).unwrap()).unwrap_err();
            assert!(result.to_string().contains(expected), "{input}: {result}");
        }
    }
}
