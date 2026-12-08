use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::{FnArg, GenericArgument, ItemFn, Pat, PathArguments, ReturnType, Type, spanned::Spanned};

pub(crate) fn expand(function: ItemFn) -> syn::Result<TokenStream> {
    let signature = &function.sig;
    if let Some(receiver) = signature.receiver() {
        return Err(syn::Error::new_spanned(
            receiver,
            "once 按函数参数记忆化结果，不能接收 self",
        ));
    }
    if !crate::plain_async_handler(signature) {
        return Err(syn::Error::new_spanned(
            signature,
            "once 需要无泛型参数的安全异步函数",
        ));
    }

    let mut parameters = Vec::new();
    let mut bindings = Vec::new();
    let mut patterns = Vec::new();
    let mut types = Vec::new();
    for (index, input) in signature.inputs.iter().enumerate() {
        let FnArg::Typed(argument) = input else {
            unreachable!("已拒绝 self")
        };
        if has_reference(&argument.ty) {
            return Err(syn::Error::new_spanned(
                &argument.ty,
                "once 的参数须为拥有所有权的值，例如 String，或具有静态生命周期的引用",
            ));
        }
        let binding = match &*argument.pat {
            Pat::Ident(pattern) if pattern.by_ref.is_none() && pattern.subpat.is_none() => {
                pattern.ident.clone()
            }
            _ => format_ident!("__argument_{index}", span = Span::mixed_site()),
        };
        let ty = &argument.ty;
        parameters.push(quote!(#binding: #ty));
        bindings.push(binding);
        patterns.push(&argument.pat);
        types.push(ty);
    }

    let attributes = &function.attrs;
    let visibility = &function.vis;
    let name = &signature.ident;
    let output = &signature.output;
    let body = &function.block;
    let span = match output {
        ReturnType::Default => name.span(),
        ReturnType::Type(_, ty) => ty.span(),
    };
    let call = if bindings.is_empty() {
        quote_spanned!(span=> ::openrust::once(async || #output #body).await)
    } else {
        let keys = bindings.iter().zip(&types).map(|(binding, ty)| {
            let mut key = binding.clone();
            key.set_span(ty.span().resolved_at(binding.span()));
            key
        });
        quote_spanned!(span=> ::openrust::once_for((#(#keys,)*), async |(#(#patterns,)*): (#(#types,)*)| #output #body).await)
    };
    Ok(quote! {
        #(#attributes)*
        #visibility async fn #name(#(#parameters),*) #output { #call }
    })
}

fn has_reference(ty: &Type) -> bool {
    match ty {
        Type::Reference(reference) => {
            !reference
                .lifetime
                .as_ref()
                .is_some_and(|lifetime| lifetime.ident == "static")
                || has_reference(&reference.elem)
        }
        Type::Path(path) => path
            .path
            .segments
            .iter()
            .any(|segment| match &segment.arguments {
                PathArguments::AngleBracketed(arguments) => {
                    arguments.args.iter().any(|argument| match argument {
                        GenericArgument::Type(ty) => has_reference(ty),
                        GenericArgument::Lifetime(lifetime) => lifetime.ident != "static",
                        _ => false,
                    })
                }
                _ => false,
            }),
        Type::Tuple(tuple) => tuple.elems.iter().any(has_reference),
        Type::Slice(slice) => has_reference(&slice.elem),
        Type::Array(array) => has_reference(&array.elem),
        Type::Paren(inner) => has_reference(&inner.elem),
        Type::Group(inner) => has_reference(&inner.elem),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_signatures_and_borrowed_arguments() {
        for (input, reason) in [
            ("fn team() {}", "安全异步函数"),
            ("async fn team<T>() {}", "安全异步函数"),
            ("async unsafe fn team() {}", "安全异步函数"),
            ("async fn team(&self) {}", "self"),
            ("async fn user(name: &str) {}", "所有权"),
            ("async fn user(names: Vec<&str>) {}", "所有权"),
            ("async fn user(name: Cow<'_, str>) {}", "所有权"),
        ] {
            let error = expand(syn::parse_str(input).unwrap()).unwrap_err();
            assert!(error.to_string().contains(reason), "{input}: {error}");
        }
        assert!(expand(syn::parse_str("async fn user(name: &'static str) {}").unwrap()).is_ok());
    }
}
