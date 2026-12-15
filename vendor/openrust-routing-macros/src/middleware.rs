use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::{
    Error, FnArg, ItemFn, ReturnType, Type, Visibility, ext::IdentExt as _, spanned::Spanned as _,
};

pub(super) fn expand(mut function: ItemFn) -> syn::Result<TokenStream> {
    if !super::plain_async_handler(&function.sig) {
        return Err(Error::new_spanned(
            &function.sig,
            "middleware 需要无泛型的安全异步函数",
        ));
    }
    let types = function
        .sig
        .inputs
        .iter()
        .map(|argument| match argument {
            FnArg::Typed(argument) => &*argument.ty,
            FnArg::Receiver(_) => unreachable!("已检查函数签名"),
        })
        .collect::<Vec<_>>();
    let position = types
        .windows(2)
        .position(|pair| {
            (named(pair[0], "Request") || matches!(pair[0], Type::Reference(request)
            if request.mutability.is_some() && named(&request.elem, "Request")))
                && (named(pair[1], "Next") || named(pair[1], "BorrowedNext"))
        })
        .ok_or_else(|| {
            Error::new_spanned(
                &function.sig.inputs,
                "middleware 需要连续的 &mut Request 与 Next 或 Request 与 Next 参数，抽取项在前，配置项在后",
            )
        })?;
    let ReturnType::Type(_, output) = &function.sig.output else {
        return Err(Error::new_spanned(
            &function.sig,
            "middleware 必须返回 Response、openrust::Result<Response> 或 Result<Response, HttpError>",
        ));
    };

    let owned = named(types[position], "Request");
    let visibility = std::mem::replace(&mut function.vis, Visibility::Inherited);
    let name = &function.sig.ident;
    let type_name = name
        .unraw()
        .to_string()
        .split('_')
        .filter_map(|segment| {
            let mut chars = segment.chars();
            Some(
                chars
                    .next()?
                    .to_uppercase()
                    .chain(chars)
                    .collect::<String>(),
            )
        })
        .collect::<String>();
    let type_name: syn::Ident = if owned {
        super::generated_type("__Middleware", name)
    } else {
        syn::parse_str(&type_name)
            .map_err(|_| Error::new_spanned(name, "无法从函数名生成有效的中间件类型名"))?
    };
    let docs: Vec<_> = function
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("doc"))
        .collect();
    let cfg: Vec<_> = function
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("cfg"))
        .collect();
    let fields = &types[position + 2..];
    let field_values: Vec<_> = (0..fields.len())
        .map(|index| format_ident!("parameter_{index}"))
        .collect();
    let extracted: Vec<_> = (0..position)
        .map(|index| format_ident!("argument_{index}"))
        .collect();
    let extraction = types[..position].iter().zip(&extracted).map(|(ty, value)| {
        if owned {
            return quote_spanned! {ty.span()=>
                let #value = match ::openrust::http::__extract::<#ty>(&mut request).await {
                    ::std::result::Result::Ok(value) => value,
                    ::std::result::Result::Err(response) => return ::std::result::Result::Ok(*response),
                };
            };
        }
        quote_spanned! {ty.span()=>
            let #value = <#ty as ::openrust::http::__MiddlewareDependency>::resolve(request).await?;
        }
    });
    let output = quote_spanned! {output.span()=>
        ::openrust::http::__MiddlewareResult::into_result(
            #name(#(#extracted,)* request, next, #(#field_values),*).await
        )
    };
    let (definition, destructure) = if owned && fields.is_empty() {
        (
            quote! {
                #[derive(Debug, Clone, Copy, Default)]
                #visibility struct #type_name;
            },
            quote!(),
        )
    } else {
        let definition = if owned {
            quote! {
                #[derive(Clone)]
                #visibility struct #type_name(#(#visibility #fields),*);
            }
        } else {
            quote! {
                #[derive(Clone)]
                #visibility struct #type_name(#(#fields),*);

                #(#cfg)*
                #(#docs)*
                #visibility fn #name(#(#field_values: #fields),*) -> #type_name {
                    #type_name(#(#field_values),*)
                }
            }
        };
        (
            definition,
            quote!(let Self(#(#field_values),*) = ::std::clone::Clone::clone(self);),
        )
    };
    let alias = owned.then(|| quote!(#(#cfg)* #visibility use #type_name as #name;));
    let implementation = if owned {
        quote! {
            impl ::openrust::http::Middleware for #type_name {
                async fn handle(
                    &self,
                    mut request: ::openrust::http::Request,
                    next: ::openrust::http::Next,
                ) -> ::openrust::Result<::openrust::http::Response> {
                    #function
                    #(#extraction)*
                    #destructure
                    ::openrust::http::__OwnedMiddlewareResult::into_result(
                        #name(#(#extracted,)* request, next, #(#field_values),*).await
                    )
                }
            }
        }
    } else {
        quote! {
            impl ::openrust::http::BorrowedMiddleware for #type_name {
                fn handle<'a>(
                    &'a self,
                    request: &'a mut ::openrust::http::Request,
                    next: ::openrust::http::BorrowedNext<'a>,
                ) -> ::openrust::http::HttpFuture<'a, ::std::result::Result<::openrust::http::Response, ::openrust::http::HttpError>> {
                    #function
                    ::std::boxed::Box::pin(async move {
                        #(#extraction)*
                        #destructure
                        #output
                    })
                }
            }
        }
    };
    Ok(quote! {
        #(#cfg)*
        #(#docs)*
        #definition
        #alias
        #(#cfg)*
        #implementation
    })
}

fn named(ty: &Type, name: &str) -> bool {
    matches!(ty, Type::Path(path) if path.path.segments.last().is_some_and(|part| part.ident == name))
}

#[cfg(test)]
mod tests {
    use super::expand;

    #[test]
    fn middleware_rejects_incompatible_signatures() {
        for (input, message) in [
            (
                "fn guard(request: &mut Request, next: Next<'_>) -> Response {}",
                "安全异步函数",
            ),
            (
                "async fn guard(next: Next<'_>, request: &mut Request) -> Response {}",
                "连续的 &mut Request 与 Next",
            ),
            (
                "async fn guard(request: &mut Request, next: Next<'_>) {}",
                "必须返回 Response",
            ),
            (
                "async fn _1guard(request: &mut Request, next: Next<'_>) -> Response {}",
                "有效的中间件类型名",
            ),
        ] {
            let function = syn::parse_str(input).unwrap();
            assert!(expand(function).unwrap_err().to_string().contains(message));
        }
    }
}
