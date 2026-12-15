use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{
    Expr, FnArg, ItemFn, Lit, LitStr, Meta, Path, ReturnType, Token, Type, TypeReference,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
};

pub(crate) struct Args {
    name: Option<LitStr>,
    before: Option<Path>,
}

impl Parse for Args {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let mut args = Self {
            name: None,
            before: None,
        };
        for option in Punctuated::<Meta, Token![,]>::parse_terminated(input)? {
            let Meta::NameValue(option) = option else {
                return Err(syn::Error::new_spanned(
                    option,
                    "使用 name 或 before 设置特性",
                ));
            };
            match (option.path.get_ident(), option.value) {
                (Some(key), Expr::Lit(literal)) if key == "name" => {
                    let Lit::Str(name) = literal.lit else {
                        return Err(syn::Error::new_spanned(literal, "特性名须为字符串"));
                    };
                    if name.value().trim().is_empty() || args.name.replace(name).is_some() {
                        return Err(syn::Error::new_spanned(key, "特性名须非空且只声明一次"));
                    }
                }
                (Some(key), Expr::Path(path)) if key == "before" && path.qself.is_none() => {
                    if args.before.replace(path.path).is_some() {
                        return Err(syn::Error::new_spanned(key, "before 只能声明一次"));
                    }
                }
                _ => {
                    return Err(syn::Error::new_spanned(
                        option.path,
                        "使用 name 指定名称或 before 指定函数",
                    ));
                }
            }
        }
        Ok(args)
    }
}

fn scope_reference(ty: &Type) -> Option<(&TypeReference, bool)> {
    let (ty, optional) = crate::option_inner(ty).map_or((ty, false), |inner| (inner, true));
    match ty {
        Type::Reference(reference) => Some((reference, optional)),
        _ => None,
    }
}

pub(crate) fn expand(args: Args, mut function: ItemFn) -> syn::Result<TokenStream> {
    let sig = &function.sig;
    if !sig.generics.params.is_empty()
        || sig.generics.where_clause.is_some()
        || sig.unsafety.is_some()
        || sig.abi.is_some()
        || sig.variadic.is_some()
    {
        return Err(syn::Error::new_spanned(
            sig,
            "特性须使用普通的非泛型函数声明",
        ));
    }
    let ReturnType::Type(_, output) = &sig.output else {
        return Err(syn::Error::new_spanned(
            sig,
            "特性须返回 bool 或 Option<T>，也可包装在 Result 中",
        ));
    };
    let inputs = sig
        .inputs
        .iter()
        .map(|arg| match arg {
            FnArg::Typed(arg) => Ok(arg.ty.as_ref()),
            _ => Err(syn::Error::new_spanned(arg, "特性须使用独立函数声明")),
        })
        .collect::<syn::Result<Vec<_>>>()?;
    let scope = inputs.first().and_then(|ty| scope_reference(ty));
    if let Some((reference, _)) = scope
        && reference.mutability.is_some()
    {
        return Err(syn::Error::new_spanned(
            reference,
            "特性作用域须通过不可变引用传入",
        ));
    }
    let dependencies = &inputs[usize::from(scope.is_some())..];
    for ty in dependencies {
        if !matches!(ty, Type::Path(path) if path.path.segments.last().is_some_and(|segment| segment.ident == "Inject" || segment.ident == "Section"))
        {
            return Err(syn::Error::new_spanned(
                ty,
                "用 &Scope 或 Option<&Scope> 声明首个作用域参数，其余参数使用 Inject<T> 或 Section<T>",
            ));
        }
    }
    let (scope_type, input_type, input, call_scope, before_scope) = match scope {
        None => (
            quote!(::openrust::feature::Global),
            quote!(()),
            quote!(Some(())),
            None,
            None,
        ),
        Some((reference, false)) => {
            let ty = &reference.elem;
            (
                quote!(#ty),
                quote!(&'a #ty),
                quote!(scope),
                Some(quote!(argument)),
                Some(quote!(scope?)),
            )
        }
        Some((reference, true)) => {
            let ty = &reference.elem;
            (
                quote!(#ty),
                quote!(::core::option::Option<&'a #ty>),
                quote!(Some(scope)),
                Some(quote!(argument)),
                Some(quote!(scope)),
            )
        }
    };
    let ident = sig.ident.clone();
    let name = args.name.unwrap_or_else(|| {
        let ident_text = ident.to_string();
        LitStr::new(ident_text.trim_start_matches("r#"), ident.span())
    });
    let variables = (0..dependencies.len())
        .map(|index| format_ident!("dependency_{index}"))
        .collect::<Vec<_>>();
    let declarations = variables.iter().zip(dependencies).map(
        |(variable, ty)| quote!(let #variable: #ty = ::openrust::feature::__dependency(<Self as ::openrust::feature::Feature>::NAME).await?;),
    );
    let arguments = call_scope
        .into_iter()
        .chain(variables.iter().map(|variable| quote!(#variable)));
    let run = quote!(#ident(#(#arguments),*));
    let run = if sig.asyncness.is_some() {
        quote!(#run.await)
    } else {
        run
    };
    let hook = args
        .before
        .map(|hook| quote!(#hook(#before_scope)))
        .unwrap_or_else(|| quote!(None));
    let bind = if scope.is_none() {
        quote!(let _ = Self::__input(scope)?;)
    } else {
        quote!(let argument = Self::__input(scope)?;)
    };
    let output = output.clone();
    let visibility = std::mem::replace(&mut function.vis, syn::Visibility::Inherited);
    let public_attributes = function
        .attrs
        .iter()
        .filter(|attr| {
            let path = attr.path();
            path.is_ident("doc") || path.is_ident("cfg") || path.is_ident("cfg_attr")
        })
        .cloned()
        .collect::<Vec<_>>();
    let cfg = public_attributes
        .iter()
        .filter(|attr| attr.path().is_ident("cfg"));
    let cfg_registration = cfg.clone();
    let cfg_alias = cfg.clone();
    let feature = super::generated_type("__Feature", &ident);
    function.attrs.retain(|attr| !attr.path().is_ident("doc"));
    Ok(quote! {
        #(#public_attributes)*
        #[derive(Debug, Clone, Copy, Default)]
        #visibility struct #feature;
        #(#cfg_alias)*
        #visibility use #feature as #ident;

        #(#cfg)*
        impl ::openrust::feature::Feature for #ident {
            const NAME: &'static str = #name;
            type Scope = #scope_type;
            type Value = <#output as ::openrust::feature::__Outcome>::Value;
            type __Input<'a> = #input_type;

            fn __input(scope: Option<&Self::Scope>) -> Option<Self::__Input<'_>> {
                let _ = scope;
                #input
            }

            fn __before(scope: Option<&Self::Scope>) -> Option<Self::Value> {
                let _ = scope;
                #hook
            }

            fn __resolve(scope: Option<&Self::Scope>)
                -> Option<impl ::core::future::Future<Output = ::openrust::Result<Self::Value>> + Send>
            {
                #function
                #bind
                Some(async move {
                    #(#declarations)*
                    ::openrust::feature::__Outcome::into_result(#run)
                })
            }
        }

        #(#cfg_registration)*
        ::openrust::feature::__inventory::submit! {{
            let mut registration = ::openrust::feature::__Registration::new::<#ident>();
            registration.type_name = || concat!(module_path!(), "::", stringify!(#ident));
            registration
        }}
    })
}
